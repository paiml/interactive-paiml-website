//! `Canvas2D` renderer for the 2D `128x128` Stam Stable Fluids vortex simulation (`wasm32` only).

use wasm_bindgen::{Clamped, JsCast};
use web_sys::{CanvasRenderingContext2d, Document, HtmlCanvasElement, ImageData};

use crate::fluid::{FluidSim, GRID_N};
use crate::math::bounded_canvas_dims;

/// `Canvas2D` presenter using a `128x128` offscreen staging canvas scaled cleanly to `HiDPI`.
pub struct Canvas2dRenderer {
    ctx: CanvasRenderingContext2d,
    offscreen: HtmlCanvasElement,
    off_ctx: CanvasRenderingContext2d,
}

impl Canvas2dRenderer {
    /// Acquire 2D context on the visible canvas and allocate a `128x128` staging canvas.
    pub fn new(document: &Document, canvas: &HtmlCanvasElement) -> Result<Self, String> {
        let ctx = canvas
            .get_context("2d")
            .map_err(|_| "getContext('2d') failed".to_string())?
            .ok_or_else(|| "2D context unavailable".to_string())?
            .dyn_into::<CanvasRenderingContext2d>()
            .map_err(|_| "context is not CanvasRenderingContext2d".to_string())?;

        let offscreen = document
            .create_element("canvas")
            .map_err(|_| "createElement('canvas') failed".to_string())?
            .dyn_into::<HtmlCanvasElement>()
            .map_err(|_| "offscreen is not HtmlCanvasElement".to_string())?;
        offscreen.set_width(GRID_N as u32);
        offscreen.set_height(GRID_N as u32);

        let off_ctx = offscreen
            .get_context("2d")
            .map_err(|_| "offscreen getContext('2d') failed".to_string())?
            .ok_or_else(|| "offscreen 2D context unavailable".to_string())?
            .dyn_into::<CanvasRenderingContext2d>()
            .map_err(|_| "offscreen context is not CanvasRenderingContext2d".to_string())?;

        Ok(Self {
            ctx,
            offscreen,
            off_ctx,
        })
    }

    /// Blit the `128x128` RGBA fluid buffer onto the `HiDPI` display canvas.
    pub fn render(&self, canvas: &HtmlCanvasElement, dpr: f64, sim: &mut FluidSim) {
        let rect = canvas.get_bounding_client_rect();
        let (w, h, _) = bounded_canvas_dims(rect.width(), rect.height(), dpr);
        if canvas.width() != w {
            canvas.set_width(w);
        }
        if canvas.height() != h {
            canvas.set_height(h);
        }

        sim.render_rgba();
        let rgba = sim.rgba_buffer();
        if let Ok(img) =
            ImageData::new_with_u8_clamped_array_and_sh(Clamped(rgba), GRID_N as u32, GRID_N as u32)
        {
            let _ = self.off_ctx.put_image_data(&img, 0.0, 0.0);
            self.ctx.set_image_smoothing_enabled(true);
            let _ = self.ctx.draw_image_with_html_canvas_element_and_dw_and_dh(
                &self.offscreen,
                0.0,
                0.0,
                f64::from(w),
                f64::from(h),
            );
        }
    }
}
