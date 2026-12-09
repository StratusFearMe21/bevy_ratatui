//! Paint bevy_egui's output over Ratatui on the shared OpenGL/WebGL context.
//! cargo run -p windowed-egui
use bevy::{camera::RenderTargetInfo, prelude::*, window::PrimaryWindow};
use bevy_egui::{
    EguiContexts, EguiOutput, EguiPlugin, EguiPreUpdateSet, EguiPrimaryContextPass,
    EguiRenderOutput, PrimaryEguiContext, egui,
};
use bevy_ratatui::{
    RatatuiContext, WindowedPlugins,
    windowed::{WindowedGraphics, WindowedGraphicsClosing, WindowedRenderSystems},
};
use egui_glow::Painter;

fn main() {
    App::new()
        .add_plugins((DefaultPlugins, WindowedPlugins, EguiPlugin::default()))
        .insert_non_send(None::<Painter>)
        .add_observer(
            |_: On<WindowedGraphicsClosing>, mut painter: NonSendMut<Option<Painter>>| {
                if let Some(mut painter) = painter.take() {
                    painter.destroy();
                }
            },
        )
        .add_systems(Startup, |mut commands: Commands| {
            commands.spawn((Camera::default(), PrimaryEguiContext));
        })
        .add_systems(PreUpdate, viewport.before(EguiPreUpdateSet::InitContexts))
        .add_systems(Update, terminal)
        .add_systems(EguiPrimaryContextPass, ui)
        .add_systems(Last, paint.in_set(WindowedRenderSystems::Overlay))
        .run();
}

// bevy_egui uses camera metadata to route window input and set the UI scale.
fn viewport(window: Single<&Window, With<PrimaryWindow>>, mut camera: Single<&mut Camera>) {
    camera.computed.target_info = Some(RenderTargetInfo {
        physical_size: window.physical_size(),
        scale_factor: window.scale_factor(),
    });
}

fn terminal(mut terminal: RatatuiContext) -> Result {
    terminal
        .draw(|frame| frame.render_widget("Ratatui on the shared GL framebuffer", frame.area()))?;
    Ok(())
}

fn ui(mut contexts: EguiContexts, mut count: Local<u32>) -> Result {
    egui::Window::new("egui overlay").show(contexts.ctx_mut()?, |ui| {
        if ui.button(format!("Clicks: {}", *count)).clicked() {
            *count += 1;
        }
    });
    Ok(())
}

fn paint(
    graphics: Option<NonSend<WindowedGraphics>>,
    mut painter: NonSendMut<Option<Painter>>,
    output: Single<(&EguiOutput, &mut EguiRenderOutput), With<PrimaryEguiContext>>,
) -> Result {
    let Some(graphics) = graphics else {
        return Ok(());
    };
    let size = graphics.physical_size();
    if size.min_element() == 0 {
        return Ok(());
    }
    let painter = match &mut *painter {
        Some(painter) => painter,
        slot @ None => slot.insert(Painter::new(graphics.gl().clone(), "", None, false)?),
    };
    let (output, mut render) = output.into_inner();
    let render = &mut *render;
    painter.paint_and_update_textures(
        size.to_array(),
        output.pixels_per_point,
        &render.paint_jobs,
        &mut render.textures_delta,
    );
    Ok(())
}
