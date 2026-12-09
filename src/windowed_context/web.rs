use std::sync::Arc;

use bevy::{prelude::*, window::RawHandleWrapper, winit::WINIT_WINDOWS};
use wasm_bindgen::JsCast;
use web_sys::{HtmlCanvasElement, WebGl2RenderingContext};
use winit::platform::web::WindowExtWebSys;

pub(super) struct Drawable(HtmlCanvasElement);

impl Drawable {
    pub fn new(
        entity: Entity,
        _: &RawHandleWrapper,
        size: UVec2,
    ) -> Result<(Self, Arc<glow::Context>)> {
        let canvas = WINIT_WINDOWS
            .with_borrow(|windows| windows.get_window(entity)?.canvas())
            .ok_or("the primary window has no canvas")?;
        let drawable = Self(canvas);
        drawable.resize(size);
        let context = drawable
            .0
            .get_context("webgl2")
            .map_err(|err| format!("requesting WebGL 2 failed: {err:?}"))?
            .ok_or("the primary canvas does not support WebGL 2")?
            .dyn_into::<WebGl2RenderingContext>()
            .map_err(|_| "expected a WebGL 2 context")?;
        #[allow(
            clippy::arc_with_non_send_sync,
            reason = "egui_glow shares this Arc on the browser's main thread."
        )]
        let gl = Arc::new(glow::Context::from_webgl2_context(context));
        Ok((drawable, gl))
    }

    pub fn resize(&self, size: UVec2) {
        if self.0.width() != size.x {
            self.0.set_width(size.x);
        }
        if self.0.height() != size.y {
            self.0.set_height(size.y);
        }
    }

    pub fn present(&self) -> Result {
        // The browser composites the default framebuffer when control returns to it.
        Ok(())
    }
}
