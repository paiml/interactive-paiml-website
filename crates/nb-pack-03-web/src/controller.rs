//! Pure-Rust Bioinformatics notebook controller for Pack 03 (`N05` RNA-seq Volcano, `N06` Bio Align).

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
    Pan,
    Brush,
}

impl InteractionMode {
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

    pub fn label(self) -> &'static str {
        match self {
            Self::Pan => "Mode: Pan (pan-y)",
            Self::Brush => "Mode: Brush (none)",
        }
    }
}

/// Pure-Rust controller driving one mounted Pack 03 Bioinformatics notebook stage.
#[derive(Clone, Debug)]
pub struct BioNotebookController {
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

impl BioNotebookController {
    /// Initialize controller with defaults and full row selection.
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

    /// Re-evaluate reactive DAG.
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

    /// Apply user-edited `key=val` spec.
    pub fn apply_spec(&mut self, raw: &str) -> Result<(), String> {
        let frame = evaluate_notebook(self.id, raw, &self.selection, self.width, self.height)?;
        self.spec = frame.canonical_spec.clone();
        self.frame = frame;
        Ok(())
    }

    /// Toggle Pan vs Brush mode.
    pub fn toggle_mode(&mut self) {
        self.mode = match self.mode {
            InteractionMode::Pan => InteractionMode::Brush,
            InteractionMode::Brush => InteractionMode::Pan,
        };
        self.brush_rect = None;
    }

    /// Cycle preset Bioinformatics view (N05: LFC 1.0 vs 2.0; N06: KD/GC vs Gotoh SW heatmap).
    pub fn cycle_scenario(&mut self) {
        let next = if self.id == NotebookId::N05RnaseqVolcano {
            if self.spec.contains("lfc_thresh=1.00") {
                self.spec.replace("lfc_thresh=1.00", "lfc_thresh=2.00")
            } else {
                self.spec.replace("lfc_thresh=2.00", "lfc_thresh=1.00")
            }
        } else if self.spec.contains("view=0") {
            self.spec.replace("view=0", "view=1")
        } else {
            self.spec.replace("view=1", "view=0")
        };
        let _ = self.apply_spec(&next);
    }

    /// Trigger documented falsification perturbation.
    pub fn falsify(&mut self) {
        let bad = if self.id == NotebookId::N05RnaseqVolcano {
            "lfc_thresh=1.00\nfdr_alpha=0.0000\nmin_base_mean=10.00"
        } else {
            "view=0\nkd_window=8\nkmer_k=3\ngap_open=10\ngap_extend=1"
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

    /// Apply wheel zoom in view-domain state.
    pub fn apply_wheel(&mut self, delta_y: f64) {
        let factor = if delta_y < 0.0 { 1.12 } else { 0.89 };
        self.zoom = clamp_f64(self.zoom * factor, 0.5, 4.0);
    }

    /// Apply pan delta.
    pub fn apply_pan(&mut self, dx: f64, dy: f64) {
        self.pan_x = clamp_f64(self.pan_x + dx, -self.width, self.width);
        self.pan_y = clamp_f64(self.pan_y + dy, -self.height, self.height);
    }

    /// Update hover pointer and format ASCII crosshair readout.
    pub fn set_hover(&mut self, x: f64, y: f64) -> String {
        self.hover = Some((
            clamp_f64(x, 0.0, self.width),
            clamp_f64(y, 0.0, self.height),
        ));
        self.crosshair_text()
    }

    /// Commit brush rectangle into acyclic `SelectionMask`.
    pub fn commit_brush(&mut self, x0: f64, y0: f64, x1: f64, y1: f64) {
        let lo = clamp_f64(x0.min(x1) / self.width, 0.0, 1.0);
        let hi = clamp_f64(x0.max(x1) / self.width, 0.0, 1.0);
        let total = self.id.row_count();
        if (hi - lo) < 0.02 {
            self.selection = SelectionMask::all_selected(total);
            self.brush_rect = None;
        } else {
            let mut mask = SelectionMask::empty(total);
            let start = ((lo * (total as f64)).floor() as usize).min(total);
            let end = ((hi * (total as f64)).ceil() as usize).min(total);
            for idx in start..end {
                mask.select(idx);
            }
            self.selection = mask;
            self.brush_rect = Some((x0, y0, x1, y1));
        }
        let _ = self.recompute();
    }

    /// Strict ASCII crosshair readout.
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

    /// Encode compact versioned `#nb=` hash (`<= 2,048 B`, `base64url`).
    pub fn encode_hash(&self) -> Option<String> {
        let payload = format!("v1:{}", self.spec.replace('\n', ";"));
        let enc = base64url_encode(payload.as_bytes());
        if enc.len() > MAX_HASH_PAYLOAD_BYTES {
            return None;
        }
        Some(format!("#nb={enc}"))
    }

    /// Decode and apply `#nb=` hash within `MAX_HASH_BYTES`.
    pub fn decode_and_apply_hash(&mut self, hash: &str) -> Result<(), String> {
        let raw = hash.trim().strip_prefix("#nb=").ok_or("missing #nb=")?;
        if raw.len() > MAX_HASH_PAYLOAD_BYTES {
            return Err("hash exceeds 2048 B limit".into());
        }
        let bytes = base64url_decode(raw).ok_or("invalid base64url")?;
        let text = String::from_utf8(bytes).map_err(|_| "non-utf8 hash")?;
        let spec = text.strip_prefix("v1:").ok_or("unsupported version")?;
        self.apply_spec(spec)
    }

    fn payload(&self) -> ExportPayload {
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

    pub fn export_apr_nb_json(&self) -> String {
        emit_apr_nb_json(&self.payload())
    }

    pub fn export_ipynb(&self) -> String {
        emit_ipynb_v45(&self.payload())
    }

    pub fn export_svg(&self) -> String {
        self.frame.plot.to_svg()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nb_core::export::validate_ipynb;

    #[test]
    fn pack03_controller_covers_n05_n06_hash_brush_and_exports() {
        let mut c5 = BioNotebookController::new(
            NotebookId::N05RnaseqVolcano,
            640.0,
            360.0,
            "s5".into(),
            "wasmsha3".into(),
        );
        assert_eq!(c5.mode.touch_action(), "pan-y");
        assert_eq!(c5.mode.css_class(), "nb-pan");
        assert!(c5.mode.label().contains("Pan"));
        assert!(c5.crosshair_text().starts_with("Ready"));
        assert!(c5.set_hover(50.0, 60.0).contains("50.00"));
        c5.toggle_mode();
        assert_eq!(c5.mode.touch_action(), "none");
        assert_eq!(c5.mode.css_class(), "nb-brush");
        assert!(c5.mode.label().contains("Brush"));
        c5.toggle_mode();
        c5.apply_wheel(-10.0);
        c5.apply_wheel(10.0);
        c5.apply_pan(5.0, -5.0);
        c5.resize(375.0, 480.0);
        c5.commit_brush(100.0, 10.0, 220.0, 100.0);
        assert!(c5.brush_rect.is_some());
        c5.commit_brush(100.0, 10.0, 101.0, 11.0);
        assert!(c5.brush_rect.is_none());
        c5.cycle_scenario();
        assert!(c5.spec.contains("lfc_thresh=2.00"));
        c5.cycle_scenario();
        assert!(c5.spec.contains("lfc_thresh=1.00"));
        c5.falsify();
        assert!(!c5.frame.assertion_ok);
        c5.repair();
        assert!(c5.frame.assertion_ok);
        let h = c5.encode_hash().expect("hash within 2048 B");
        assert!(h.len() <= MAX_HASH_BYTES);
        c5.decode_and_apply_hash(&h).unwrap();
        assert!(c5.decode_and_apply_hash("bad").is_err());
        assert!(c5
            .decode_and_apply_hash(&format!("#nb={}", "A".repeat(MAX_HASH_PAYLOAD_BYTES + 1)))
            .is_err());
        assert!(c5.export_apr_nb_json().contains("\"wasmsha3\""));
        validate_ipynb(&c5.export_ipynb()).unwrap();
        assert!(c5.export_svg().starts_with("<svg"));

        let mut c6 = BioNotebookController::new(
            NotebookId::N06BioAlign,
            640.0,
            360.0,
            "s6".into(),
            "wasmsha3".into(),
        );
        c6.cycle_scenario();
        assert!(c6.spec.contains("view=1"));
        assert!(c6.frame.heatmap_rgba.is_some());
        c6.cycle_scenario();
        assert!(c6.spec.contains("view=0"));
        c6.falsify();
        assert!(!c6.frame.assertion_ok);
        c6.repair();
        assert!(c6.frame.assertion_ok);
        c6.spec = "x".repeat(MAX_HASH_BYTES);
        assert!(c6.encode_hash().is_none());
        c6.spec = "bad=1".into();
        assert!(c6.recompute().is_err());
    }
}
