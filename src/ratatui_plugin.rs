use bevy::{app::PluginGroupBuilder, ecs::system::SystemParam, prelude::*};
use ratatui::{CompletedFrame, Frame};

/// A Ratatui backend together with the Bevy plugins that drive its event loop.
///
/// Add this group directly to a new app. For a custom Bevy setup, use the
/// backend-only `TerminalPlugins` or `WindowedPlugins` group instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RatatuiPlugins {
    /// Crossterm with `MinimalPlugins` and a 60 Hz schedule runner.
    #[cfg(feature = "crossterm")]
    Terminal,
    /// The windowed renderer with `DefaultPlugins` and its winit runner.
    #[cfg(feature = "windowed")]
    Windowed,
}

impl RatatuiPlugins {
    /// Select the terminal when stdout is a TTY, or a window otherwise.
    /// A single-backend build always selects its compiled backend.
    ///
    /// On Windows with Crossterm enabled, this tries to attach to the parent's
    /// console and respects redirected stdout. Put `#![cfg_attr(windows,
    /// windows_subsystem = "windows")]` in a dual-mode executable so launching
    /// it from Explorer opens the graphical window.
    ///
    /// ```no_run
    /// use bevy::prelude::*;
    /// use bevy_ratatui::RatatuiPlugins;
    ///
    /// App::new().add_plugins(RatatuiPlugins::auto()).run();
    /// ```
    #[must_use]
    pub fn auto() -> Self {
        #[cfg(feature = "crossterm")]
        if terminal_available() {
            return Self::Terminal;
        }
        #[cfg(feature = "windowed")]
        {
            Self::Windowed
        }
        #[cfg(all(feature = "crossterm", not(feature = "windowed")))]
        {
            Self::Terminal
        }
    }
}

#[cfg(feature = "crossterm")]
fn terminal_available() -> bool {
    use std::io::{IsTerminal, stdout};
    #[cfg(windows)]
    {
        use windows::Win32::{
            Foundation::ERROR_ACCESS_DENIED,
            Storage::FileSystem::{FILE_TYPE_DISK, FILE_TYPE_PIPE, GetFileType},
            System::Console::{
                ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_OUTPUT_HANDLE,
            },
        };

        // SAFETY: the handle is borrowed from the process and AttachConsole takes
        // the documented parent-process sentinel.
        #[allow(
            unsafe_code,
            reason = "Win32 exposes standard handles and parent-console attachment through FFI."
        )]
        unsafe {
            // AttachConsole can replace standard handles. Preserve explicitly redirected output.
            // A GUI-subsystem launch can have no stdout handle until attachment succeeds.
            if let Ok(handle) = GetStdHandle(STD_OUTPUT_HANDLE)
                && matches!(GetFileType(handle), FILE_TYPE_DISK | FILE_TYPE_PIPE)
                && !stdout().is_terminal()
            {
                return false;
            }
            // ERROR_ACCESS_DENIED means we are already attached to a console.
            if let Err(error) = AttachConsole(ATTACH_PARENT_PROCESS)
                && error.code() != ERROR_ACCESS_DENIED.to_hresult()
            {
                return false;
            }
        }
    }
    stdout().is_terminal()
}

impl PluginGroup for RatatuiPlugins {
    fn build(self) -> PluginGroupBuilder {
        match self {
            #[cfg(feature = "crossterm")]
            Self::Terminal => {
                use bevy::app::ScheduleRunnerPlugin;
                use std::time::Duration;
                MinimalPlugins
                    .set(ScheduleRunnerPlugin::run_loop(Duration::from_secs_f64(
                        1.0 / 60.0,
                    )))
                    .add_group(crate::TerminalPlugins)
            }
            #[cfg(feature = "windowed")]
            Self::Windowed => DefaultPlugins.build().add_group(crate::WindowedPlugins),
        }
    }
}

/// Draw with either group's concrete context, without owning a second session.
///
/// It borrows every compiled context type mutably, present or not, so a system that takes it
/// cannot also take `Res` or `ResMut` of `CrosstermContext` or `WindowedContext`. For more than
/// [`draw`](Self::draw), use the concrete context instead.
#[derive(SystemParam)]
pub struct RatatuiContext<'w> {
    #[cfg(feature = "crossterm")]
    terminal: Option<ResMut<'w, crate::CrosstermContext>>,
    #[cfg(feature = "windowed")]
    windowed: Option<ResMut<'w, crate::WindowedContext>>,
}

impl RatatuiContext<'_> {
    /// Render one frame. Exactly one backend context must exist. Errors are Bevy errors; for the
    /// backend's own error type, draw through the concrete context.
    ///
    /// With the terminal backend, a suspended context draws nothing and returns `Ok(None)`, without
    /// calling `render`. One whose session a panic hook ended returns an error, also without
    /// calling `render`; if the hook ends it while `render` runs (another thread panics and the
    /// app catches it), nothing of the frame is written and `draw` returns an error.
    pub fn draw(&mut self, render: impl FnOnce(&mut Frame)) -> Result<Option<CompletedFrame<'_>>> {
        #[cfg(all(feature = "crossterm", feature = "windowed"))]
        if self.terminal.is_some() && self.windowed.is_some() {
            return Err("multiple Ratatui contexts: use one backend per app".into());
        }
        #[cfg(feature = "crossterm")]
        if let Some(ctx) = &mut self.terminal {
            return Ok(ctx.draw(render)?);
        }
        #[cfg(feature = "windowed")]
        if let Some(ctx) = &mut self.windowed {
            return Ok(Some(ctx.draw(render)?));
        }
        Err("no Ratatui context".into())
    }
}

/// How many backend context plugins the app has, counted as each (a unique plugin) builds.
#[derive(Resource, Default)]
struct ContextPlugins(u8);

/// Counts a context plugin as it builds, and creates its context `Own` with `init` in
/// [`ContextSystems`], unless one was supplied; an error with another backend's plugin or context.
pub(crate) fn add_context<Own: Resource>(app: &mut App, init: fn() -> Result<Own>) {
    app.world_mut().get_resource_or_init::<ContextPlugins>().0 += 1;
    let setup =
        move |mut commands: Commands,
              plugins: Res<ContextPlugins>,
              own: Option<Res<Own>>,
              #[cfg(feature = "crossterm")] terminal: Option<Res<crate::CrosstermContext>>,
              #[cfg(feature = "windowed")] windowed: Option<Res<crate::WindowedContext>>|
              -> Result {
            #[rustfmt::skip]
            let contexts = [
                #[cfg(feature = "crossterm")] terminal.is_some(),
                #[cfg(feature = "windowed")] windowed.is_some(),
            ].into_iter().filter(|&c| c).count();
            if plugins.0 > 1 || contexts > usize::from(own.is_some()) {
                let n = format!("{} context plugins, {contexts} contexts", plugins.0);
                let error = format!("both backends ({n}): add one backend's plugins per app");
                return Err(error.into());
            }
            if own.is_none() {
                commands.insert_resource(init()?);
            }
            Ok(())
        };
    app.add_systems(PreStartup, setup.in_set(ContextSystems));
}

/// The `PreStartup` set in which the selected plugin creates its context.
///
/// The context is inserted with `Commands`, so after successful setup and `PreStartup`'s final
/// deferred flush it is available from `Startup` on. With `auto_insert_apply_deferred` off, a
/// `PreStartup` reader `.after(ContextSystems)` needs an [`ApplyDeferred`] after setup.
///
/// One already in the world when this set runs is kept: insert it with `App::insert_resource`
/// after adding the plugins, or from a system `.before(ContextSystems)` (with `Commands`, followed
/// by an [`ApplyDeferred`] if `auto_insert_apply_deferred` is off). Initial `OnEnter` systems run
/// before `PreStartup`, so they need a context inserted before `App::run`. The other backend's
/// context in the world makes setup fail.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ContextSystems;
