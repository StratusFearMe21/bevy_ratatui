pub mod context;
#[cfg_attr(not(target_arch = "wasm32"), path = "native.rs")]
#[cfg_attr(target_arch = "wasm32", path = "web.rs")]
#[allow(
    unsafe_code,
    reason = "The native platform adapter owns the raw window handles and current GL context."
)]
mod platform;
pub mod plugin;

use crate::{WindowedContext, ratatui_plugin::add_context};
use bevy::{app::PluginGroupBuilder, prelude::*};

/// Install the window renderer and its context.
pub struct WindowedPlugins;

impl PluginGroup for WindowedPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
            .add(plugin::WindowedPlugin)
            .add(WindowedContextPlugin)
    }
}

/// Create the windowed context in [`crate::ContextSystems`] unless the app supplied one. With the
/// terminal backend's plugin or context also in the app, setup fails without creating one.
pub struct WindowedContextPlugin;

impl Plugin for WindowedContextPlugin {
    fn build(&self, app: &mut App) {
        add_context(app, WindowedContext::init);
    }
}

/// Renderer settings, the shared glow context, and frame scheduling for the primary window.
pub mod windowed {
    pub use super::plugin::{
        WindowedGraphics, WindowedGraphicsClosing, WindowedPlugin, WindowedRenderSystems,
        WindowedSettings, WindowedSystems,
    };
    pub use fontdb;
    pub use glow;
    pub use ratatui_alacritty_next::GridBackend as RatatuiBackend;
}
