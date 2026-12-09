#![cfg(feature = "windowed")]

use bevy::prelude::*;
use bevy_ratatui::{MouseCell, WindowedContext, WindowedPlugins, windowed::*};

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, WindowedPlugins));
    app
}

#[test]
fn default_font_database_matches_the_feature() {
    let settings = WindowedSettings::default();
    let names: Vec<_> = settings
        .fonts
        .faces()
        .map(|face| face.post_script_name.as_str())
        .collect();
    let expected: &[&str] = if cfg!(feature = "default_fonts") {
        &["DejaVuSansMono"]
    } else {
        &[]
    };
    assert_eq!(names, expected);
}

#[cfg(feature = "crossterm")]
#[test]
fn groups_only_install_their_own_backend() {
    use bevy_ratatui::{
        TerminalContextPlugin, TerminalKeysPlugin, TerminalPlugins, WindowedContextPlugin,
        WindowedPlugins, event::EventPlugin,
    };
    // Neither group names the other backend's plugins, not even disabled.
    let group = WindowedPlugins.build();
    assert!(!group.contains::<EventPlugin>() && !group.contains::<TerminalKeysPlugin>());
    assert!(!group.contains::<TerminalContextPlugin>());
    let group = TerminalPlugins.build();
    assert!(!group.contains::<WindowedPlugin>() && !group.contains::<WindowedContextPlugin>());

    let mut windowed = app();
    assert!(!windowed.is_plugin_added::<EventPlugin>());
    assert!(!windowed.is_plugin_added::<TerminalKeysPlugin>());
    windowed.update();
    assert!(windowed.world().contains_resource::<WindowedContext>());
    assert!(
        !windowed
            .world()
            .contains_resource::<bevy_ratatui::CrosstermContext>()
    );

    // The PTY suite runs this group's startup (also in both-feature builds).
    let mut terminal = App::new();
    terminal.add_plugins(TerminalPlugins);
    assert!(terminal.is_plugin_added::<EventPlugin>());
    assert!(!terminal.is_plugin_added::<WindowedPlugin>());
}

#[cfg(feature = "crossterm")]
#[test]
fn both_backends_fail_setup_before_either_context_exists() {
    use bevy_ratatui::{CrosstermContext, TerminalPlugins, crossterm::terminal};
    use std::sync::Mutex;
    static ERRORS: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let mut app = app();
    app.add_plugins(TerminalPlugins)
        .set_error_handler(|err, _| ERRORS.lock().expect("errors").push(err.to_string()));
    let raw = terminal::is_raw_mode_enabled().ok(); // Windows may have no console to query.
    app.update();
    // Other systems may fail too here, as this app has no `InputPlugin`.
    let errors = ERRORS.lock().expect("errors").clone();
    let refused = errors.iter().filter(|e| e.contains("backends")).count();
    assert_eq!(refused, 2, "each setup system fails: {errors:?}");
    let world = app.world();
    assert!(!world.contains_resource::<CrosstermContext>());
    assert!(!world.contains_resource::<WindowedContext>());
    let after = terminal::is_raw_mode_enabled().ok();
    if let Some(before) = raw {
        assert_eq!(after, Some(before));
    }
}

#[test]
fn drawing_before_a_window_exists_keeps_the_supplied_context() -> Result {
    use ratatui::layout::Position;
    let mut app = app();
    let mut terminal = WindowedContext::init()?;
    terminal.draw(|frame| frame.set_cursor_position(Position::new(7, 3)))?;
    app.insert_resource(terminal);
    app.add_systems(Startup, |mut context: ResMut<WindowedContext>| -> Result {
        assert_eq!(context.get_cursor_position()?, Position::new(7, 3));
        Ok(())
    });
    app.update();
    assert!(app.world().get_non_send::<WindowedGraphics>().is_none());
    assert_eq!(app.world().resource::<MouseCell>().0, None);
    Ok(())
}

#[cfg(any(target_os = "linux", windows))]
#[test]
#[ignore = "requires an OpenGL display (e.g. xvfb-run on Linux)"]
fn a_shared_context_composites_the_retained_terminal_before_each_swap() {
    use bevy::{window::PrimaryWindow, winit::WinitPlugin};
    use glow::HasContext;
    use ratatui::style::Color;

    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };

    let closed = Arc::new(AtomicBool::new(false));
    let on_close = closed.clone();
    let mut app = App::new();
    app.add_plugins((
        DefaultPlugins.set(WinitPlugin {
            run_on_any_thread: true,
        }),
        WindowedPlugins,
    ))
    .add_observer(
        move |_: On<WindowedGraphicsClosing>, graphics: NonSend<WindowedGraphics>| {
            assert!(!unsafe { graphics.gl().get_parameter_string(glow::VERSION) }.is_empty());
            on_close.store(true, Ordering::Relaxed);
        },
    )
    .add_systems(
        PreUpdate,
        (|mut window: Single<&mut Window, With<PrimaryWindow>>| {
            window.set_physical_cursor_position(Some(bevy::math::DVec2::new(1., 1.)));
        })
        .before(WindowedSystems),
    )
    .add_systems(Startup, |mut terminal: ResMut<WindowedContext>| -> Result {
        // Draw before attaching the primary window, then leave the terminal idle.
        terminal.draw(|frame| {
            frame.buffer_mut()[(0, 0)].set_bg(Color::Yellow);
        })?;
        Ok(())
    })
    .add_systems(
        Last,
        (|graphics: NonSend<WindowedGraphics>,
          window: Single<&Window, With<PrimaryWindow>>,
          cell: Res<MouseCell>,
          terminal: Res<WindowedContext>,
          mut settings: ResMut<WindowedSettings>,
          mut widths: Local<Vec<u16>>,
          mut exit: MessageWriter<AppExit>| {
            let gl = graphics.gl().clone();
            let size = graphics.physical_size();
            assert_eq!(size, window.physical_size());
            #[cfg(not(feature = "default_fonts"))]
            if settings.fonts.is_empty() {
                assert_eq!(cell.0, None);
                // Supply a font after the drawable exists. The next frame must fit and paint.
                settings
                    .fonts
                    .load_font_file(concat!(
                        env!("CARGO_MANIFEST_DIR"),
                        "/assets/fonts/dejavu-sans-mono/DejaVuSansMono.ttf"
                    ))
                    .expect("load the test font");
                return;
            }
            let y = size.y as i32 - 1;
            let mut rgba = [0; 4];
            unsafe {
                gl.read_pixels(
                    0,
                    y,
                    1,
                    1,
                    glow::RGBA,
                    glow::UNSIGNED_BYTE,
                    glow::PixelPackData::Slice(Some(&mut rgba)),
                );
                assert_eq!(&rgba[..3], &[170, 85, 0]); // Linux console yellow (brown).
                gl.enable(glow::SCISSOR_TEST);
                gl.scissor(0, y, 1, 1);
                gl.clear_color(0., 1., 0., 1.);
                gl.clear(glow::COLOR_BUFFER_BIT);
                gl.read_pixels(
                    0,
                    y,
                    1,
                    1,
                    glow::RGBA,
                    glow::UNSIGNED_BYTE,
                    glow::PixelPackData::Slice(Some(&mut rgba)),
                );
                assert_eq!(&rgba[..3], &[0, 255, 0]);
                assert_eq!(gl.get_error(), glow::NO_ERROR);
            }
            assert_eq!(cell.0, Some(ratatui::layout::Position::ORIGIN));
            widths.push(terminal.size().expect("terminal size").width);
            match widths.len() {
                2 => settings.font_size *= 2.,
                3 => {
                    assert_eq!(widths[0], widths[1]);
                    assert!(widths[2] < widths[1], "larger font must fit fewer cells");
                    exit.write(AppExit::Success);
                }
                _ => {}
            }
        })
        .in_set(WindowedRenderSystems::Overlay),
    );
    assert_eq!(app.run(), AppExit::Success);
    assert!(closed.load(Ordering::Relaxed));
}
