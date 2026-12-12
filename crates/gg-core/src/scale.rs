//! Position scales (`Linear`, `Log10`), nice tick generation, and responsive `FacetWrap`.

/// Position scale kind for X or Y axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AxisScale {
    Linear,
    Log10,
}

/// Closed numeric axis domain `[min, max]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Domain {
    pub min: f64,
    pub max: f64,
}

impl Domain {
    /// Construct a sanitized domain with positive span.
    pub fn new(min: f64, max: f64) -> Self {
        let lo = if min.is_finite() { min } else { 0.0 };
        let hi = if max.is_finite() { max } else { lo + 1.0 };
        if hi <= lo {
            Self {
                min: lo,
                max: lo + 1.0,
            }
        } else {
            Self { min: lo, max: hi }
        }
    }

    /// Infer a padded domain from a slice of finite values.
    pub fn from_values(vals: &[f64], pad_frac: f64) -> Self {
        let mut lo = f64::INFINITY;
        let mut hi = f64::NEG_INFINITY;
        for &v in vals {
            if v.is_finite() {
                lo = lo.min(v);
                hi = hi.max(v);
            }
        }
        if !lo.is_finite() || !hi.is_finite() {
            return Self::new(0.0, 1.0);
        }
        let span = (hi - lo).max(1e-9);
        let pad = span * pad_frac.max(0.0);
        Self::new(lo - pad, hi + pad)
    }

    /// Map a data value to `[0.0, 1.0]` under `scale`.
    pub fn normalize(self, value: f64, scale: AxisScale) -> f64 {
        match scale {
            AxisScale::Linear => (value - self.min) / (self.max - self.min),
            AxisScale::Log10 => {
                let lo = self.min.max(1e-12).log10();
                let hi = self.max.max(self.min.max(1e-12) * 1.0001).log10();
                let v = value.max(1e-12).log10();
                (v - lo) / (hi - lo)
            }
        }
    }

    /// Map a data value to a pixel coordinate in `[px_start, px_end]`.
    pub fn map_px(self, value: f64, scale: AxisScale, px_start: f64, px_end: f64) -> f64 {
        let t = self.normalize(value, scale);
        px_start + t * (px_end - px_start)
    }

    /// Generate `count` evenly spaced ticks (linear or log10 decades).
    pub fn ticks(self, scale: AxisScale, count: usize) -> Vec<f64> {
        let n = count.max(2);
        match scale {
            AxisScale::Linear => {
                let step = (self.max - self.min) / ((n - 1) as f64);
                (0..n).map(|i| self.min + step * (i as f64)).collect()
            }
            AxisScale::Log10 => {
                let lo = self.min.max(1e-12).log10();
                let hi = self.max.max(self.min.max(1e-12) * 1.0001).log10();
                let step = (hi - lo) / ((n - 1) as f64);
                (0..n)
                    .map(|i| ((lo + step * (i as f64)) * core::f64::consts::LN_10).exp())
                    .collect()
            }
        }
    }
}

/// Facet-wrap layout specification that collapses to 1 column on mobile widths (`< 540px`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FacetWrap {
    pub cols: usize,
    pub gap_x: f64,
    pub gap_y: f64,
}

impl FacetWrap {
    /// Mobile breakpoint below which multi-column facets collapse to 1 column.
    pub const MOBILE_BREAKPOINT_PX: f64 = 540.0;

    /// Effective column count for a given logical CSS width.
    pub fn effective_cols(self, css_width: f64, n_panels: usize) -> usize {
        if css_width < Self::MOBILE_BREAKPOINT_PX || n_panels <= 1 {
            1
        } else {
            self.cols.max(1).min(n_panels)
        }
    }

    /// Compute panel rectangles inside an outer bounding box `(x, y, w, h)`.
    pub fn layout(self, x: f64, y: f64, w: f64, h: f64, n_panels: usize) -> Vec<FacetPanel> {
        let count = n_panels.max(1);
        let cols = self.effective_cols(w, count);
        let rows = count.div_ceil(cols);
        let cell_w = ((w - self.gap_x * ((cols - 1) as f64)) / (cols as f64)).max(24.0);
        let cell_h = ((h - self.gap_y * ((rows - 1) as f64)) / (rows as f64)).max(24.0);
        let mut out = Vec::with_capacity(count);
        for idx in 0..count {
            let r = idx / cols;
            let c = idx % cols;
            out.push(FacetPanel {
                index: idx,
                x: x + (c as f64) * (cell_w + self.gap_x),
                y: y + (r as f64) * (cell_h + self.gap_y),
                w: cell_w,
                h: cell_h,
            });
        }
        out
    }
}

/// Computed rectangle for a single facet panel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FacetPanel {
    pub index: usize,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn domain_linear_and_log_mapping_work() {
        let d = Domain::new(10.0, 10.0);
        assert!((d.max - 11.0).abs() < 1e-9);
        let bad = Domain::new(f64::NAN, f64::INFINITY);
        assert_eq!(bad, Domain { min: 0.0, max: 1.0 });

        let inferred = Domain::from_values(&[1.0, f64::NAN, 5.0], 0.1);
        assert!(inferred.min < 1.0 && inferred.max > 5.0);
        assert_eq!(Domain::from_values(&[f64::NAN], 0.1), Domain::new(0.0, 1.0));
        assert_eq!(Domain::new(5.0, 3.0), Domain { min: 5.0, max: 6.0 });
        assert_eq!(Domain::from_values(&[], 0.1), Domain::new(0.0, 1.0));
        let zero_ticks = Domain::new(0.0, 10.0).ticks(AxisScale::Linear, 0);
        assert_eq!(zero_ticks, vec![0.0, 10.0]);

        let lin = Domain::new(0.0, 10.0);
        assert!((lin.map_px(5.0, AxisScale::Linear, 0.0, 100.0) - 50.0).abs() < 1e-9);
        assert_eq!(lin.ticks(AxisScale::Linear, 3), vec![0.0, 5.0, 10.0]);

        let lg = Domain::new(1.0, 100.0);
        assert!((lg.map_px(10.0, AxisScale::Log10, 0.0, 100.0) - 50.0).abs() < 1e-9);
        let lticks = lg.ticks(AxisScale::Log10, 3);
        assert!((lticks[1] - 10.0).abs() < 1e-9);
    }

    #[test]
    fn facet_wrap_collapses_below_540px() {
        let fw = FacetWrap {
            cols: 2,
            gap_x: 12.0,
            gap_y: 12.0,
        };
        assert_eq!(fw.effective_cols(640.0, 4), 2);
        assert_eq!(fw.effective_cols(375.0, 4), 1);
        assert_eq!(fw.effective_cols(640.0, 1), 1);
        assert_eq!(fw.effective_cols(540.0, 4), 2);
        let empty = fw.layout(0.0, 0.0, 640.0, 360.0, 0);
        assert_eq!(empty.len(), 1);
        assert_eq!((empty[0].w, empty[0].h), (640.0, 360.0));

        let desktop = fw.layout(0.0, 0.0, 640.0, 360.0, 4);
        assert_eq!(desktop.len(), 4);
        assert!(desktop[1].x > desktop[0].x);
        assert!(desktop[2].y > desktop[0].y);

        let mobile = fw.layout(0.0, 0.0, 375.0, 480.0, 4);
        assert_eq!(mobile.len(), 4);
        assert!((mobile[1].x - mobile[0].x).abs() < 1e-9);
        assert!(mobile[1].y > mobile[0].y);
    }
}

#[cfg(test)]
mod domain_facet_pin_tests {
    use super::*;

    fn assert_domain_close(d: Domain, min: f64, max: f64) {
        assert!((d.min - min).abs() < 1e-9, "min {} != {}", d.min, min);
        assert!((d.max - max).abs() < 1e-9, "max {} != {}", d.max, max);
    }

    #[test]
    fn domain_new_reversed_span_collapses_to_lo_plus_one() {
        assert_eq!(Domain::new(5.0, 2.0), Domain { min: 5.0, max: 6.0 });
    }

    #[test]
    fn domain_from_values_pad_clamped_at_zero_and_applied() {
        let vals = [0.0, 10.0];
        assert_domain_close(Domain::from_values(&vals, -1.0), 0.0, 10.0);
        assert_domain_close(Domain::from_values(&vals, 0.1), -1.0, 11.0);
    }

    #[test]
    fn domain_ticks_count_floors_at_two() {
        let ticks = Domain::new(0.0, 10.0).ticks(AxisScale::Linear, 1);
        assert_eq!(ticks, vec![0.0, 10.0]);
    }

    #[test]
    fn domain_log10_normalize_floors_at_1e_minus_12() {
        let d = Domain::new(1.0, 100.0);
        assert!((d.normalize(0.0, AxisScale::Log10) + 6.0).abs() < 1e-9);
        assert!((d.normalize(-5.0, AxisScale::Log10) + 6.0).abs() < 1e-9);
    }

    fn wrap2() -> FacetWrap {
        FacetWrap {
            cols: 2,
            gap_x: 12.0,
            gap_y: 12.0,
        }
    }

    #[test]
    fn facet_wrap_540_px_boundary_is_desktop() {
        let fw = wrap2();
        assert_eq!(fw.effective_cols(539.0, 4), 1);
        assert_eq!(fw.effective_cols(540.0, 4), 2);
    }

    #[test]
    fn facet_wrap_layout_cell_positions_640_by_30() {
        let panels = wrap2().layout(0.0, 0.0, 640.0, 30.0, 4);
        assert_eq!(panels.len(), 4);
        assert_eq!((panels[0].w, panels[0].h), (314.0, 24.0));
        assert_eq!(panels[1].x, 326.0);
        assert_eq!(panels[2].x, 0.0);
        assert_eq!(panels[2].y, 36.0);
    }

    #[test]
    fn facet_wrap_layout_unequal_gaps_unfloored() {
        let fw = FacetWrap {
            cols: 2,
            gap_x: 10.0,
            gap_y: 20.0,
        };
        let p = fw.layout(0.0, 0.0, 1000.0, 500.0, 4);
        assert_eq!((p[0].w, p[0].h), (495.0, 240.0));
        assert_eq!((p[1].x, p[1].y), (505.0, 0.0));
        assert_eq!((p[2].x, p[2].y), (0.0, 260.0));
        assert_eq!((p[3].x, p[3].y), (505.0, 260.0));
    }

    #[test]
    fn facet_wrap_layout_three_rows_two_cols_unfloored() {
        let fw = FacetWrap {
            cols: 2,
            gap_x: 10.0,
            gap_y: 20.0,
        };
        let p = fw.layout(0.0, 0.0, 1000.0, 520.0, 6);
        assert_eq!(p.len(), 6);
        assert_eq!((p[0].w, p[0].h), (495.0, 160.0));
        assert_eq!((p[4].x, p[4].y), (0.0, 360.0));
        assert_eq!((p[5].x, p[5].y), (505.0, 360.0));
    }
}

#[cfg(test)]
mod facet_floor_rows_pin_tests {
    use super::*;

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn facet_layout_width_and_height_floor_24_each_side() {
        let fw = FacetWrap {
            cols: 2,
            gap_x: 12.0,
            gap_y: 12.0,
        };
        // Single panel: cols = rows = 1, so no gap term applies and the 24 floor is direct.
        let below_w = fw.layout(0.0, 0.0, 23.0, 100.0, 1);
        assert!(near(below_w[0].w, 24.0));
        assert!(near(below_w[0].h, 100.0));
        let above_w = fw.layout(0.0, 0.0, 25.0, 100.0, 1);
        assert!(near(above_w[0].w, 25.0));
        let below_h = fw.layout(0.0, 0.0, 600.0, 23.0, 1);
        assert!(near(below_h[0].w, 600.0));
        assert!(near(below_h[0].h, 24.0));
        let above_h = fw.layout(0.0, 0.0, 600.0, 25.0, 1);
        assert!(near(above_h[0].h, 25.0));
    }

    #[test]
    fn facet_layout_five_panels_uses_ceil_rows() {
        let fw = FacetWrap {
            cols: 2,
            gap_x: 10.0,
            gap_y: 20.0,
        };
        // n=5, cols=2: rows = ceil(5/2) = 3, so cell_h = (520 - 2*20) / 3 = 160.
        // A floor (rows = 2) would give 250 and put panel 4 at y = 540.
        let p = fw.layout(0.0, 0.0, 1000.0, 520.0, 5);
        assert_eq!(p.len(), 5);
        assert!(near(p[0].w, 495.0));
        assert!(near(p[0].h, 160.0));
        assert!(near(p[4].x, 0.0));
        assert!(near(p[4].y, 360.0));
    }
}
