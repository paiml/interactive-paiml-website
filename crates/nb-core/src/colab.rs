//! Pure-Rust Colab-style reactive notebook controller (`nb-core`, 100% natively tested):
//! manages cell stream (Markdown, `@param`, Plot, DataFrame, Assertion, Scratch),
//! execution counters, `[STALE]` DAG badges, Pan/Brush/Zoom, sortable/filterable DataFrame,
//! `#nb=` URL hash codec, and canonical `.apr-nb.json` / `.ipynb` / `.svg` exports.

use gg_core::clamp_f64;

use crate::dag::SelectionMask;
use crate::export::{emit_apr_nb_json, emit_ipynb_v45, ExportCell, ExportPayload};
use crate::fmt::{
    base64url_decode, base64url_encode, fmt_fixed2, parse_f64_decimal, parse_kv_pairs,
};
use crate::{evaluate_notebook, NotebookFrame, NotebookId};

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
    /// CSS `touch-action` value for the canvas.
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

/// Display mode for the Colab `@param` cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParamViewMode {
    Form,
    Code,
    Both,
}

/// Active tab inside the collapsible left sidebar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidebarTab {
    Outline,
    Variables,
}

/// Kind of cell in the Colab vertical document stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellKind {
    Markdown,
    Params,
    Plot,
    DataFrame,
    Assertion,
    ScratchCode,
    ScratchText,
}

impl CellKind {
    pub fn is_code(self) -> bool {
        !matches!(self, Self::Markdown | Self::ScratchText)
    }

    pub fn is_downstream_of_params(self) -> bool {
        matches!(self, Self::Plot | Self::DataFrame | Self::Assertion)
    }

    pub fn export_type(self) -> &'static str {
        if self.is_code() {
            "code"
        } else {
            "markdown"
        }
    }
}

/// One cell in the vertical Colab notebook stream.
#[derive(Clone, Debug, PartialEq)]
pub struct NotebookCell {
    pub id: String,
    pub title: String,
    pub kind: CellKind,
    pub source: String,
    pub execution_count: Option<u32>,
    pub stale: bool,
    pub collapsed: bool,
    pub editing: bool,
    pub last_ms: f64,
    pub is_scratch: bool,
}

impl NotebookCell {
    pub fn gutter_label(&self) -> String {
        match self.execution_count {
            Some(n) => {
                let mut s = String::from("[");
                push_u32(&mut s, n);
                s.push(']');
                s
            }
            None => "[ ]".into(),
        }
    }
}

/// Plot size, in CSS px, for a canvas shown `shown` px wide: taller on a narrow screen.
/// A canvas too narrow to plot on (not laid out yet, say) gets a default size.
pub fn layout_for_width(shown: f64) -> (f64, f64) {
    let w = if shown >= 280.0 { shown } else { 640.0 };
    let h = if w < 540.0 { 460.0 } else { 380.0 };
    (w, h)
}

/// Pure-Rust controller driving one mounted `/notebooks/<slug>/` Colab stage.
#[derive(Clone, Debug)]
pub struct NotebookController {
    pub id: NotebookId,
    pub spec: String,
    pub selection: SelectionMask,
    pub mode: InteractionMode,
    pub param_view: ParamViewMode,
    pub sidebar_open: bool,
    pub sidebar_tab: SidebarTab,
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
    pub cells: Vec<NotebookCell>,
    pub focused_idx: usize,
    pub exec_counter: u32,
    pub outputs_cleared: bool,
    pub last_run_ms: f64,
    pub df_filter: String,
    pub df_sort_col: Option<usize>,
    pub df_sort_asc: bool,
    next_scratch_seq: u32,
}

const CORE_CELLS: &[(&str, &str, CellKind, Option<u32>)] = &[
    ("prose-1", "Prose Cell 1", CellKind::Markdown, None),
    ("params", "Reactive @param Cell", CellKind::Params, Some(1)),
    ("plot", "Compute & Plot Cell", CellKind::Plot, Some(2)),
    ("prose-2", "Prose Cell 2", CellKind::Markdown, None),
    (
        "dataframe",
        "DataFrame Table Cell",
        CellKind::DataFrame,
        Some(3),
    ),
    (
        "assertion",
        "Falsifiable Assertion Cell",
        CellKind::Assertion,
        Some(4),
    ),
    ("prose-3", "Prose Cell 3", CellKind::Markdown, None),
];

fn default_cells(id: NotebookId) -> Vec<NotebookCell> {
    let spec = id.default_spec();
    CORE_CELLS
        .iter()
        .map(|&(cid, title, kind, ec)| NotebookCell {
            id: cid.into(),
            title: title.into(),
            kind,
            source: if kind == CellKind::Params {
                spec.clone()
            } else {
                String::new()
            },
            execution_count: ec,
            stale: false,
            collapsed: false,
            editing: false,
            last_ms: if kind.is_code() { 0.2 } else { 0.0 },
            is_scratch: false,
        })
        .collect()
}

impl NotebookController {
    /// Initialize a controller with default parameters, full selection, and Colab cell stream.
    pub fn new(
        id: NotebookId,
        width: f64,
        height: f64,
        dataset_sha256: String,
        wasm_bundle_sha256: String,
        git_sha: String,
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
            param_view: ParamViewMode::Both,
            sidebar_open: false,
            sidebar_tab: SidebarTab::Outline,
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
            git_sha,
            cells: default_cells(id),
            focused_idx: 1,
            exec_counter: 4,
            outputs_cleared: false,
            last_run_ms: 0.8,
            df_filter: String::new(),
            df_sort_col: None,
            df_sort_asc: true,
            next_scratch_seq: 1,
        }
    }

    /// Re-evaluate the reactive DAG and clear stale flags on downstream cells.
    pub fn recompute(&mut self) -> Result<(), String> {
        let raw = self.spec.clone();
        self.apply_spec(&raw)
    }

    fn sync_params_cell_source(&mut self) {
        for cell in self.cells.iter_mut().filter(|c| c.kind == CellKind::Params) {
            cell.source = self.spec.clone();
        }
    }

    /// Mark downstream DAG cells (Plot, DataFrame, Assertion) as `[STALE]`.
    pub fn mark_downstream_stale(&mut self) {
        for cell in &mut self.cells {
            if cell.kind.is_downstream_of_params() {
                cell.stale = true;
            }
        }
    }

    /// Execute one cell by index, incrementing `execution_count` and clearing stale flags.
    pub fn run_cell(&mut self, idx: usize, elapsed_ms: f64) -> Result<(), String> {
        let Some(kind) = self.cells.get(idx).map(|c| c.kind) else {
            return Ok(());
        };
        if !kind.is_code() {
            self.cells[idx].editing = false;
            return Ok(());
        }
        let ms = elapsed_ms.max(0.1);
        self.last_run_ms = ms;
        if kind == CellKind::ScratchCode {
            self.exec_counter += 1;
            self.cells[idx].execution_count = Some(self.exec_counter);
            self.cells[idx].stale = false;
            self.cells[idx].last_ms = ms;
            return Ok(());
        }
        self.recompute()?;
        self.exec_counter += 1;
        self.cells[idx].execution_count = Some(self.exec_counter);
        self.cells[idx].stale = false;
        self.cells[idx].last_ms = ms;
        if kind == CellKind::Params {
            for cell in &mut self.cells {
                if cell.kind.is_downstream_of_params() {
                    self.exec_counter += 1;
                    cell.execution_count = Some(self.exec_counter);
                    cell.stale = false;
                    cell.last_ms = ms;
                }
            }
        }
        Ok(())
    }

    /// Run all code cells in document order.
    pub fn run_all(&mut self, elapsed_ms: f64) -> Result<(), String> {
        self.recompute()?;
        let ms = elapsed_ms.max(0.1);
        self.last_run_ms = ms;
        for cell in &mut self.cells {
            if cell.kind.is_code() {
                self.exec_counter += 1;
                cell.execution_count = Some(self.exec_counter);
                cell.stale = false;
                cell.last_ms = ms;
            } else {
                cell.editing = false;
            }
        }
        Ok(())
    }

    /// Restart & Run All: resets `execution_count`, clears `SelectionMask` & cached outputs,
    /// resets view/PRNG seed state while **preserving** user `@param` values.
    pub fn restart_and_run_all(&mut self, elapsed_ms: f64) -> Result<(), String> {
        self.exec_counter = 0;
        self.selection = SelectionMask::all_selected(self.id.row_count());
        self.zoom = 1.0;
        self.pan_x = 0.0;
        self.pan_y = 0.0;
        self.brush_rect = None;
        self.hover = None;
        self.df_filter.clear();
        self.df_sort_col = None;
        self.df_sort_asc = true;
        self.outputs_cleared = false;
        self.run_all(elapsed_ms)
    }

    /// Reset `@param` values to canonical defaults and re-run.
    pub fn reset_params(&mut self, elapsed_ms: f64) {
        self.spec = self.id.default_spec();
        let _ = self.run_all(elapsed_ms);
    }

    /// Clear cell outputs and execution counters without mutating `@param` values.
    pub fn clear_outputs(&mut self) {
        self.outputs_cleared = true;
        for cell in &mut self.cells {
            if cell.kind.is_code() {
                cell.execution_count = None;
                cell.stale = false;
            }
        }
    }

    /// Update a single `key=val` parameter from a form slider or select control.
    pub fn set_param_value(
        &mut self,
        key: &str,
        value: &str,
        elapsed_ms: f64,
    ) -> Result<(), String> {
        let next = upsert_spec_kv(&self.spec, key, value);
        self.apply_spec(&next)?;
        self.run_all(elapsed_ms)
    }

    /// Parse current `@param` key/value pairs for the Variables sidebar tab.
    pub fn param_pairs(&self) -> Vec<(String, String)> {
        parse_kv_pairs(&self.spec).unwrap_or_default()
    }

    /// Lay the plot out again for a new logical CSS size. Returns whether the size changed.
    ///
    /// Only the drawing changes: cleared outputs stay cleared and a reported spec error stays
    /// reported. The hover point and the brush outline are pixel positions in the old drawing,
    /// so they go; the rows the brush selected stay selected.
    pub fn resize(&mut self, width: f64, height: f64) -> bool {
        let w = clamp_f64(width, 280.0, 1400.0);
        let h = clamp_f64(height, 220.0, 900.0);
        if (w, h) == (self.width, self.height) {
            return false;
        }
        self.width = w;
        self.height = h;
        self.hover = None;
        self.brush_rect = None;
        if let Ok(frame) = evaluate_notebook(self.id, &self.spec, &self.selection, w, h) {
            let old = core::mem::replace(&mut self.frame, frame);
            self.frame.assertion_ok = old.assertion_ok;
            self.frame.assertion_msg = old.assertion_msg;
        }
        true
    }

    /// Apply a user-edited `key=val` spec string.
    pub fn apply_spec(&mut self, raw: &str) -> Result<(), String> {
        match evaluate_notebook(self.id, raw, &self.selection, self.width, self.height) {
            Ok(frame) => {
                self.spec = frame.canonical_spec.clone();
                self.frame = frame;
                self.outputs_cleared = false;
                self.sync_params_cell_source();
                Ok(())
            }
            Err(e) => {
                self.frame.assertion_ok = false;
                self.frame.assertion_msg = e.clone();
                Err(e)
            }
        }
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
        let [from, to, _] = buttons(self.id);
        let next = toggle_pair(&self.spec, from, to);
        let _ = self.apply_spec(&next);
        let _ = self.run_all(self.last_run_ms);
    }

    /// Trigger documented falsification perturbation (`OK:` -> `FALSIFIED:`).
    pub fn falsify(&mut self) {
        let bad = buttons(self.id)[2];
        let _ = self.apply_spec(bad);
        let _ = self.run_all(self.last_run_ms);
    }

    /// Restore verified defaults and full selection.
    pub fn repair(&mut self) {
        self.spec = self.id.default_spec();
        self.selection = SelectionMask::all_selected(self.id.row_count());
        self.zoom = 1.0;
        self.pan_x = 0.0;
        self.pan_y = 0.0;
        self.brush_rect = None;
        let _ = self.run_all(self.last_run_ms);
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

    /// Commit a brush rectangle into the acyclic `SelectionMask` source node.
    pub fn commit_brush(&mut self, x0: f64, y0: f64, x1: f64, y1: f64) {
        let lo = clamp_f64(x0.min(x1) / self.width, 0.0, 1.0);
        let hi = clamp_f64(x0.max(x1) / self.width, 0.0, 1.0);
        let total = self.id.row_count();
        if (hi - lo) < 0.02 {
            self.selection = SelectionMask::all_selected(total);
            self.brush_rect = None;
        } else {
            self.selection = self.build_brush_mask(lo, hi, total);
            self.brush_rect = Some((x0, y0, x1, y1));
        }
        let _ = self.recompute();
    }

    fn build_brush_mask(&self, lo: f64, hi: f64, total: usize) -> SelectionMask {
        #[cfg(feature = "pack08")]
        if self.id == NotebookId::N08Survival {
            return crate::n08_survival::brush_mask(total, lo, hi);
        }
        #[cfg(feature = "pack05")]
        if self.id == NotebookId::N02CpiStl {
            let mut mask = SelectionMask::empty(total);
            let p = crate::n02_cpi_stl::N02Params::parse(&self.spec).unwrap_or_default();
            let span = (p.end_year - p.start_year).max(1) as f64;
            let y_lo = p.start_year + (lo * span).floor() as i32;
            let y_hi = p.start_year + (hi * span).ceil() as i32;
            for (idx, &(yr, _)) in crate::n02_cpi_stl::BLS_CPI_U.iter().enumerate() {
                let y = i32::from(yr);
                if y >= y_lo && y <= y_hi {
                    mask.select(idx);
                }
            }
            return mask;
        }
        let mut mask = SelectionMask::empty(total);
        let start = ((lo * (total as f64)).floor() as usize).min(total);
        let end = ((hi * (total as f64)).ceil() as usize).min(total);
        for idx in start..end {
            mask.select(idx);
        }
        mask
    }

    /// Strict ASCII crosshair telemetry for Canvas2D tooltip and `<output aria-live="polite">`.
    pub fn crosshair_text(&self) -> String {
        let mut out = String::with_capacity(48);
        match self.hover {
            Some((x, y)) => {
                out.push_str("Cursor (");
                out.push_str(&fmt_fixed2(x));
                out.push_str(", ");
                out.push_str(&fmt_fixed2(y));
                out.push(')');
            }
            None => out.push_str("Ready"),
        }
        out.push_str(" | zoom=");
        out.push_str(&fmt_fixed2(self.zoom));
        out.push_str("x | sel=");
        push_u32(&mut out, self.selection.selected_count() as u32);
        out.push('/');
        push_u32(&mut out, self.selection.len() as u32);
        out
    }

    /// Strict ASCII runtime pill for the sticky Colab toolbar.
    pub fn runtime_pill(&self) -> String {
        let status = if self.frame.assertion_ok {
            "OK"
        } else {
            "FALSIFIED"
        };
        let mut out = String::from("WASM | ChaCha8 | ");
        out.push_str(&fmt_fixed2(self.last_run_ms));
        out.push_str("ms | ");
        out.push_str(status);
        out
    }

    /// Strict ASCII execution timing & provenance footer for a code cell.
    pub fn cell_footer(&self, idx: usize) -> String {
        let Some(cell) = self.cells.get(idx) else {
            return String::new();
        };
        let status = if !self.frame.assertion_ok {
            "FALSIFIED"
        } else if cell.stale {
            "STALE"
        } else {
            "OK"
        };
        let exec = cell.execution_count.unwrap_or(0);
        let mut out = String::with_capacity(48);
        out.push_str(status);
        out.push_str(" | ");
        out.push_str(&fmt_fixed2(cell.last_ms));
        out.push_str("ms | exec #");
        push_u32(&mut out, exec);
        out.push_str(" | seed 0x");
        push_hex8(&mut out, self.id.seed());
        out
    }

    /// Add a scratch Code or Text cell at `insert_at` and focus it.
    pub fn insert_scratch_cell(&mut self, insert_at: usize, is_code: bool) -> String {
        let seq = self.next_scratch_seq;
        self.next_scratch_seq += 1;
        let mut id = String::from(if is_code {
            "scratch-code-"
        } else {
            "scratch-text-"
        });
        push_u32(&mut id, seq);
        let mut title = String::from(if is_code {
            "Scratch Code "
        } else {
            "Scratch Note "
        });
        push_u32(&mut title, seq);
        let cell = NotebookCell {
            id: id.clone(),
            title,
            kind: if is_code {
                CellKind::ScratchCode
            } else {
                CellKind::ScratchText
            },
            source: if is_code {
                "// Scratch code cell".into()
            } else {
                "### Scratch Note\n\nEdit **bold**, `code`, or [link](https://interactive.paiml.com).".into()
            },
            execution_count: None,
            stale: false,
            collapsed: false,
            editing: !is_code,
            last_ms: 0.0,
            is_scratch: true,
        };
        let pos = insert_at.min(self.cells.len());
        self.cells.insert(pos, cell);
        self.focused_idx = pos;
        id
    }

    /// Move cell up by one position.
    pub fn move_cell_up(&mut self, idx: usize) -> bool {
        if idx > 0 && idx < self.cells.len() {
            self.cells.swap(idx, idx - 1);
            self.focused_idx = idx - 1;
            true
        } else {
            false
        }
    }

    /// Move cell down by one position.
    pub fn move_cell_down(&mut self, idx: usize) -> bool {
        if idx + 1 < self.cells.len() {
            self.cells.swap(idx, idx + 1);
            self.focused_idx = idx + 1;
            true
        } else {
            false
        }
    }

    /// Duplicate a cell as a scratch copy right below `idx`.
    pub fn duplicate_cell(&mut self, idx: usize) -> Option<String> {
        let orig = self.cells.get(idx)?.clone();
        let seq = self.next_scratch_seq;
        self.next_scratch_seq += 1;
        let mut id = orig.id;
        id.push_str("-copy-");
        push_u32(&mut id, seq);
        let mut title = orig.title;
        title.push_str(" (Copy)");
        let copy = NotebookCell {
            id: id.clone(),
            title,
            kind: if orig.kind.is_code() {
                CellKind::ScratchCode
            } else {
                CellKind::ScratchText
            },
            source: orig.source,
            execution_count: None,
            stale: false,
            collapsed: false,
            editing: false,
            last_ms: 0.0,
            is_scratch: true,
        };
        let pos = (idx + 1).min(self.cells.len());
        self.cells.insert(pos, copy);
        self.focused_idx = pos;
        Some(id)
    }

    /// Delete a scratch cell (core notebook cells are preserved so required DOM markers remain).
    pub fn delete_cell(&mut self, idx: usize) -> bool {
        let Some(cell) = self.cells.get(idx) else {
            return false;
        };
        if !cell.is_scratch {
            return false;
        }
        self.cells.remove(idx);
        if self.focused_idx >= self.cells.len() && !self.cells.is_empty() {
            self.focused_idx = self.cells.len() - 1;
        }
        true
    }

    /// Toggle collapsed state of a cell.
    pub fn toggle_collapse(&mut self, idx: usize) {
        if let Some(cell) = self.cells.get_mut(idx) {
            cell.collapsed = !cell.collapsed;
        }
    }

    /// Toggle inline edit mode of a Markdown/scratch cell.
    pub fn toggle_edit(&mut self, idx: usize) {
        if let Some(cell) = self.cells.get_mut(idx) {
            cell.editing = !cell.editing;
        }
    }

    /// Update source text for a cell.
    pub fn update_cell_source(&mut self, idx: usize, source: String) {
        if let Some(cell) = self.cells.get_mut(idx) {
            cell.source = source;
        }
    }

    /// Move focus to the next cell.
    pub fn focus_next(&mut self) {
        if self.focused_idx + 1 < self.cells.len() {
            self.focused_idx += 1;
        }
    }

    /// Move focus to the previous cell.
    pub fn focus_prev(&mut self) {
        if self.focused_idx > 0 {
            self.focused_idx -= 1;
        }
    }

    /// Focus a cell by its ID.
    pub fn focus_by_id(&mut self, id: &str) -> Option<usize> {
        let idx = self.cells.iter().position(|c| c.id == id)?;
        self.focused_idx = idx;
        Some(idx)
    }

    /// Toggle DataFrame sort column/direction.
    pub fn toggle_df_sort(&mut self, col: usize) {
        if self.df_sort_col == Some(col) {
            self.df_sort_asc = !self.df_sort_asc;
        } else {
            self.df_sort_col = Some(col);
            self.df_sort_asc = true;
        }
    }

    /// Return DataFrame rows filtered by `df_filter` (case-insensitive) and sorted by `df_sort_col`.
    pub fn filtered_sorted_rows(&self) -> Vec<Vec<String>> {
        let needle = self.df_filter.trim().as_bytes();
        let mut idxs: Vec<usize> = (0..self.frame.table_rows.len())
            .filter(|&i| {
                needle.is_empty()
                    || self.frame.table_rows[i]
                        .iter()
                        .any(|c| contains_ci(c.as_bytes(), needle))
            })
            .collect();
        if let Some(col) = self.df_sort_col {
            let asc = self.df_sort_asc;
            for i in 1..idxs.len() {
                let mut j = i;
                while j > 0
                    && cmp_row(
                        &self.frame.table_rows[idxs[j]],
                        &self.frame.table_rows[idxs[j - 1]],
                        col,
                        asc,
                    )
                    .is_lt()
                {
                    idxs.swap(j, j - 1);
                    j -= 1;
                }
            }
        }
        idxs.into_iter()
            .map(|i| self.frame.table_rows[i].clone())
            .collect()
    }

    /// Encode compact versioned `#nb=` parameter-diff URL hash (`<= 2,048 B`, `base64url`).
    pub fn encode_hash(&self) -> Option<String> {
        let mut payload = String::with_capacity(self.spec.len() + 3);
        payload.push_str("v1:");
        for b in self.spec.bytes() {
            payload.push(if b == b'\n' { ';' } else { b as char });
        }
        let enc = base64url_encode(payload.as_bytes());
        if enc.len() > MAX_HASH_PAYLOAD_BYTES {
            return None;
        }
        let mut out = String::with_capacity(enc.len() + 4);
        out.push_str("#nb=");
        out.push_str(&enc);
        Some(out)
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
        let cells = self
            .cells
            .iter()
            .filter(|c| !c.source.trim().is_empty())
            .map(|c| ExportCell {
                id: c.id.clone(),
                cell_type: c.kind.export_type().into(),
                source: c.source.clone(),
                execution_count: c.execution_count,
            })
            .collect();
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
            cells,
        }
    }

    /// Emit canonical `.apr-nb.json` artifact (including user/scratch cells).
    pub fn export_apr_nb_json(&self) -> String {
        emit_apr_nb_json(&self.export_payload())
    }

    /// Emit canonical NBFormat v4.5 `.ipynb` artifact (including user/scratch cells).
    pub fn export_ipynb(&self) -> String {
        emit_ipynb_v45(&self.export_payload())
    }

    /// Emit XML-escaped `.svg` artifact directly from `PlotIr`.
    pub fn export_svg(&self) -> String {
        self.frame.plot.to_svg()
    }
}

fn push_spec_line(out: &mut String, line: &str) {
    if !out.is_empty() {
        out.push('\n');
    }
    out.push_str(line);
}

fn upsert_spec_kv(spec: &str, key: &str, value: &str) -> String {
    let mut next = String::with_capacity(spec.len() + key.len() + value.len() + 4);
    let mut replaced = false;
    for line in spec.lines().filter(|l| !l.trim().is_empty()) {
        if line.split_once('=').is_some_and(|(k, _)| k.trim() == key) {
            push_spec_line(&mut next, key);
            next.push('=');
            next.push_str(value);
            replaced = true;
        } else {
            push_spec_line(&mut next, line);
        }
    }
    if !replaced {
        push_spec_line(&mut next, key);
        next.push('=');
        next.push_str(value);
    }
    next
}

fn contains_ci(hay: &[u8], needle: &[u8]) -> bool {
    if needle.len() > hay.len() {
        return false;
    }
    let last = hay.len() - needle.len();
    for i in 0..=last {
        let mut ok = true;
        for j in 0..needle.len() {
            if !hay[i + j].eq_ignore_ascii_case(&needle[j]) {
                ok = false;
                break;
            }
        }
        if ok {
            return true;
        }
    }
    false
}

fn cmp_row(a: &[String], b: &[String], col: usize, asc: bool) -> core::cmp::Ordering {
    let sa = a.get(col).map(String::as_str).unwrap_or("");
    let sb = b.get(col).map(String::as_str).unwrap_or("");
    let ord = match (parse_f64_decimal(sa), parse_f64_decimal(sb)) {
        (Some(fa), Some(fb)) => fa.total_cmp(&fb),
        _ => sa.cmp(sb),
    };
    if asc {
        ord
    } else {
        ord.reverse()
    }
}

/// Format an integer as 8 lowercase hex digits without `core::fmt::LowerHex`.
pub fn push_hex8(out: &mut String, v: u64) {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    for shift in (0..8).rev() {
        out.push(HEX[((v >> (shift * 4)) & 0xf) as usize] as char);
    }
}

/// Append a decimal `i32` without `core::fmt::Display` overhead.
pub fn push_i32(out: &mut String, n: i32) {
    if n < 0 {
        out.push('-');
    }
    push_u32(out, n.unsigned_abs());
}

/// Append a decimal `u32` without `core::fmt::Display` overhead.
pub fn push_u32(out: &mut String, mut n: u32) {
    if n == 0 {
        out.push('0');
        return;
    }
    let mut buf = [0u8; 10];
    let mut len = 0;
    while n > 0 {
        buf[len] = b'0' + (n % 10) as u8;
        n /= 10;
        len += 1;
    }
    for &b in buf[..len].iter().rev() {
        out.push(b as char);
    }
}

/// Scenario pair (from, to) and falsifying spec of each notebook.
const BUTTONS: &[(NotebookId, [&str; 3])] = &[
    #[cfg(feature = "pack01")]
    (
        NotebookId::N01Anscombe,
        [
            "view=0",
            "view=1",
            "view=0\noutlier_y3=25.00\ndept_a_weight=1.00",
        ],
    ),
    #[cfg(feature = "pack05")]
    (
        NotebookId::N02CpiStl,
        [
            "period=10",
            "period=7",
            "start_year=1950\nend_year=2024\nperiod=10\ntrend_win=15\ncpi_scale=0.00",
        ],
    ),
    #[cfg(feature = "pack02")]
    (
        NotebookId::N03BiasVariance,
        [
            "model=0",
            "model=1",
            "degree=5\nlambda=-0.5000\nnoise_std=0.25\nmodel=0",
        ],
    ),
    #[cfg(feature = "pack04")]
    (
        NotebookId::N04RocPrDrift,
        [
            "drift_shift=0.45",
            "drift_shift=1.20",
            "drift_shift=0.45\ntemp_scale=1.35\nbins=10\npos_rate=0.00",
        ],
    ),
    #[cfg(feature = "pack03")]
    (
        NotebookId::N05RnaseqVolcano,
        [
            "lfc_thresh=1.00",
            "lfc_thresh=2.00",
            "lfc_thresh=1.00\nfdr_alpha=0.0000\nmin_base_mean=10.00",
        ],
    ),
    #[cfg(feature = "pack06")]
    (
        NotebookId::N06BioAlign,
        [
            "view=0",
            "view=1",
            "view=0\nkd_window=8\nkmer_k=3\ngap_open=10\ngap_extend=1",
        ],
    ),
    #[cfg(feature = "pack08")]
    (
        NotebookId::N08Survival,
        ["weight=0", "weight=1", "horizon=1\nalpha=0.05\nweight=0"],
    ),
    #[cfg(feature = "pack07")]
    (
        NotebookId::N07BayesianAb,
        [
            "prior=0",
            "prior=1",
            "rate_a=0.10\nrate_b=0.10\nvisitors=40\nprior=0",
        ],
    ),
    #[cfg(feature = "pack09")]
    (
        NotebookId::N09Resampling,
        ["stat=0", "stat=1", "shift=0.00"],
    ),
    #[cfg(feature = "pack11")]
    (NotebookId::N11Pca, ["scale=0", "scale=1", "tilt=30"]),
    #[cfg(feature = "pack12")]
    (NotebookId::N12Kmeans, ["k=3", "k=5", "shift=2.00"]),
    #[cfg(feature = "pack13")]
    (
        NotebookId::N13Optimizers,
        ["surface=0", "surface=1", "step=2.20"],
    ),
    #[cfg(feature = "pack14")]
    (
        NotebookId::N14Conformal,
        ["method=0", "method=1", "shift=1.00"],
    ),
    #[cfg(feature = "pack10")]
    (NotebookId::N10Power, ["tails=2", "tails=1", "n=30"]),
];

/// The Scenario and Falsify buttons of `id`; notebooks built on `nb_kit` keep theirs there.
fn buttons(id: NotebookId) -> [&'static str; 3] {
    let own = BUTTONS.iter().find(|b| b.0 == id).map(|b| b.1);
    #[cfg(feature = "kit")]
    let own = own.or(Some(crate::nb_kit::buttons(id)));
    own.unwrap_or([""; 3])
}

fn toggle_pair(spec: &str, a: &str, b: &str) -> String {
    let mut out = String::with_capacity(spec.len() + 8);
    for (i, line) in spec.lines().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        let t = line.trim();
        if t == a {
            out.push_str(b);
        } else if t == b {
            out.push_str(a);
        } else {
            out.push_str(line);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::validate_ipynb;

    #[test]
    fn colab_controller_exercises_all_cells_params_df_and_exports() {
        let mut c = NotebookController::new(
            NotebookId::N01Anscombe,
            640.0,
            360.0,
            "sha1".into(),
            "wasm1".into(),
            "abc1234".into(),
        );
        assert_eq!(c.mode.touch_action(), "pan-y");
        assert_eq!(c.mode.css_class(), "nb-pan");
        assert!(c.mode.label().contains("Pan"));
        c.toggle_mode();
        assert_eq!(c.mode.touch_action(), "none");
        assert_eq!(c.mode.css_class(), "nb-brush");
        assert!(c.mode.label().contains("Brush"));
        c.toggle_mode();

        assert!(c.crosshair_text().starts_with("Ready"));
        assert!(c.set_hover(100.0, 80.0).contains("100.00"));
        assert!(c.runtime_pill().starts_with("WASM | ChaCha8 |"));
        assert!(c.runtime_pill().ends_with("| OK"));
        assert!(c.cell_footer(1).starts_with("OK |"));
        assert_eq!(c.cell_footer(999), "");
        assert_eq!(c.cells[0].gutter_label(), "[ ]");
        assert_eq!(c.cells[1].gutter_label(), "[1]");

        // Stale + run_cell + clear_outputs + restart_and_run_all + reset_params
        c.mark_downstream_stale();
        assert!(c.cells[2].stale);
        assert!(c.cell_footer(2).starts_with("STALE |"));
        c.run_cell(1, 1.2).unwrap();
        assert!(!c.cells[2].stale);
        c.run_cell(0, 0.5).unwrap();
        c.run_cell(999, 0.5).unwrap();

        c.set_param_value("outlier_y3", "14.00", 0.9).unwrap();
        assert!(c.spec.contains("outlier_y3=14.00"));
        assert!(c.set_param_value("unknown_k", "1", 0.9).is_err());
        assert!(!c.param_pairs().is_empty());
        assert!(c.runtime_pill().ends_with("| FALSIFIED"));
        assert!(c.cell_footer(1).starts_with("FALSIFIED |"));
        c.frame.assertion_ok = true;

        // Restart & Run All preserves user params (outlier_y3=14.00) while resetting exec count
        c.restart_and_run_all(0.7).unwrap();
        assert!(c.spec.contains("outlier_y3=14.00"));
        assert_eq!(c.exec_counter, 4);

        c.clear_outputs();
        assert!(c.outputs_cleared);
        assert_eq!(c.cells[1].execution_count, None);

        c.reset_params(0.6);
        assert!(c.spec.contains("outlier_y3=12.74"));

        // Scratch cells, move, duplicate, delete, collapse, edit, focus
        let sc_id = c.insert_scratch_cell(2, true);
        let sc_idx = c.focus_by_id(&sc_id).unwrap();
        c.run_cell(sc_idx, 0.3).unwrap();
        assert!(c.cells[sc_idx].execution_count.is_some());
        let st_id = c.insert_scratch_cell(0, false);
        assert_eq!(c.focus_by_id(&st_id), Some(0));
        assert!(!c.move_cell_up(0));
        assert!(c.move_cell_down(0));
        assert!(c.move_cell_up(1));
        assert!(!c.move_cell_down(c.cells.len() - 1));
        let dup_id = c.duplicate_cell(0).unwrap();
        let dup_code_id = c.duplicate_cell(2).unwrap();
        c.toggle_collapse(0);
        c.toggle_edit(0);
        c.update_cell_source(0, "Updated markdown".into());
        c.focus_next();
        c.focus_prev();
        assert!(!c.delete_cell(999));
        let params_idx = c
            .cells
            .iter()
            .position(|x| x.kind == CellKind::Params)
            .unwrap();
        assert!(!c.delete_cell(params_idx));
        let d1 = c.focus_by_id(&dup_id).unwrap();
        assert!(c.delete_cell(d1));
        let d2 = c.focus_by_id(&dup_code_id).unwrap();
        assert!(c.delete_cell(d2));
        // Delete last cell to cover focused_idx clamping
        let last_scratch = c.insert_scratch_cell(c.cells.len(), true);
        let last_idx = c.focus_by_id(&last_scratch).unwrap();
        assert!(c.delete_cell(last_idx));

        // DataFrame filtering & sorting (numeric + string, asc + desc, mismatch & long needle)
        c.df_filter = "i".into();
        let _ = c.filtered_sorted_rows();
        c.df_filter = "zzzz_no_such_row_longer_than_any_cell_value_in_table".into();
        assert!(c.filtered_sorted_rows().is_empty());
        c.df_filter = "qx".into();
        assert!(c.filtered_sorted_rows().is_empty());
        c.df_filter.clear();
        c.toggle_df_sort(0);
        let _ = c.filtered_sorted_rows();
        c.toggle_df_sort(0);
        let _ = c.filtered_sorted_rows();
        c.toggle_df_sort(1);
        let _ = c.filtered_sorted_rows();

        // Run params cell directly (triggers downstream cells) + non-params code cell + set_param_value with blank/comment lines
        let params_idx = c.focus_by_id("params").unwrap();
        c.run_cell(params_idx, 1.0).expect("run params");
        let plot_idx = c.focus_by_id("plot").unwrap();
        c.run_cell(plot_idx, 0.5).expect("run plot");
        let dup_params = c.duplicate_cell(params_idx).expect("dup code cell");
        let dp_idx = c.focus_by_id(&dup_params).unwrap();
        assert!(c.delete_cell(dp_idx));
        c.spec = format!("\n# comment\n{}\n", c.spec);
        c.set_param_value("view", "1", 0.5)
            .expect("set param with blank and comment lines");
        let mut neg_buf = String::new();
        push_i32(&mut neg_buf, -42);
        assert_eq!(neg_buf, "-42");

        // Zoom, pan, resize, brush, hash, exports
        c.apply_wheel(-10.0);
        c.apply_wheel(10.0);
        c.apply_pan(10.0, -5.0);
        c.resize(375.0, 480.0);
        c.commit_brush(100.0, 10.0, 220.0, 100.0);
        assert!(c.brush_rect.is_some());
        c.commit_brush(100.0, 10.0, 101.0, 11.0);
        assert!(c.brush_rect.is_none());

        let hash = c.encode_hash().expect("hash");
        assert!(hash.len() <= MAX_HASH_BYTES);
        c.decode_and_apply_hash(&hash).expect("roundtrip");
        assert!(c.decode_and_apply_hash("bad").is_err());
        assert!(c
            .decode_and_apply_hash(&format!("#nb={}", "A".repeat(MAX_HASH_PAYLOAD_BYTES + 1)))
            .is_err());
        let saved = c.spec.clone();
        c.spec = "k=".to_string() + &"a".repeat(2000);
        assert!(c.encode_hash().is_none());
        c.spec = saved;

        let j = c.export_apr_nb_json();
        assert!(j.contains("\"cells\""));
        validate_ipynb(&c.export_ipynb()).expect("valid ipynb");
        assert!(c.export_svg().starts_with("<svg"));
    }

    const ALL: [NotebookId; 10] = [
        NotebookId::N01Anscombe,
        NotebookId::N02CpiStl,
        NotebookId::N03BiasVariance,
        NotebookId::N04RocPrDrift,
        NotebookId::N05RnaseqVolcano,
        NotebookId::N06BioAlign,
        NotebookId::N15CartPruning,
        NotebookId::N16LogisticPlatt,
        NotebookId::N17MichaelisMenten,
        NotebookId::N18Drift,
    ];

    fn controller(id: NotebookId, w: f64, h: f64) -> NotebookController {
        NotebookController::new(id, w, h, "dsha".into(), "wsha".into(), "gsha".into())
    }

    #[test]
    fn every_scenario_button_redraws_the_plot_and_comes_back() {
        for id in ALL {
            let mut c = controller(id, 640.0, 380.0);
            let first = c.frame.plot.clone();
            c.cycle_scenario();
            assert_ne!(c.frame.plot, first, "{id:?} kept the plot");
            c.cycle_scenario();
            assert_eq!(c.frame.plot, first, "{id:?} lost the plot");
        }
    }

    #[test]
    fn resizing_lays_out_like_a_fresh_load_and_keeps_what_the_reader_did() {
        assert_eq!(layout_for_width(343.0), (343.0, 460.0));
        assert_eq!(layout_for_width(540.0), (540.0, 380.0));
        assert_eq!(layout_for_width(0.0), (640.0, 380.0));
        for id in ALL {
            let mut c = controller(id, 900.0, 380.0);
            c.commit_brush(100.0, 20.0, 300.0, 140.0);
            c.set_hover(100.0, 80.0);
            let selection = c.selection.clone();
            assert!(!c.resize(900.0, 380.0));
            assert!(c.brush_rect.is_some() && c.hover.is_some());
            assert!(c.resize(343.0, 460.0));
            assert!(c.brush_rect.is_none() && c.hover.is_none());
            assert_eq!(c.selection, selection);

            let mut kept = controller(id, 900.0, 380.0);
            assert!(kept.resize(343.0, 460.0));
            let fresh = controller(id, 343.0, 460.0);
            assert_eq!(kept.frame.plot, fresh.frame.plot, "{id:?}");
            assert_eq!(kept.exec_counter, fresh.exec_counter);

            kept.clear_outputs();
            assert!(kept.apply_spec("invalid_line_no_eq").is_err());
            let error = kept.frame.assertion_msg.clone();
            assert!(kept.resize(900.0, 380.0));
            assert!(kept.outputs_cleared);
            assert!(!kept.frame.assertion_ok);
            assert_eq!(kept.frame.assertion_msg, error);

            // Parameters that cannot be evaluated keep the last good drawing.
            kept.spec = "invalid_line_no_eq".into();
            let last = kept.frame.plot.clone();
            assert!(kept.resize(343.0, 460.0));
            assert_eq!(kept.frame.plot, last);
        }
    }

    #[test]
    fn colab_controller_covers_all_six_notebooks_scenarios_falsify_and_repair() {
        for id in ALL {
            let mut c = controller(id, 640.0, 380.0);
            c.cycle_scenario();
            c.cycle_scenario();
            c.commit_brush(100.0, 20.0, 300.0, 140.0);
            c.falsify();
            assert!(!c.frame.assertion_ok, "{id:?} should falsify");
            c.repair();
            assert!(c.frame.assertion_ok, "{id:?} should repair");
            assert!(c.apply_spec("invalid_line_no_eq").is_err());
            c.spec = "invalid_line_no_eq".into();
            assert!(c.recompute().is_err());
            c.repair();
            c.toggle_collapse(999);
            c.toggle_edit(999);
            c.update_cell_source(999, "ignored".into());
            c.focused_idx = 0;
            c.focus_prev();
            assert_eq!(c.focused_idx, 0);
            c.focused_idx = c.cells.len().saturating_sub(1);
            c.focus_next();
            assert_eq!(c.focused_idx, c.cells.len().saturating_sub(1));
        }
    }
}

#[cfg(test)]
mod cl_547_edge_pins {
    use super::*;

    #[test]
    fn layout_for_width_switches_to_default_width_below_280_css_px() {
        assert_eq!(layout_for_width(279.0), (640.0, 380.0));
        assert_eq!(layout_for_width(280.0), (280.0, 460.0));
    }

    #[test]
    fn cell_kind_is_code_downstream_and_export_table() {
        let table = [
            (CellKind::Markdown, false, false, "markdown"),
            (CellKind::Params, true, false, "code"),
            (CellKind::Plot, true, true, "code"),
            (CellKind::DataFrame, true, true, "code"),
            (CellKind::Assertion, true, true, "code"),
            (CellKind::ScratchCode, true, false, "code"),
            (CellKind::ScratchText, false, false, "markdown"),
        ];
        for (kind, is_code, downstream, export) in table {
            assert_eq!(kind.is_code(), is_code, "{kind:?} is_code");
            assert_eq!(
                kind.is_downstream_of_params(),
                downstream,
                "{kind:?} downstream"
            );
            assert_eq!(kind.export_type(), export, "{kind:?} export_type");
        }
    }
}

#[cfg(test)]
mod cl_555_toggle_pair_pins {
    use super::*;

    #[test]
    fn cycle_scenario_swaps_the_view_line_both_ways_and_keeps_other_lines() {
        let mut c = NotebookController::new(
            NotebookId::N01Anscombe,
            640.0,
            380.0,
            "dsha".into(),
            "wsha".into(),
            "gsha".into(),
        );
        c.spec = "  view=0\noutlier_y3=12.74\ndept_a_weight=1.00".into();
        c.cycle_scenario();
        assert_eq!(c.spec, "view=1\noutlier_y3=12.74\ndept_a_weight=1.00");
        c.cycle_scenario();
        assert_eq!(c.spec, "view=0\noutlier_y3=12.74\ndept_a_weight=1.00");
    }
}
