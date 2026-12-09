use std::sync::Arc;

use bevy::{
    input::InputSystems,
    prelude::*,
    window::{PrimaryWindow, RawHandleWrapper},
};
use ratatui::{
    backend::Backend,
    layout::{Position, Size},
};
use ratatui_alacritty_next::GlRenderer;

use super::platform::Drawable;
use crate::{MouseCell, WindowedContext};

/// Fonts for the windowed renderer. Change this resource to rebuild the glyph atlas.
#[derive(Resource)]
pub struct WindowedSettings {
    /// The font database. With `default_fonts`, it starts with DejaVu Sans Mono.
    /// Otherwise, load a face here to start painting the terminal.
    /// Select the preferred family with `set_monospace_family`.
    pub fonts: fontdb::Database,
    /// Font size in logical pixels per em.
    pub font_size: f32,
}

impl Default for WindowedSettings {
    fn default() -> Self {
        #[cfg(feature = "default_fonts")]
        let fonts = {
            let mut fonts = fontdb::Database::new();
            fonts.load_font_data(
                include_bytes!("../../assets/fonts/dejavu-sans-mono/DejaVuSansMono.ttf").to_vec(),
            );
            fonts
        };
        #[cfg(not(feature = "default_fonts"))]
        let fonts = fontdb::Database::new();
        Self {
            fonts,
            font_size: 16.0,
        }
    }
}

/// Main-thread graphics for the primary window. Read with `NonSend<WindowedGraphics>`
/// after [`WindowedSystems`]. The handle is valid for GL calls on this thread while this
/// drawable exists. Recreate downstream GL objects if the primary window is replaced.
pub struct WindowedGraphics {
    // Rust drops fields in declaration order. Delete GL objects before releasing the drawable.
    renderer: Option<GlRenderer>,
    gl: Arc<glow::Context>,
    drawable: Drawable,
    window: Entity,
    window_size: UVec2,
    size: UVec2,
    scale: f32,
}

impl WindowedGraphics {
    /// The same handle used by the terminal. Clone it to construct an `egui_glow::Painter`.
    pub fn gl(&self) -> &Arc<glow::Context> {
        &self.gl
    }

    /// Drawable dimensions in physical pixels. On the web the drawing buffer can
    /// be smaller than the window to stay within WebGL limits.
    pub fn physical_size(&self) -> UVec2 {
        self.size
    }
}

/// Fired on the main thread before the plugin releases the current drawable.
#[derive(Event)]
pub struct WindowedGraphicsClosing;

/// Fits the terminal to the primary window and paints directly into its default framebuffer.
pub struct WindowedPlugin;

/// Grid sizing and mouse-cell tracking run in this `PreUpdate` set, after Bevy input.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WindowedSystems;

/// Ordered sets in `Last`. Draw Ratatui widgets in `Update` or `PostUpdate`.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WindowedRenderSystems {
    /// Paint changed cells and composite the retained terminal image every frame.
    Terminal,
    /// Draw additional GL content onto the default framebuffer.
    Overlay,
    /// Swap desktop buffers or yield the completed canvas frame to the browser.
    Present,
}

impl Plugin for WindowedPlugin {
    fn build(&self, app: &mut App) {
        use WindowedRenderSystems::*;
        app.init_resource::<WindowedSettings>()
            .init_resource::<MouseCell>()
            .add_observer(
                |insert: On<Insert, WindowedContext>, mut contexts: Query<&mut WindowedContext>| {
                    if let Ok(mut context) = contexts.get_mut(insert.entity) {
                        context.bypass_change_detection().fitted = false;
                    }
                },
            )
            .configure_sets(PreUpdate, WindowedSystems.after(InputSystems))
            .add_systems(
                PreUpdate,
                (attach, fit, track_cursor).chain().in_set(WindowedSystems),
            )
            .configure_sets(Last, (Terminal, Overlay, Present).chain())
            .add_systems(
                Last,
                (
                    paint.in_set(Terminal),
                    present.in_set(Present),
                    detach.after(Present).run_if(on_message::<AppExit>),
                ),
            );
    }
}

// Exclusive setup keeps native context creation and destruction on the event-loop thread.
fn attach(
    world: &mut World,
    windows: &mut QueryState<(Entity, &RawHandleWrapper, &Window), With<PrimaryWindow>>,
) -> Result {
    let primary = windows.single(world).ok();
    let target = primary.filter(|_| world.contains_resource::<WindowedContext>());
    let existing = world.get_non_send::<WindowedGraphics>().map(|g| g.window);
    if existing == target.map(|(entity, _, _)| entity) {
        return Ok(());
    }
    let target = target.map(|(e, handle, w)| (e, handle.clone(), w.resolution.physical_size()));
    detach(world);
    if let Some((window, handle, window_size)) = target {
        let (drawable, gl, size) = Drawable::new(window, &handle, window_size)?;
        world.insert_non_send(WindowedGraphics {
            renderer: None,
            gl,
            drawable,
            window,
            window_size,
            size,
            scale: 0.0,
        });
    }
    Ok(())
}

fn detach(world: &mut World) {
    if world.get_non_send::<WindowedGraphics>().is_some() {
        world.trigger(WindowedGraphicsClosing);
        world.remove_non_send::<WindowedGraphics>();
    }
}

fn fit(
    window: Option<Single<&Window, With<PrimaryWindow>>>,
    graphics: Option<NonSendMut<WindowedGraphics>>,
    settings: Res<WindowedSettings>,
    context: Option<ResMut<WindowedContext>>,
) -> Result {
    let (Some(window), Some(mut graphics), Some(mut context)) = (window, graphics, context) else {
        return Ok(());
    };
    let window_size = window.resolution.physical_size();
    if window_size != graphics.window_size {
        let size = graphics.drawable.resize(window_size);
        graphics.window_size = window_size;
        if size != graphics.size {
            graphics.size = size;
            context.fitted = false;
        }
    }
    let size = graphics.size;
    if size.min_element() == 0 || settings.fonts.is_empty() {
        if settings.is_changed() {
            graphics.renderer = None;
            context.fitted = false;
        }
        return Ok(());
    }
    let pixels = Size::new(size.x.try_into()?, size.y.try_into()?);
    // Use the long side to avoid amplifying rounding on narrow drawing buffers.
    let pixel_ratio = size.max_element() as f32 / window_size.max_element() as f32;
    let scale = window.scale_factor() * pixel_ratio;
    let rebuild = graphics.renderer.is_none() || graphics.scale != scale || settings.is_changed();
    if rebuild {
        // SAFETY: this non-send system runs on the drawable's thread. Its GL resources
        // are destroyed before the current native context is released.
        #[allow(
            unsafe_code,
            reason = "The non-send drawable owns the current GL context."
        )]
        let renderer = unsafe {
            GlRenderer::new(
                settings.fonts.clone(),
                graphics.gl.clone(),
                settings.font_size * scale,
            )?
        };
        context.fitted = false;
        graphics.renderer = Some(renderer);
        graphics.scale = scale;
    }
    if !context.fitted
        && let Some(renderer) = graphics.renderer.as_mut()
    {
        renderer.resize(context.backend_mut(), pixels)?;
        context.fitted = true;
    }
    Ok(())
}

fn track_cursor(
    window: Option<Single<&Window, With<PrimaryWindow>>>,
    graphics: Option<NonSend<WindowedGraphics>>,
    context: Option<Res<WindowedContext>>,
    mut cell: ResMut<MouseCell>,
) {
    let position = (|| {
        let window = window?;
        let graphics = graphics?;
        let context = context?;
        if !context.fitted || !window.visible {
            return None;
        }
        let pixels = window.physical_cursor_position()?
            * (graphics.size.as_vec2() / graphics.window_size.as_vec2());
        let cell_size = graphics.renderer.as_ref()?.cell_size();
        let grid = context.backend().size().ok()?;
        let x = (pixels.x / f32::from(cell_size.width)).floor() as u16;
        let y = (pixels.y / f32::from(cell_size.height)).floor() as u16;
        (x < grid.width && y < grid.height).then_some(Position::new(x, y))
    })();
    cell.set_if_neq(MouseCell(position));
}

fn paint(
    graphics: Option<NonSendMut<WindowedGraphics>>,
    context: Option<ResMut<WindowedContext>>,
) -> Result {
    let (Some(mut graphics), Some(mut context)) = (graphics, context) else {
        return Ok(());
    };
    if graphics.size.min_element() > 0
        && context.fitted
        && let Some(renderer) = graphics.renderer.as_mut()
    {
        renderer.render(context.bypass_change_detection().backend_mut())?;
    }
    Ok(())
}

fn present(graphics: Option<NonSend<WindowedGraphics>>) -> Result {
    if let Some(graphics) = graphics
        && graphics.size.min_element() > 0
    {
        graphics.drawable.present()?;
    }
    Ok(())
}
