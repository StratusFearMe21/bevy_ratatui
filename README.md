
# bevy_ratatui

[![Crate Badge]][Crate]
[![Docs Badge]][Docs]
[![Downloads Badge]][Downloads]
[![License Badge]][License]

Set up a Ratatui application, using bevy to manage the update loop, handle
input events, draw to the buffer, etcetera.

Upgrading from 0.13? See the [migration guide](MIGRATION.md).

## getting started

`cargo add bevy_ratatui --features windowed` enables windowed rendering alongside
the default Crossterm backend. Add `ratatui` for widgets.

```rust
use bevy::prelude::*;
use bevy_ratatui::{RatatuiContext, RatatuiPlugins};

fn main() {
    App::new()
        .add_plugins(RatatuiPlugins::auto())
        .add_systems(Update, draw_system)
        .run();
}

fn draw_system(mut context: RatatuiContext) -> Result {
    context.draw(|frame| {
        let text = ratatui::text::Text::raw("hello world");
        frame.render_widget(text, frame.area());
    })?;

    Ok(())
}
```

With both backends enabled, `auto()` draws in the terminal when stdout is a TTY
and opens a window otherwise. It installs the Bevy runner for the selected
backend. Builds with a single backend always use that backend.

For a dual-mode Windows executable, place
`#![cfg_attr(windows, windows_subsystem = "windows")]` at the top of the binary
crate. The app then opens a window from Explorer and can attach to the parent
console when launched from a shell. [Win32 AttachConsole](https://learn.microsoft.com/en-us/windows/console/attachconsole)

## input

Read input with Bevy's own types in either backend: `ButtonInput<KeyCode>`,
`KeyboardInput`, `ButtonInput<MouseButton>`, `MouseButtonInput` and
`MouseWheel`, plus `bevy_ratatui::MouseCell`, the terminal cell under the mouse.
A window gets Bevy's input from Bevy, and `MouseCell` from `WindowedPlugin`. In
a terminal, `TerminalPlugins` forwards keys by default; add `TerminalMousePlugin`
for the mouse, which turns on mouse capture for every session and inserts
`MouseCell`. Plugin order does not matter (a loop that calls `App::update` by
hand calls `app.finish()` first). A session mode (bracketed paste, Kitty, mouse
capture or focus reporting) comes on in each session's first update, before
input is read, the plugin's first session included. One whose write fails is
retried every update, and its first failure in an active session is a
`bevy_ratatui::event::TerminalModeFailed` message, except: bracketed paste
on Windows is not attempted, and a Kitty probe that would block (retried) or
finds no support is quiet. A Kitty probe that fails (no reply in time, say) is
reported once and not repeated.

```rust,ignore
use bevy_ratatui::{MouseCell, RatatuiContext, TerminalMousePlugin, TerminalPlugins};

App::new()
    .add_plugins((MinimalPlugins, TerminalPlugins, TerminalMousePlugin))
    .add_systems(Update, (input, draw));

fn input(keys: Res<ButtonInput<KeyCode>>, mut exit: MessageWriter<AppExit>) {
    if keys.just_pressed(KeyCode::KeyQ) {
        exit.write_default();
    }
}

fn draw(cell: Res<MouseCell>, mut context: RatatuiContext) -> Result {
    let text = match cell.0 {
        Some(cell) => format!("mouse over column {}, row {}", cell.x, cell.y),
        None => "move the mouse over the terminal".into(),
    };
    context.draw(|frame| frame.render_widget(text, frame.area()))?;
    Ok(())
}
```

To count presses, read `KeyboardInput` or `MouseButtonInput` messages with
`ButtonState::Pressed`, and skip `KeyboardInput` with `repeat`. `!repeat`
filters the repeats a terminal reports or this crate recognizes: on terminals
without key releases, an autorepeat that arrives after an `Immediate` release
looks like a fresh press. `ButtonInput::pressed` stays
true while a button is held, and misses a press released within its frame
(`just_pressed` still sees it, so the [mouse](examples/mouse.rs) example paints
on `pressed || just_pressed`). A terminal wheel step is one
`MouseScrollUnit::Line` of ±1, while a window forwards winit's deltas, which may
be pixels.

**Held keys:** the Windows console always reports key releases. Terminals
without them (no Kitty protocol, for example xterm) report a held key only as
repeated presses. Under the default `ReleaseKey::Immediate`, such a key turns
off and on at each gap between repeats. For steady holds, insert a
`ReleaseKey::Duration` longer than the terminal's repeat delay, or use a
terminal with the Kitty protocol. Whether a key waits for its release report is
decided when it is pressed, from the session: a later repeat or release report
does not change it. Focus loss releases only the keys this crate pressed; Bevy
tracks no owner, so a key another producer also pressed is released with them.
Reports Bevy cannot represent (such as `F(0)` or `Null`) are not forwarded;
read them as raw `KeyMessage`s. Crossterm reports no scan codes, so releases
pair with presses by inferred US-layout position until it reports key identity
([#125](https://github.com/ratatui/bevy_ratatui/issues/125)).

To read only the raw crossterm messages in `bevy_ratatui::event`, opt out of
forwarding with `TerminalPlugins.build().disable::<TerminalKeysPlugin>()`
(`bevy_ratatui::TerminalKeysPlugin`; see [kitty](examples/kitty.rs)). The
[API docs][Docs] cover drawing, schedules and how terminal input maps to
Bevy's.

## examples

![Made with VHS](https://vhs.charm.sh/vhs-2g0S6RgGGQHseTCNItEQhg.gif)

- [hello_world](examples/hello_world.rs): the smallest app.
- [demo](examples/demo.rs): a counter with input and states, in a terminal or a
  window.
- [layout](examples/layout.rs): Ratatui layouts in Bevy systems.
- [multi_draw](examples/multi_draw.rs): several systems drawing one frame.
- [mouse](examples/mouse.rs): painting with the mouse, in a terminal or a
  window.
- [bevy_keys](examples/bevy_keys.rs): the keyboard input forwarded from a
  terminal.
- [kitty](examples/kitty.rs): raw crossterm key messages and the Kitty keyboard
  protocol.
- [snake](examples/snake/README.md): a larger multi-file game.
- [windowed_fonts](examples/windowed_fonts.rs) (in the repository only, not the
  published crate) and
  [windowed_system_fonts](examples/windowed_system_fonts.rs): fonts and sizing
  in the windowed backend.

## features

- `crossterm` (default): the terminal backend, with Bevy's keyboard and mouse
  input types.
- `windowed` uses the sibling checkout at `../ratatui-alacritty-next` to paint
  the primary Bevy window with desktop OpenGL 3.3 / OpenGL ES 3.0 or WebGL 2.
  Use `WindowedPlugins` with `DefaultPlugins` and disable default features on
  your own Bevy dependency to keep its renderer and UI out of the build.
- `default_fonts` (enabled by default) embeds DejaVu Sans Mono when `windowed`
  is also enabled. Console-only builds use the terminal's fonts.

### Windowed rendering and egui

`ResMut<WindowedContext>` and `RatatuiContext` work in ordinary drawing systems.
`WindowedSettings` selects the font database and logical font size. To supply
your own fonts, set `default-features = false` and `features = ["windowed"]`
on the `bevy_ratatui` dependency. The database starts empty and the terminal
begins rendering when you load a face. A startup system can load an app asset.

```rust,ignore
use bevy::prelude::*;
use bevy_ratatui::windowed::WindowedSettings;

fn load_font(mut settings: ResMut<WindowedSettings>) {
    settings.fonts.load_font_data(include_bytes!("../assets/MyMono.ttf").to_vec());
}
```

Named colors and indices 0–15 use the Linux virtual-console palette. Indices
16–231 use the xterm 6×6×6 color cube, and 232–255 use its grayscale ramp.
Reset text is light gray (`#aaaaaa`) on black. `Color::Rgb` uses the supplied
RGB values directly.

The plugin creates the drawable in `PreUpdate` when the primary winit window
exists. Read `NonSend<WindowedGraphics>` on the main thread and clone
`graphics.gl()` to get the terminal's `Arc<glow::Context>`. Put a painter in
`WindowedRenderSystems::Overlay` in `Last`. Its systems run after the terminal
has painted the default framebuffer and before presentation. Set up the GL
state your painter needs and release its GL objects on `WindowedGraphicsClosing`.

The overlay example uses `bevy_egui` with default features disabled for input
and layout, and passes its paint jobs and texture updates to `egui_glow`.
[Windowed egui example](examples/windowed_egui/src/main.rs)

```sh
cargo run -p windowed-egui
cargo build -p windowed-egui --target wasm32-unknown-unknown
```

Run `cargo run --features windowed --example demo` to try automatic selection.
Append `-- --windowed` to open a window from a terminal. For a WebGL build
of the demo with its bundled font, use
`--target wasm32-unknown-unknown --no-default-features --features windowed,default_fonts`.

Both backends turn on Ratatui's `scrolling-regions` feature, which extends its
`Backend` trait across the build: a custom `Backend` in the same build, in the
application or a third-party crate, must implement `scroll_region_up` and
`scroll_region_down`.

## see also

### integrates with

- [bevy](https://github.com/bevyengine/bevy): A refreshingly simple data-driven
  game engine built in Rust.
- [ratatui](https://github.com/ratatui/ratatui): A Rust crate for cooking up
  terminal user interfaces (TUIs).

### more tools

- [egui_ratatui](https://github.com/gold-silver-copper/egui_ratatui): A ratatui
  backend that is also an egui widget. Deploy on web with WASM or ship natively
  with bevy, macroquad, or eframe. Demo at
  <https://gold-silver-copper.github.io/>.
- [bevy_ratatui_camera](https://github.com/cxreiff/bevy_ratatui_camera): Print
  a bevy scene to the terminal. Provides a ratatui widget that converts a bevy
  camera's rendered image to text and draws it to the terminal with ratatui.

### alternatives

- [widgetui](https://github.com/TheEmeraldBee/widgetui): A wrapper for ratatui
  that reduces boilerplate and handles the update loop. Uses an approach
  similar to bevy systems.
- [bevyterm](https://github.com/Mimea005/bevyterm): A bevy crossterm
  integration that uses bevy systems to set up a terminal application.

## compatibility

| bevy | bevy_ratatui  |
|------|---------------|
| 0.20 | 0.13.0 (released) |
| 0.19 | current checkout, 0.11.2–0.12.0 |
| 0.18 | 0.11.0–0.11.1 |
| 0.17 | 0.10          |
| 0.16 | 0.9           |
| 0.15 | 0.7           |
| 0.14 | 0.6           |
| 0.13 | 0.5           |

## license

Copyright (c) Josh McKinney
Copyright (c) Cooper Jax Reiff

This project is licensed under either of

- Apache License, Version 2.0
   ([LICENSE-APACHE](LICENSE-APACHE) or <http://www.apache.org/licenses/LICENSE-2.0>)
- MIT license
   ([LICENSE-MIT](LICENSE-MIT) or <http://opensource.org/licenses/MIT>)

at your option.

The embedded DejaVu Sans Mono face and the additional example fonts retain
their own licenses under [assets/fonts](assets/fonts).

## contribution

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 license, shall be
dual licensed as above, without any additional terms or conditions.

[Crate]: https://crates.io/crates/bevy_ratatui
[Crate Badge]: https://img.shields.io/crates/v/bevy_ratatui
[Docs]: https://docs.rs/bevy_ratatui
[Docs Badge]: https://img.shields.io/badge/docs-bevy_ratatui-886666
[Downloads]: https://crates.io/crates/bevy_ratatui
[Downloads Badge]: https://img.shields.io/crates/d/bevy_ratatui.svg
[License]: ./LICENSE-MIT
[License Badge]: https://img.shields.io/crates/l/bevy_ratatui
