//! Browse the system's monospace families and their fallback glyphs.
//! Tab/F cycles families, Shift+Tab goes back, +/- resizes, and Q/Esc quits.
//! Enable `default_fonts` for the web, where this example uses the bundled face.

use bevy::{
    app::AppExit,
    input::{
        ButtonState,
        keyboard::{Key, KeyboardInput},
    },
    prelude::*,
};
use bevy_ratatui::{WindowedContext, WindowedPlugins, windowed::WindowedSettings};
use ratatui::{
    layout::{Constraint, Layout, Position},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Paragraph},
};

const MIN_FONT_SIZE: f32 = 10.0;
const MAX_FONT_SIZE: f32 = 48.0;
const FONT_STEP: f32 = 2.0;

#[derive(Resource, Default)]
struct DemoState {
    families: Vec<String>,
    preset: usize,
}

fn main() -> AppExit {
    App::new()
        .add_plugins((
            DefaultPlugins.set(WindowPlugin {
                primary_window: Some(Window {
                    title: "bevy_ratatui · windowed system font discovery".into(),
                    resolution: (1280, 820).into(),
                    ..default()
                }),
                ..default()
            }),
            WindowedPlugins,
        ))
        .init_resource::<DemoState>()
        .add_systems(Startup, configure_initial_font)
        .add_systems(Update, (handle_input, draw_demo).chain())
        .run()
}

fn configure_initial_font(mut state: ResMut<DemoState>, mut config: ResMut<WindowedSettings>) {
    #[cfg(not(target_arch = "wasm32"))]
    config.fonts.load_system_fonts();
    state.families = config
        .fonts
        .faces()
        .filter(|face| face.monospaced)
        .filter_map(|face| face.families.first().map(|(family, _)| family.clone()))
        .collect();
    state.families.sort_unstable();
    state.families.dedup();
    if let Some(family) = state.families.first() {
        config.fonts.set_monospace_family(family.clone());
    }
    config.font_size = 18.0;
}

fn handle_input(
    mut key_events: MessageReader<KeyboardInput>,
    keys: Res<ButtonInput<KeyCode>>,
    mut state: ResMut<DemoState>,
    mut config: ResMut<WindowedSettings>,
    mut exit: MessageWriter<AppExit>,
) {
    let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);

    for event in key_events.read() {
        if event.state != ButtonState::Pressed {
            continue;
        }
        match &event.logical_key {
            Key::Escape => {
                exit.write(AppExit::Success);
                return;
            }
            Key::Character(ch) if ch.eq_ignore_ascii_case("q") => {
                exit.write(AppExit::Success);
                return;
            }
            key if matches!(key, Key::Tab)
                || matches!(key, Key::Character(ch) if ch.eq_ignore_ascii_case("f")) =>
            {
                let count = state.families.len();
                if count > 0 {
                    let step = if shift { count - 1 } else { 1 };
                    state.preset = (state.preset + step) % count;
                    config
                        .fonts
                        .set_monospace_family(state.families[state.preset].clone());
                }
            }
            Key::Character(ch) if ch == "+" || ch == "=" => {
                config.font_size = (config.font_size + FONT_STEP).min(MAX_FONT_SIZE);
            }
            Key::Character(ch) if ch == "-" || ch == "_" => {
                config.font_size = (config.font_size - FONT_STEP).max(MIN_FONT_SIZE);
            }
            _ => {}
        }
    }
}

fn draw_demo(
    state: Res<DemoState>,
    config: Res<WindowedSettings>,
    mut context: ResMut<WindowedContext>,
) -> Result {
    context.draw(|frame| {
        let [header, body, footer] = Layout::vertical([
            Constraint::Length(4),
            Constraint::Min(1),
            Constraint::Length(3),
        ])
        .areas(frame.area());

        let header_block = Block::bordered()
            .title(" bevy_ratatui · System Font Discovery ")
            .border_style(Style::new().fg(Color::Cyan));
        let header_lines = vec![
            Line::from(vec![
                Span::styled("Source: ", Style::new().fg(Color::DarkGray)),
                Span::styled(
                    state.families.get(state.preset).map(String::as_str).unwrap_or("monospace"),
                    Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD),
                ),
            ]),
            Line::from(vec![
                Span::styled("Size: ", Style::new().fg(Color::DarkGray)),
                Span::raw(format!("{:.0} px", config.font_size)),
                Span::raw(format!("  ·  {} × {} cells", frame.area().width, frame.area().height)),
            ]),
        ];
        frame.render_widget(Paragraph::new(header_lines).block(header_block), header);

        let heading = |text: &'static str| {
            Line::from(Span::styled(
                text,
                Style::new()
                    .fg(Color::Black)
                    .bg(Color::LightCyan)
                    .add_modifier(Modifier::BOLD),
            ))
        };

        let mut lines = vec![
            heading(" 1. Monospace faces "),
            Line::from(vec![
                Span::raw("Regular:     The quick brown fox jumps over 0123456789 != => ->"),
            ]),
            Line::from(Span::styled(
                "Bold:        The quick brown fox jumps over 0123456789 != => ->",
                Style::new().add_modifier(Modifier::BOLD),
            )),
            Line::from(Span::styled(
                "Italic:      The quick brown fox jumps over 0123456789 != => ->",
                Style::new().add_modifier(Modifier::ITALIC),
            )),
            Line::from(Span::styled(
                "Bold+Italic: The quick brown fox jumps over 0123456789 != => ->",
                Style::new().add_modifier(Modifier::BOLD | Modifier::ITALIC),
            )),
            Line::raw(""),
            heading(" 2. Automatic OS script fallback (coverage depends on installed host fonts) "),
            Line::from("|Latin/Ext|ÀÁÂÃÄÅÆÇÈÉÊË café naïve résumé Ångström Łódź ğşİı|"),
            Line::from("|Greek/Cyr|ΑΒΓΔΕΖΗΘΙΚΛΜΝΞΟΠΡΣΤΥΦΧΨΩ | АБВГДЕЖЗИЙКЛМНОПРСТУФХЦЧШЩ|"),
            Line::from("|Symbols  |← ↑ → ↓ ↔ ⇐ ⇒ ⇔ ↺ ↻ | ± × ÷ ≠ ≤ ≥ ≈ ∞ ∑ √ ∫ ∈ ∉ ∩ ∪ ∀ ∃ | ♠ ♣ ♥ ♦ ★ ☆ ♪ ♫|"),
            Line::from("|Wide CJK |汉字|日本語|한글|中文测试|  |ｆｕｌｌｗｉｄｔｈ|  guards: |0123456789|"),
            Line::from("|Mixed    |a汉b字c日d本e語f|  |narrow|wide|narrow|  the guards | must | stay | aligned |"),
            Line::from("|Emoji    |🙂|🚀|🎉|❤️|✅|⚠️|👍🏽|🇺🇸|👩‍💻|🏳️‍🌈|  (color emoji via host OS fallback)"),
            Line::from("|RTL/Indic|שלום עולם|مرحبا بالعالم|  |नमस्ते|தமிழ்|ไทย|"),
            Line::raw(""),
            heading(" 3. Procedural box drawing & blocks (always sharp regardless of system font) "),
            Line::from("┌─┬─┐ ┏━┳━┓ ╔═╦═╗ ╭─┬─╮   █▉▊▋▌▍▎▏ ▁▂▃▄▅▆▇█ ░▒▓█   ⠁⠃⠇⡇⣇⣧⣷⣿"),
            Line::from("├─┼─┤ ┣━╋━┫ ╠═╬═╣ ├─┼─┤   ▖▗▘▙▚▛▜▝▞▟  ◢◣◤◥ ▲▼◀▶ ●○◆◇"),
            Line::from("└─┴─┘ ┗━┻━┛ ╚═╩═╝ ╰─┴─╯"),
            Line::raw(""),
        ];
        let cursor_row = u16::try_from(lines.len()).unwrap_or(u16::MAX);
        lines.push(Line::from("cursor here > "));

        let body_block = Block::bordered()
            .title(" Live System Font Preview ")
            .border_style(Style::new().fg(Color::DarkGray));
        let body_inner = body_block.inner(body);
        // Not wrapped, so that the cursor's row is the line's index.
        frame.render_widget(Paragraph::new(lines).block(body_block), body);

        if cursor_row < body_inner.height && body_inner.width > 14 {
            frame.set_cursor_position(Position::new(
                body_inner.x.saturating_add(14),
                body_inner.y.saturating_add(cursor_row),
            ));
        }

        let footer_block = Block::bordered().border_style(Style::new().fg(Color::DarkGray));
        let controls = Line::from(vec![
            Span::styled(" Tab/F ", Style::new().fg(Color::Black).bg(Color::Cyan)),
            Span::raw(" switch system font   "),
            Span::styled(" +/- ", Style::new().fg(Color::Black).bg(Color::Cyan)),
            Span::raw(" font size   "),
            Span::styled(" Q/Esc ", Style::new().fg(Color::Black).bg(Color::Red)),
            Span::raw(" quit"),
        ]);
        frame.render_widget(Paragraph::new(controls).block(footer_block), footer);
    })?;

    Ok(())
}
