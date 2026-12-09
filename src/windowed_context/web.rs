use std::sync::Arc;

use bevy::{prelude::*, window::RawHandleWrapper, winit::WINIT_WINDOWS};
use wasm_bindgen::JsCast;
use web_sys::{HtmlCanvasElement, WebGl2RenderingContext};
use winit::platform::web::WindowExtWebSys;

pub(super) struct Drawable {
    canvas: HtmlCanvasElement,
    context: WebGl2RenderingContext,
    max_texture_size: u32,
}

impl Drawable {
    pub fn new(
        entity: Entity,
        _: &RawHandleWrapper,
        size: UVec2,
    ) -> Result<(Self, Arc<glow::Context>, UVec2)> {
        let canvas = WINIT_WINDOWS
            .with_borrow(|windows| windows.get_window(entity)?.canvas())
            .ok_or("the primary window has no canvas")?;
        let context = canvas
            .get_context("webgl2")
            .map_err(|err| format!("requesting WebGL 2 failed: {err:?}"))?
            .ok_or("the primary canvas does not support WebGL 2")?
            .dyn_into::<WebGl2RenderingContext>()
            .map_err(|_| "expected a WebGL 2 context")?;
        let max_texture_size = context
            .get_parameter(WebGl2RenderingContext::MAX_TEXTURE_SIZE)
            .map_err(|err| format!("querying the WebGL texture size limit failed: {err:?}"))?
            .as_f64()
            .filter(|&size| size > 0.0)
            .ok_or("WebGL did not report a texture size limit")?;
        let drawable = Self {
            canvas,
            context: context.clone(),
            max_texture_size: (max_texture_size as u32).min(u32::from(u16::MAX)),
        };
        let size = drawable.resize(size);
        #[allow(
            clippy::arc_with_non_send_sync,
            reason = "egui_glow shares this Arc on the browser's main thread."
        )]
        let gl = Arc::new(glow::Context::from_webgl2_context(context));
        Ok((drawable, gl, size))
    }

    pub fn resize(&self, size: UVec2) -> UVec2 {
        if size.min_element() == 0 {
            return size;
        }
        // The terminal keeps a texture the size of the drawing buffer. Reduce both
        // dimensions together so the browser can stretch it to the CSS size.
        let size = if size.max_element() > self.max_texture_size {
            let scale = f64::from(self.max_texture_size) / f64::from(size.max_element());
            (size.as_dvec2() * scale).round().as_uvec2().max(UVec2::ONE)
        } else {
            size
        };
        if self.canvas.width() != size.x {
            self.canvas.set_width(size.x);
        }
        if self.canvas.height() != size.y {
            self.canvas.set_height(size.y);
        }
        // The browser can allocate a smaller buffer than the canvas requested.
        UVec2::new(
            self.context.drawing_buffer_width() as u32,
            self.context.drawing_buffer_height() as u32,
        )
    }

    pub fn present(&self) -> Result {
        // The browser composites the default framebuffer when control returns to it.
        Ok(())
    }
}
