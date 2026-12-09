//! Desktop GL drawable for the window owned by Bevy's winit runner.
use std::{ffi::CString, num::NonZeroU32, sync::Arc};

use bevy::{prelude::*, window::RawHandleWrapper};
use glutin::{
    config::ConfigTemplateBuilder,
    context::{ContextApi, ContextAttributesBuilder, PossiblyCurrentContext, Version},
    display::{Display, DisplayApiPreference},
    prelude::*,
    surface::{Surface, SurfaceAttributesBuilder, SwapInterval, WindowSurface},
};

pub(super) struct Drawable {
    context: PossiblyCurrentContext,
    surface: Surface<WindowSurface>,
    entity: Entity,
    // The display and surface borrow native handles. Drop the window last.
    _window: RawHandleWrapper,
}

impl Drawable {
    pub fn new(
        entity: Entity,
        window: &RawHandleWrapper,
        size: UVec2,
    ) -> Result<(Self, Arc<glow::Context>, UVec2)> {
        let raw = window.get_window_handle();
        #[cfg(target_os = "macos")]
        let preference = DisplayApiPreference::Cgl;
        #[cfg(windows)]
        let preference = DisplayApiPreference::Wgl(Some(raw));
        #[cfg(not(any(windows, target_os = "macos")))]
        let preference = DisplayApiPreference::Egl;

        // SAFETY: initialization runs on the event-loop thread. The wrapper retains
        // the winit window for the entire lifetime of the display, surface and context.
        let display = unsafe { Display::new(window.get_display_handle(), preference)? };
        let template = ConfigTemplateBuilder::new()
            .with_alpha_size(0)
            .with_depth_size(0)
            .with_stencil_size(0)
            .compatible_with_native_window(raw)
            .build();
        let config = unsafe { display.find_configs(template)? }
            .next()
            .ok_or("no GL configuration for the primary window")?;
        // Create the surface first so WGL installs the window's pixel format.
        let attrs = SurfaceAttributesBuilder::<WindowSurface>::new().build(
            raw,
            nonzero(size.x),
            nonzero(size.y),
        );
        let surface = unsafe { display.create_window_surface(&config, &attrs)? };
        let create = |api| {
            let attrs = ContextAttributesBuilder::new()
                .with_context_api(api)
                .build(Some(raw));
            unsafe { display.create_context(&config, &attrs) }
        };
        let context = create(ContextApi::OpenGl(Some(Version::new(3, 3))))
            .or_else(|_| create(ContextApi::Gles(Some(Version::new(3, 0)))))?
            .make_current(&surface)?;
        let _ = surface.set_swap_interval(&context, SwapInterval::Wait(NonZeroU32::MIN));
        // SAFETY: the context is current and the display lives as long as the drawable.
        let gl = unsafe {
            glow::Context::from_loader_function(|name| {
                CString::new(name).map_or(std::ptr::null(), |name| display.get_proc_address(&name))
            })
        };
        Ok((
            Self {
                context,
                surface,
                entity,
                _window: window.clone(),
            },
            Arc::new(gl),
            size,
        ))
    }

    pub fn resize(&self, size: UVec2) -> UVec2 {
        if size.min_element() > 0 {
            self.surface
                .resize(&self.context, nonzero(size.x), nonzero(size.y));
        }
        size
    }

    pub fn present(&self) -> Result {
        bevy::winit::WINIT_WINDOWS.with_borrow(|windows| {
            if let Some(window) = windows.get_window(self.entity) {
                window.pre_present_notify();
            }
        });
        self.surface.swap_buffers(&self.context)?;
        Ok(())
    }
}

fn nonzero(n: u32) -> NonZeroU32 {
    NonZeroU32::new(n).unwrap_or(NonZeroU32::MIN)
}
