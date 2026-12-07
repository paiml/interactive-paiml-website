//! Precomputed hex scanline span mask + 3-layer RGBA `Framebuffer` rasterizer
//! (`base`, `lens`, `overlay`) with 45-degree diagonal `NA` hatching and zero per-frame allocations.

/// Pan margin (px) around the viewport for `base` and `lens` offscreen layers.
pub const LAYER_MARGIN_PX: i32 = 160;

/// Precomputed horizontal scanline spans `(dy, x_start, x_end)` for a pointy-top hexagon.
#[derive(Debug, Clone)]
pub struct HexMask {
    pub radius: i16,
    pub spans: Vec<(i16, i16, i16)>,
}

impl HexMask {
    /// Precompute integer scanline spans for a pointy-top hex of integer `radius`.
    pub fn new(radius: i16) -> Self {
        let r = radius.max(1);
        let rf = f64::from(r);
        let half_w = rf * 0.866_025_403_784_438_6;
        let mut spans = Vec::with_capacity((2 * r + 1) as usize);
        for dy in -r..=r {
            let ay = f64::from(dy.abs());
            let span_w = if ay <= 0.5 * rf {
                half_w
            } else {
                half_w * ((rf - ay) / (0.5 * rf)).max(0.0)
            };
            let x_end = span_w.floor() as i16;
            spans.push((dy, -x_end, x_end));
        }
        Self { radius: r, spans }
    }
}

/// Pre-allocated RGBA framebuffer (`width * height * 4` bytes) supporting zero-allocation redraws.
#[derive(Debug, Clone)]
pub struct Framebuffer {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Framebuffer {
    pub fn new(width: u32, height: u32) -> Self {
        let w = width.max(1);
        let h = height.max(1);
        Self {
            width: w,
            height: h,
            rgba: vec![0u8; (w as usize) * (h as usize) * 4],
        }
    }

    /// Resize only when dimensions actually change.
    pub fn resize(&mut self, width: u32, height: u32) {
        let w = width.max(1);
        let h = height.max(1);
        if self.width != w || self.height != h {
            self.width = w;
            self.height = h;
            self.rgba.resize((w as usize) * (h as usize) * 4, 0);
        }
    }

    /// Clear the entire buffer to a uniform RGBA color without reallocating.
    pub fn clear(&mut self, color: [u8; 4]) {
        for px in self.rgba.as_chunks_mut::<4>().0 {
            *px = color;
        }
    }

    #[inline]
    pub fn set_pixel(&mut self, x: i32, y: i32, color: [u8; 4]) {
        if x >= 0 && y >= 0 && (x as u32) < self.width && (y as u32) < self.height {
            let idx = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
            self.rgba[idx..idx + 4].copy_from_slice(&color);
        }
    }

    /// Fill a pointy-top hex centered at `(cx, cy)` with a solid RGBA color using scanline spans.
    pub fn fill_hex_solid(&mut self, cx: i32, cy: i32, mask: &HexMask, color: [u8; 4]) {
        let w = self.width as i32;
        let h = self.height as i32;
        for &(dy, x0, x1) in &mask.spans {
            let y = cy + i32::from(dy);
            if y < 0 || y >= h {
                continue;
            }
            let sx = (cx + i32::from(x0)).max(0);
            let ex = (cx + i32::from(x1)).min(w - 1);
            if sx > ex {
                continue;
            }
            let row_start = ((y as usize) * (self.width as usize) + (sx as usize)) * 4;
            let row_end = ((y as usize) * (self.width as usize) + (ex as usize) + 1) * 4;
            for px in self.rgba[row_start..row_end].as_chunks_mut::<4>().0 {
                *px = color;
            }
        }
    }

    /// Fill an `NA` (`f32::NAN`) hex with a 45-degree diagonal hatch pattern.
    pub fn fill_hex_na_hatch(
        &mut self,
        cx: i32,
        cy: i32,
        mask: &HexMask,
        bg: [u8; 4],
        stripe: [u8; 4],
    ) {
        let w = self.width as i32;
        let h = self.height as i32;
        for &(dy, x0, x1) in &mask.spans {
            let y = cy + i32::from(dy);
            if y < 0 || y >= h {
                continue;
            }
            let sx = (cx + i32::from(x0)).max(0);
            let ex = (cx + i32::from(x1)).min(w - 1);
            for x in sx..=ex {
                let c = if ((x + y) & 7) < 2 { stripe } else { bg };
                let idx = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
                self.rgba[idx..idx + 4].copy_from_slice(&c);
            }
        }
    }

    /// Draw a crisp 1px outline around the hex boundary spans.
    pub fn stroke_hex_outline(&mut self, cx: i32, cy: i32, mask: &HexMask, color: [u8; 4]) {
        let last = mask.spans.len().saturating_sub(1);
        for (i, &(dy, x0, x1)) in mask.spans.iter().enumerate() {
            let y = cy + i32::from(dy);
            if i == 0 || i == last {
                for x in (cx + i32::from(x0))..=(cx + i32::from(x1)) {
                    self.set_pixel(x, y, color);
                }
            } else {
                self.set_pixel(cx + i32::from(x0), y, color);
                self.set_pixel(cx + i32::from(x1), y, color);
            }
        }
    }

    /// Draw an integer Bresenham line segment (used for graticule and state borders).
    pub fn draw_line(&mut self, mut x0: i32, mut y0: i32, x1: i32, y1: i32, color: [u8; 4]) {
        let dx = (x1 - x0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let dy = -(y1 - y0).abs();
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx + dy;
        loop {
            self.set_pixel(x0, y0, color);
            if x0 == x1 && y0 == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x0 += sx;
            }
            if e2 <= dx {
                err += dx;
                y0 += sy;
            }
        }
    }
}

/// 3-layer offscreen raster stack (`base`, `lens`, `overlay`) with dirty flags & pan-margin tracking.
#[derive(Debug, Clone)]
pub struct LayerStack {
    pub base: Framebuffer,
    pub lens: Framebuffer,
    pub overlay: Framebuffer,
    pub base_dirty: bool,
    pub lens_dirty: bool,
    pub overlay_dirty: bool,
    pub anchor_pan_x: f64,
    pub anchor_pan_y: f64,
}

impl LayerStack {
    pub fn new(width: u32, height: u32) -> Self {
        let w = width.max(1);
        let h = height.max(1);
        let pad = 2 * LAYER_MARGIN_PX as u32;
        Self {
            base: Framebuffer::new(w + pad, h + pad),
            lens: Framebuffer::new(w + pad, h + pad),
            overlay: Framebuffer::new(w, h),
            base_dirty: true,
            lens_dirty: true,
            overlay_dirty: true,
            anchor_pan_x: 0.0,
            anchor_pan_y: 0.0,
        }
    }

    /// Resize all 3 layers (`base`/`lens` keep `+2*LAYER_MARGIN_PX` pan margin) when viewport changes.
    pub fn resize(&mut self, width: u32, height: u32) {
        let w = width.max(1);
        let h = height.max(1);
        let pad = 2 * LAYER_MARGIN_PX as u32;
        if self.overlay.width != w || self.overlay.height != h {
            self.base.resize(w + pad, h + pad);
            self.lens.resize(w + pad, h + pad);
            self.overlay.resize(w, h);
            self.invalidate_all();
        }
    }

    pub fn invalidate_all(&mut self) {
        self.base_dirty = true;
        self.lens_dirty = true;
        self.overlay_dirty = true;
    }

    /// Sync anchor pan to current viewport pan when base/lens are re-rendered.
    pub fn sync_anchor(&mut self, pan_x: f64, pan_y: f64) {
        self.anchor_pan_x = pan_x;
        self.anchor_pan_y = pan_y;
    }

    /// Blit offset `(dx, dy)` for drawing the padded `base`/`lens` offscreen canvases onto the
    /// viewport canvas so pans within `LAYER_MARGIN_PX` stay pixel-aligned with `overlay`.
    pub fn blit_offset(&self, pan_x: f64, pan_y: f64) -> (f64, f64) {
        let m = f64::from(LAYER_MARGIN_PX);
        (
            -m + (pan_x - self.anchor_pan_x),
            -m + (pan_y - self.anchor_pan_y),
        )
    }

    /// Check whether a pan delta exceeds the `160px` offscreen margin.
    /// Within `160px`, only `overlay` is dirtied (`0` base/lens re-renders).
    pub fn on_pan(&mut self, pan_x: f64, pan_y: f64) {
        let dx = (pan_x - self.anchor_pan_x).abs();
        let dy = (pan_y - self.anchor_pan_y).abs();
        if dx >= f64::from(LAYER_MARGIN_PX) || dy >= f64::from(LAYER_MARGIN_PX) {
            self.anchor_pan_x = pan_x;
            self.anchor_pan_y = pan_y;
            self.invalidate_all();
        } else {
            self.overlay_dirty = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_mask_solid_hatch_outline_and_line() {
        let mask = HexMask::new(8);
        assert_eq!(mask.spans.len(), 17);
        let mut fb = Framebuffer::new(64, 64);
        fb.clear([10, 20, 30, 255]);
        assert_eq!(&fb.rgba[0..4], &[10, 20, 30, 255]);

        // Solid fill centered + clipped partially off-edge
        fb.fill_hex_solid(20, 20, &mask, [255, 0, 0, 255]);
        let center = (20 * 64 + 20) * 4;
        assert_eq!(&fb.rgba[center..center + 4], &[255, 0, 0, 255]);
        fb.fill_hex_solid(-10, -2, &mask, [0, 255, 0, 255]);
        fb.fill_hex_solid(63, 63, &mask, [0, 255, 0, 255]);

        // NA diagonal hatch produces both bg and stripe pixels
        let bg = [40, 40, 40, 255];
        let stripe = [120, 120, 120, 255];
        fb.fill_hex_na_hatch(44, 44, &mask, bg, stripe);
        let mut saw_bg = false;
        let mut saw_stripe = false;
        for y in 40..48 {
            for x in 40..48 {
                let idx = (y * 64 + x) * 4;
                if fb.rgba[idx..idx + 4] == bg {
                    saw_bg = true;
                }
                if fb.rgba[idx..idx + 4] == stripe {
                    saw_stripe = true;
                }
            }
        }
        assert!(saw_bg && saw_stripe);
        // Clip hatch at top/bottom edge
        fb.fill_hex_na_hatch(30, -2, &mask, bg, stripe);

        // Outline + Bresenham lines in both directions
        fb.stroke_hex_outline(20, 20, &mask, [255, 255, 255, 255]);
        fb.draw_line(2, 2, 12, 8, [0, 0, 255, 255]);
        fb.draw_line(12, 8, 2, 2, [0, 0, 255, 255]);
    }

    #[test]
    fn layer_stack_pan_margin_and_resize() {
        let mut stack = LayerStack::new(100, 80);
        let pad = 2 * LAYER_MARGIN_PX as u32;
        assert_eq!(stack.base.width, 100 + pad);
        assert_eq!(stack.lens.height, 80 + pad);
        assert_eq!(stack.overlay.width, 100);
        assert!(stack.base_dirty && stack.lens_dirty && stack.overlay_dirty);
        stack.base_dirty = false;
        stack.lens_dirty = false;
        stack.overlay_dirty = false;

        // Small pan within 160px margin keeps base & lens clean and shifts blit_offset
        stack.on_pan(50.0, -40.0);
        assert!(!stack.base_dirty && !stack.lens_dirty && stack.overlay_dirty);
        assert_eq!(stack.blit_offset(50.0, -40.0), (-110.0, -200.0));

        // Large pan >= 160px invalidates all layers and recenters anchor
        stack.on_pan(200.0, 0.0);
        assert!(stack.base_dirty && stack.lens_dirty && stack.overlay_dirty);
        assert_eq!(stack.blit_offset(200.0, 0.0), (-160.0, -160.0));
        stack.sync_anchor(200.0, 0.0);

        // Same-size resize is a no-op; new size resizes all 3 buffers
        stack.base_dirty = false;
        stack.resize(100, 80);
        assert!(!stack.base_dirty);
        stack.resize(120, 90);
        assert!(stack.base_dirty);
        assert_eq!(stack.lens.width, 120 + pad);
        assert_eq!(stack.overlay.height, 90);
        stack.overlay.resize(120, 90);
        assert_eq!(stack.overlay.width, 120);
    }
}
