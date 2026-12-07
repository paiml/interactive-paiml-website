//! Pure-Rust reactive notebook controller (100% natively tested):
//! manages interaction mode (Pan vs Brush), zoom/pan view state, crosshair readout,
//! `#nb=` URL hash codec, and canonical `.apr-nb.json` / `.ipynb` / `.svg` exports.

use gg_core::clamp_f64;
use nb_core::dag::SelectionMask;
use nb_core::export::{emit_apr_nb_json, emit_ipynb_v45, ExportPayload};
use nb_core::fmt::{base64url_decode, base64url_encode, fmt_fixed2};
use nb_core::{evaluate_notebook, NotebookFrame, NotebookId};

/// Maximum permitted `#nb=` hash total bytes (`"#nb="` + base64url payload).
pub const MAX_HASH_BYTES: usize = 2048;
/// Maximum permitted base64url payload bytes after `#nb=`.
pub const MAX_HASH_PAYLOAD_BYTES: usize = MAX_HASH_BYTES - 4;

/// Pointer interaction mode controlling mobile `touch-action`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InteractionMode {
    /// Scroll/pan mode (`touch-action: pan-y`).
    Pan,
    /// Cross-filtering brush mode (`touch-action: none`).
    Brush,
}

impl InteractionMode {
    /// CSS `touch-action` attribute value for the canvas.
    pub fn touch_action(self) -> &'static str {
        match self {
            Self::Pan => "pan-y",
            Self::Brush => "none",
        }
    }

    /// CSS class toggling `touch-action` without inline `style` attributes (CSP-clean).
    pub fn css_class(self) -> &'static str {
        match self {
            Self::Pan => "nb-pan",
            Self::Brush => "nb-brush",
        }
    }

    /// Button label describing the active mode.
    pub fn label(self) -> &'static str {
        match self {
            Self::Pan => "Mode: Pan (pan-y)",
            Self::Brush => "Mode: Brush (none)",
        }
    }
}

/// Pure-Rust controller driving one mounted `/notebooks/<slug>/` stage.
#[derive(Clone, Debug)]
pub struct NotebookController {
    pub id: NotebookId,
    pub spec: String,
    pub selection: SelectionMask,
    pub mode: InteractionMode,
    pub zoom: f64,
    pub pan_x: f64,
    pub pan_y: f64,
    pub width: f64,
    pub height: f64,
    pub hover: Option<(f64, f64)>,
    pub brush_rect: Option<(f64, f64, f64, f64)>,
    pub frame: NotebookFrame,
    pub dataset_sha256: String,
    pub wasm_bundle_sha256: String,
    pub git_sha: String,
}

impl NotebookController {
    /// Initialize a controller with default parameters and full selection.
    pub fn new(
        id: NotebookId,
        width: f64,
        height: f64,
        dataset_sha256: String,
        wasm_bundle_sha256: String,
    ) -> Self {
        let spec = id.default_spec();
        let selection = SelectionMask::all_selected(id.row_count());
        let w = clamp_f64(width, 280.0, 1400.0);
        let h = clamp_f64(height, 220.0, 900.0);
        let frame = evaluate_notebook(id, &spec, &selection, w, h).unwrap_or_default();
        Self {
            id,
            spec,
            selection,
            mode: InteractionMode::Pan,
            zoom: 1.0,
            pan_x: 0.0,
            pan_y: 0.0,
            width: w,
            height: h,
            hover: None,
            brush_rect: None,
            frame,
            dataset_sha256,
            wasm_bundle_sha256,
            git_sha: env!("NB_PACK_GIT_SHA").into(),
        }
    }

    /// Re-evaluate the reactive DAG after a state change.
    pub fn recompute(&mut self) -> Result<(), String> {
        let frame = evaluate_notebook(
            self.id,
            &self.spec,
            &self.selection,
            self.width,
            self.height,
        )?;
        self.spec = frame.canonical_spec.clone();
        self.frame = frame;
        Ok(())
    }

    /// Resize logical CSS viewport (collapsing facets below 540px automatically).
    pub fn resize(&mut self, width: f64, height: f64) {
        self.width = clamp_f64(width, 280.0, 1400.0);
        self.height = clamp_f64(height, 220.0, 900.0);
        let _ = self.recompute();
    }

    /// Apply a user-edited `key=val` spec string.
    pub fn apply_spec(&mut self, raw: &str) -> Result<(), String> {
        let frame = evaluate_notebook(self.id, raw, &self.selection, self.width, self.height)?;
        self.spec = frame.canonical_spec.clone();
        self.frame = frame;
        Ok(())
    }

    /// Toggle between Pan (`touch-action: pan-y`) and Brush (`touch-action: none`).
    pub fn toggle_mode(&mut self) {
        self.mode = match self.mode {
            InteractionMode::Pan => InteractionMode::Brush,
            InteractionMode::Brush => InteractionMode::Pan,
        };
        self.brush_rect = None;
    }

    /// Cycle preset view/scenario for the active notebook.
    pub fn cycle_scenario(&mut self) {
        let next = match self.id {
            NotebookId::N01Anscombe => {
                if self.spec.contains("view=0") {
                    self.spec.replace("view=0", "view=1")
                } else {
                    self.spec.replace("view=1", "view=0")
                }
            }
            NotebookId::N02CpiStl => {
                if self.spec.contains("period=10") {
                    self.spec.replace("period=10", "period=7")
                } else {
                    self.spec.replace("period=7", "period=10")
                }
            }
        };
        let _ = self.apply_spec(&next);
    }

    /// Trigger the documented falsification perturbation (`OK:` -> `FALSIFIED:`).
    pub fn falsify(&mut self) {
        let bad = match self.id {
            NotebookId::N01Anscombe => "view=0\noutlier_y3=25.00\ndept_a_weight=1.00",
            NotebookId::N02CpiStl => {
                "start_year=1950\nend_year=2024\nperiod=10\ntrend_win=15\ncpi_scale=0.00"
            }
        };
        let _ = self.apply_spec(bad);
    }

    /// Restore verified defaults and full selection.
    pub fn repair(&mut self) {
        self.spec = self.id.default_spec();
        self.selection = SelectionMask::all_selected(self.id.row_count());
        self.zoom = 1.0;
        self.pan_x = 0.0;
        self.pan_y = 0.0;
        self.brush_rect = None;
        let _ = self.recompute();
    }

    /// Apply wheel zoom in view-domain state (bounded `[0.5, 4.0]`).
    pub fn apply_wheel(&mut self, delta_y: f64) {
        let factor = if delta_y < 0.0 { 1.12 } else { 0.89 };
        self.zoom = clamp_f64(self.zoom * factor, 0.5, 4.0);
    }

    /// Apply pan delta in logical CSS pixels.
    pub fn apply_pan(&mut self, dx: f64, dy: f64) {
        self.pan_x = clamp_f64(self.pan_x + dx, -self.width, self.width);
        self.pan_y = clamp_f64(self.pan_y + dy, -self.height, self.height);
    }

    /// Update pointer hover coordinates and return ASCII crosshair readout.
    pub fn set_hover(&mut self, x: f64, y: f64) -> String {
        self.hover = Some((
            clamp_f64(x, 0.0, self.width),
            clamp_f64(y, 0.0, self.height),
        ));
        self.crosshair_text()
    }

    fn brush_mask_n01(lo: f64, hi: f64, total: usize) -> SelectionMask {
        let mut mask = SelectionMask::empty(total);
        let start = ((lo * (total as f64)).floor() as usize).min(total);
        let end = ((hi * (total as f64)).ceil() as usize).min(total);
        for idx in start..end {
            mask.select(idx);
        }
        mask
    }

    fn brush_mask_n02(&self, lo: f64, hi: f64, total: usize) -> SelectionMask {
        let mut mask = SelectionMask::empty(total);
        let p = nb_core::n02_cpi_stl::N02Params::parse(&self.spec).unwrap_or_default();
        let span = (p.end_year - p.start_year).max(1) as f64;
        let y_lo = p.start_year + (lo * span).floor() as i32;
        let y_hi = p.start_year + (hi * span).ceil() as i32;
        for (idx, &(yr, _)) in nb_core::n02_cpi_stl::BLS_CPI_U.iter().enumerate() {
            let y = i32::from(yr);
            if y >= y_lo && y <= y_hi {
                mask.select(idx);
            }
        }
        mask
    }

    /// Commit a brush rectangle into the acyclic `SelectionMask` source node.
    pub fn commit_brush(&mut self, x0: f64, y0: f64, x1: f64, y1: f64) {
        let lo = clamp_f64(x0.min(x1) / self.width, 0.0, 1.0);
        let hi = clamp_f64(x0.max(x1) / self.width, 0.0, 1.0);
        let total = self.id.row_count();
        if (hi - lo) < 0.02 {
            self.selection = SelectionMask::all_selected(total);
            self.brush_rect = None;
        } else {
            self.selection = match self.id {
                NotebookId::N01Anscombe => Self::brush_mask_n01(lo, hi, total),
                NotebookId::N02CpiStl => self.brush_mask_n02(lo, hi, total),
            };
            self.brush_rect = Some((x0, y0, x1, y1));
        }
        let _ = self.recompute();
    }

    /// Format strict ASCII crosshair telemetry for Canvas2D tooltip and `<output aria-live="polite">`.
    pub fn crosshair_text(&self) -> String {
        match self.hover {
            Some((x, y)) => format!(
                "Cursor ({}, {}) | zoom={}x | sel={}/{}",
                fmt_fixed2(x),
                fmt_fixed2(y),
                fmt_fixed2(self.zoom),
                self.selection.selected_count(),
                self.selection.len(),
            ),
            None => format!(
                "Ready | zoom={}x | sel={}/{}",
                fmt_fixed2(self.zoom),
                self.selection.selected_count(),
                self.selection.len(),
            ),
        }
    }

    /// Encode compact versioned `#nb=` parameter-diff URL hash (`<= 2,048 B`, `base64url`).
    pub fn encode_hash(&self) -> Option<String> {
        let payload = format!("v1:{}", self.spec.replace('\n', ";"));
        let enc = base64url_encode(payload.as_bytes());
        if enc.len() > MAX_HASH_PAYLOAD_BYTES {
            return None;
        }
        Some(format!("#nb={enc}"))
    }

    /// Decode and apply a `#nb=` hash if valid and within `MAX_HASH_BYTES`.
    pub fn decode_and_apply_hash(&mut self, hash: &str) -> Result<(), String> {
        let raw = hash.trim().strip_prefix("#nb=").ok_or("missing #nb=")?;
        if raw.len() > MAX_HASH_PAYLOAD_BYTES {
            return Err("hash exceeds 2048 B limit".into());
        }
        let bytes = base64url_decode(raw).ok_or("invalid base64url hash")?;
        let text = String::from_utf8(bytes).map_err(|_| "non-utf8 hash")?;
        let spec = text.strip_prefix("v1:").ok_or("unsupported hash version")?;
        self.apply_spec(spec)
    }

    fn export_payload(&self) -> ExportPayload {
        ExportPayload {
            slug: self.id.slug().into(),
            title: self.id.title().into(),
            notebook_seed: self.id.seed(),
            params_spec: self.spec.clone(),
            dataset_sha256s: vec![self.dataset_sha256.clone()],
            wasm_bundle_sha256: self.wasm_bundle_sha256.clone(),
            git_sha: self.git_sha.clone(),
            display_list_hash: self.frame.plot.digest_hex(),
            svg: self.frame.plot.to_svg(),
            assertion_ok: self.frame.assertion_ok,
            assertion_msg: self.frame.assertion_msg.clone(),
            cli_command: "cargo test --manifest-path crates/nb-core/Cargo.toml".into(),
        }
    }

    /// Emit canonical `.apr-nb.json` artifact.
    pub fn export_apr_nb_json(&self) -> String {
        emit_apr_nb_json(&self.export_payload())
    }

    /// Emit canonical NBFormat v4.5 `.ipynb` artifact.
    pub fn export_ipynb(&self) -> String {
        emit_ipynb_v45(&self.export_payload())
    }

    /// Emit XML-escaped `.svg` artifact directly from `PlotIr`.
    pub fn export_svg(&self) -> String {
        self.frame.plot.to_svg()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nb_core::export::validate_ipynb;

    #[test]
    fn controller_lifecycle_hash_brush_and_exports_work() {
        let mut c = NotebookController::new(
            NotebookId::N01Anscombe,
            640.0,
            360.0,
            "sha".into(),
            "wasmsha64".into(),
        );
        assert_eq!(c.mode.touch_action(), "pan-y");
        assert_eq!(c.mode.css_class(), "nb-pan");
        assert!(c.mode.label().contains("Pan"));
        assert!(c.crosshair_text().starts_with("Ready"));
        assert!(c.set_hover(120.0, 80.0).contains("120.00"));

        c.toggle_mode();
        assert_eq!(c.mode.touch_action(), "none");
        assert_eq!(c.mode.css_class(), "nb-brush");
        assert!(c.mode.label().contains("Brush"));
        c.toggle_mode();
        assert_eq!(c.mode, InteractionMode::Pan);

        c.apply_wheel(-10.0);
        assert!(c.zoom > 1.0);
        c.apply_wheel(10.0);
        c.apply_pan(12.0, -8.0);
        c.resize(375.0, 480.0);

        c.commit_brush(100.0, 20.0, 250.0, 120.0);
        assert!(c.selection.selected_count() < 44);
        assert!(c.brush_rect.is_some());
        c.commit_brush(100.0, 20.0, 101.0, 22.0);
        assert_eq!(c.selection.selected_count(), 44);
        assert!(c.brush_rect.is_none());

        c.cycle_scenario();
        assert!(c.spec.contains("view=1"));
        c.cycle_scenario();
        assert!(c.spec.contains("view=0"));

        c.falsify();
        assert!(!c.frame.assertion_ok);
        c.repair();
        assert!(c.frame.assertion_ok);

        let hash = c.encode_hash().expect("hash fits");
        assert!(hash.len() <= MAX_HASH_BYTES);
        c.decode_and_apply_hash(&hash).expect("hash roundtrip");
        assert!(c.decode_and_apply_hash("bad").is_err());
        assert!(c
            .decode_and_apply_hash(&format!("#nb={}", "A".repeat(2045)))
            .is_err());

        let saved_spec = c.spec.clone();
        c.spec = "k=".to_string() + &"a".repeat(2000);
        assert!(c.encode_hash().is_none());
        c.spec = saved_spec;

        let json = c.export_apr_nb_json();
        assert!(json.contains("\"schema_version\""));
        assert!(json.contains("\"wasmsha64\""));
        validate_ipynb(&c.export_ipynb()).expect("valid ipynb");
        assert!(c.export_svg().starts_with("<svg"));

        // Exercise N02 scenario/brush/falsify/repair branches
        let mut c2 = NotebookController::new(
            NotebookId::N02CpiStl,
            640.0,
            380.0,
            "sha2".into(),
            "wasmsha64".into(),
        );
        // Brush left half of 1950..=2024 window (1950..=1987); index 0 (1913) must NOT be selected
        c2.commit_brush(0.0, 10.0, 320.0, 200.0);
        assert!(!c2.selection.is_selected(0));
        assert!(c2.selection.is_selected(37)); // 1950
        c2.cycle_scenario();
        assert!(c2.spec.contains("period=7"));
        c2.cycle_scenario();
        assert!(c2.spec.contains("period=10"));
        c2.falsify();
        assert!(!c2.frame.assertion_ok);
        c2.repair();
        assert!(c2.frame.assertion_ok);
        c2.spec = "bad=1".into();
        assert!(c2.recompute().is_err());
    }
}
