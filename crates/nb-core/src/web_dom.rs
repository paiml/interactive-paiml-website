//! Ultra-compact browser Colab DOM host for all `nb-pack-*-web` crates (`wasm32` + `web`).
//! Zero `innerHTML`, zero `element.style.*` (strictly `hidden` attribute & CSS classes).

use std::cell::RefCell;
use std::rc::Rc;

use js_sys::Array;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{
    AddEventListenerOptions, Blob, BlobPropertyBag, Document, Element, Event, HtmlCanvasElement,
    HtmlElement, HtmlInputElement, HtmlSelectElement, HtmlTextAreaElement, KeyboardEvent,
    PointerEvent, Url, WheelEvent, Window,
};

use crate::colab::{
    layout_for_width, push_hex8, push_u32, InteractionMode, NotebookCell, NotebookController,
    ParamViewMode, SidebarTab,
};
use crate::keys::{shortcut_for, KeyTarget, Modifiers, Shortcut};
use crate::markdown::{match_span, parse_heading_line};
use crate::web_render::paint_canvas;
use crate::NotebookId;

#[inline(never)]
fn qs(scope: &Element, sel: &str) -> Option<Element> {
    scope.query_selector(sel).ok().flatten()
}

#[inline(never)]
fn cell_sec(scope: &Element, cid: &str) -> Option<Element> {
    qs(scope, &sel3("section.nb-cell[data-cell-id=\"", cid, "\"]"))
}

#[inline(never)]
fn has_attr(el: &Element, k: &str) -> bool {
    el.get_attribute(k).is_some()
}

#[inline(never)]
fn set_attr(el: &Element, k: &str, v: &str) {
    let _ = el.set_attribute(k, v);
}

#[inline(never)]
fn set_hidden(el: &Element, hidden: bool) {
    if hidden {
        let _ = el.set_attribute("hidden", "");
    } else {
        let _ = el.remove_attribute("hidden");
    }
}

#[inline(never)]
fn hid_q(scope: &Element, sel: &str, hidden: bool) {
    if let Some(el) = qs(scope, sel) {
        set_hidden(&el, hidden);
    }
}

#[inline(never)]
fn txt_q(scope: &Element, sel: &str, txt: &str) {
    if let Some(el) = qs(scope, sel) {
        el.set_text_content(Some(txt));
    }
}

#[inline(never)]
fn attr_q(scope: &Element, sel: &str, k: &str, v: &str) {
    if let Some(el) = qs(scope, sel) {
        set_attr(&el, k, v);
    }
}

#[inline(never)]
fn get_val(el: &Element) -> String {
    if let Some(i) = el.dyn_ref::<HtmlInputElement>() {
        i.value()
    } else if let Some(t) = el.dyn_ref::<HtmlTextAreaElement>() {
        t.value()
    } else if let Some(s) = el.dyn_ref::<HtmlSelectElement>() {
        s.value()
    } else {
        String::new()
    }
}

#[inline(never)]
fn set_val(el: &Element, v: &str) {
    if let Some(i) = el.dyn_ref::<HtmlInputElement>() {
        i.set_value(v);
    } else if let Some(t) = el.dyn_ref::<HtmlTextAreaElement>() {
        t.set_value(v);
    } else if let Some(s) = el.dyn_ref::<HtmlSelectElement>() {
        s.set_value(v);
    }
}

#[inline(never)]
fn sel3(a: &str, b: &str, c: &str) -> String {
    let mut s = String::with_capacity(a.len() + b.len() + c.len());
    s.push_str(a);
    s.push_str(b);
    s.push_str(c);
    s
}

#[inline(never)]
fn focus_el(el: Option<Element>) {
    if let Some(he) = el.and_then(|e| e.dyn_into::<HtmlElement>().ok()) {
        let _ = he.focus();
    }
}

#[inline(never)]
fn clear_children(el: &Element) {
    while let Some(child) = el.first_child() {
        let _ = el.remove_child(&child);
    }
}

#[inline(never)]
fn mk(doc: &Document, tag: &str, attrs: &[(&str, &str)], text: &str) -> Option<Element> {
    let el = doc.create_element(tag).ok()?;
    for &(k, v) in attrs {
        let _ = el.set_attribute(k, v);
    }
    if !text.is_empty() {
        el.set_text_content(Some(text));
    }
    Some(el)
}

#[inline(never)]
fn append_child(parent: &Element, child: &Element) {
    let _ = parent.append_child(child);
}

struct MountedNotebook {
    window: Window,
    doc: Document,
    scope: Element,
    canvas: HtmlCanvasElement,
    ctrl: NotebookController,
    dragging: bool,
    drag_start: (f64, f64),
    last_pt: (f64, f64),
    spec_err: bool,
}

impl MountedNotebook {
    fn render_and_sync(&mut self) {
        hid_q(&self.scope, ".poster", !self.ctrl.outputs_cleared);
        set_attr(&self.canvas, "class", self.ctrl.mode.css_class());
        txt_q(&self.scope, "[data-nb-mode]", self.ctrl.mode.label());
        txt_q(&self.scope, "[data-nb-live]", &self.ctrl.crosshair_text());
        txt_q(
            &self.scope,
            "[data-nb-assertion]",
            &self.ctrl.frame.assertion_msg,
        );
        txt_q(
            &self.scope,
            "[data-nb-telemetry]",
            &self.ctrl.frame.telemetry,
        );
        let ok = self.ctrl.frame.assertion_ok;
        attr_q(
            &self.scope,
            "[data-nb-assertion]",
            "data-assertion-state",
            if ok { "ok" } else { "falsified" },
        );
        if let Some(ta) = qs(&self.scope, "[data-nb-spec]") {
            let focused = self
                .doc
                .active_element()
                .is_some_and(|ae| has_attr(&ae, "data-nb-spec"));
            if !focused && !self.spec_err {
                set_val(&ta, &self.ctrl.spec);
            }
        }
        self.sync_params();
        self.sync_status(ok);
        self.sync_cells();
        self.sync_sidebar();
        self.sync_table();
        self.sync_share_url();
    }

    fn sync_params(&self) {
        for (k, v) in self.ctrl.param_pairs() {
            if let Some(el) = qs(&self.scope, &sel3("[data-nb-param=\"", &k, "\"]")) {
                set_val(&el, &v);
            }
            txt_q(&self.scope, &sel3("[data-nb-param-val=\"", &k, "\"]"), &v);
        }
        hid_q(
            &self.scope,
            "[data-nb-param-form]",
            self.ctrl.param_view == ParamViewMode::Code,
        );
        hid_q(
            &self.scope,
            "[data-nb-param-code]",
            self.ctrl.param_view == ParamViewMode::Form,
        );
        for (mode, val) in [
            (ParamViewMode::Form, "form"),
            (ParamViewMode::Code, "code"),
            (ParamViewMode::Both, "both"),
        ] {
            attr_q(
                &self.scope,
                &sel3("[data-nb-param-view=\"", val, "\"]"),
                "aria-pressed",
                if self.ctrl.param_view == mode {
                    "true"
                } else {
                    "false"
                },
            );
        }
    }

    fn sync_status(&self, ok: bool) {
        txt_q(
            &self.scope,
            "[data-nb-runtime-pill]",
            &self.ctrl.runtime_pill(),
        );
        let mut s = String::new();
        push_u32(&mut s, self.ctrl.selection.selected_count() as u32);
        s.push('/');
        push_u32(&mut s, self.ctrl.selection.len() as u32);
        txt_q(&self.scope, "[data-nb-kpi-sel]", &s);
        let mut ec = String::from("#");
        push_u32(&mut ec, self.ctrl.exec_counter);
        txt_q(&self.scope, "[data-nb-kpi-exec]", &ec);
        txt_q(
            &self.scope,
            "[data-nb-kpi-status]",
            if ok { "OK" } else { "FALSIFIED" },
        );
        hid_q(&self.scope, "[data-nb-error-banner]", ok);
        if !ok {
            txt_q(
                &self.scope,
                "[data-nb-error-msg]",
                &self.ctrl.frame.assertion_msg,
            );
        }
    }

    /// Lay the plot out for the width it is shown at, then paint it. A plot hidden by cleared
    /// outputs or a folded cell has no width; it keeps its layout until it is shown again.
    fn fit_plot(&mut self) {
        let shown = self.canvas.get_bounding_client_rect().width();
        let (w, h) = layout_for_width(shown);
        if shown > 0.0 && self.ctrl.resize(w, h) {
            txt_q(&self.scope, "[data-nb-live]", &self.ctrl.crosshair_text());
            txt_q(
                &self.scope,
                "[data-nb-telemetry]",
                &self.ctrl.frame.telemetry,
            );
        }
        paint_canvas(&self.canvas, self.window.device_pixel_ratio(), &self.ctrl);
    }

    /// Show what each cell's state says, then draw the plot, which that may have revealed.
    fn sync_cells(&mut self) {
        for (idx, cell) in self.ctrl.cells.iter().enumerate() {
            let Some(sec) = cell_sec(&self.scope, &cell.id) else {
                continue;
            };
            set_attr(
                &sec,
                "class",
                if idx == self.ctrl.focused_idx {
                    "nb-cell is-focused"
                } else {
                    "nb-cell"
                },
            );
            txt_q(&sec, "[data-nb-cell-run]", &cell.gutter_label());
            hid_q(&sec, "[data-nb-cell-stale]", !cell.stale);
            hid_q(&sec, ".nb-cell-body", cell.collapsed);
            hid_q(
                &sec,
                ".nb-cell-output",
                cell.collapsed || (self.ctrl.outputs_cleared && cell.kind.is_code()),
            );
            txt_q(&sec, "[data-nb-cell-footer]", &self.ctrl.cell_footer(idx));
            if !cell.kind.is_code() {
                hid_q(&sec, ".nb-md-preview", cell.editing);
                hid_q(&sec, ".nb-md-editor-wrap", !cell.editing);
            }
        }
        self.fit_plot();
    }

    fn sync_sidebar(&self) {
        hid_q(&self.scope, "[data-nb-sidebar]", !self.ctrl.sidebar_open);
        let exp = if self.ctrl.sidebar_open {
            "true"
        } else {
            "false"
        };
        attr_q(
            &self.scope,
            "[data-nb-toggle-sidebar]",
            "aria-expanded",
            exp,
        );
        if !self.ctrl.sidebar_open {
            return;
        }
        let outline = self.ctrl.sidebar_tab == SidebarTab::Outline;
        hid_q(&self.scope, "[data-nb-outline-panel]", !outline);
        hid_q(&self.scope, "[data-nb-vars-panel]", outline);
        attr_q(
            &self.scope,
            "[data-nb-tab=\"outline\"]",
            "aria-pressed",
            if outline { "true" } else { "false" },
        );
        attr_q(
            &self.scope,
            "[data-nb-tab=\"vars\"]",
            "aria-pressed",
            if outline { "false" } else { "true" },
        );
        self.sync_sidebar_outline();
        self.sync_sidebar_vars();
    }

    fn sync_sidebar_outline(&self) {
        let Some(ol) = qs(&self.scope, "[data-nb-outline-list]") else {
            return;
        };
        clear_children(&ol);
        for cell in &self.ctrl.cells {
            let href = sel3("#cell-", &cell.id, "");
            if let (Some(li), Some(a)) = (
                mk(&self.doc, "li", &[], ""),
                mk(&self.doc, "a", &[("href", &href)], &cell.title),
            ) {
                append_child(&li, &a);
                append_child(&ol, &li);
            }
        }
    }

    fn sync_sidebar_vars(&self) {
        let Some(dl) = qs(&self.scope, "[data-nb-vars-list]") else {
            return;
        };
        clear_children(&dl);
        for (k, v) in self.ctrl.param_pairs() {
            append_kv(&self.doc, &dl, &k, &v);
        }
        let mut seed_s = String::from("0x");
        push_hex8(&mut seed_s, self.ctrl.id.seed());
        append_kv(&self.doc, &dl, "seed", &seed_s);
        let mut ec_s = String::new();
        push_u32(&mut ec_s, self.ctrl.exec_counter);
        append_kv(&self.doc, &dl, "exec_count", &ec_s);
    }

    fn sync_table(&self) {
        if let Some(thead) = qs(&self.scope, "[data-nb-thead]") {
            clear_children(&thead);
            if let Some(tr) = mk(&self.doc, "tr", &[], "") {
                for (i, hdr) in self.ctrl.frame.table_headers.iter().enumerate() {
                    let mut idx_s = String::new();
                    push_u32(&mut idx_s, i as u32);
                    let arrow = if self.ctrl.df_sort_col == Some(i) {
                        if self.ctrl.df_sort_asc {
                            " [ASC]"
                        } else {
                            " [DESC]"
                        }
                    } else {
                        ""
                    };
                    let lbl = sel3(hdr, arrow, "");
                    if let (Some(th), Some(btn)) = (
                        mk(&self.doc, "th", &[], ""),
                        mk(
                            &self.doc,
                            "button",
                            &[
                                ("type", "button"),
                                ("class", "nb-sort-btn"),
                                ("data-nb-sort-col", &idx_s),
                            ],
                            &lbl,
                        ),
                    ) {
                        append_child(&th, &btn);
                        append_child(&tr, &th);
                    }
                }
                append_child(&thead, &tr);
            }
        }
        self.sync_tbody();
    }

    fn sync_tbody(&self) {
        let Some(tbody) = qs(&self.scope, "[data-nb-table]") else {
            return;
        };
        clear_children(&tbody);
        if self.ctrl.outputs_cleared {
            return;
        }
        for row in self.ctrl.filtered_sorted_rows() {
            if let Some(tr) = mk(&self.doc, "tr", &[], "") {
                for cell in &row {
                    if let Some(td) = mk(&self.doc, "td", &[], cell) {
                        append_child(&tr, &td);
                    }
                }
                append_child(&tbody, &tr);
            }
        }
    }

    fn sync_share_url(&self) {
        let Some(hash) = self.ctrl.encode_hash() else {
            return;
        };
        if let Ok(hist) = self.window.history() {
            let _ = hist.replace_state_with_url(&JsValue::NULL, "", Some(&hash));
        }
        let full = self.window.location().href().unwrap_or(hash);
        if let Some(inp) = qs(&self.scope, "[data-nb-share]") {
            set_val(&inp, &full);
        }
    }

    fn rebuild_dom_order(&self) {
        let Some(stream) = qs(&self.scope, "[data-nb-cell-stream]") else {
            return;
        };
        for cell in &self.ctrl.cells {
            let existing = cell_sec(&self.scope, &cell.id);
            let is_new = existing.is_none();
            if let Some(n) = existing.or_else(|| clone_scratch_cell(&self.scope, cell)) {
                append_child(&stream, &n);
                if is_new && !cell.kind.is_code() {
                    self.render_md(&cell.id, &cell.source);
                }
            }
        }
        self.prune_deleted_scratch(&stream);
    }

    fn prune_deleted_scratch(&self, stream: &Element) {
        let Ok(list) = self
            .doc
            .query_selector_all("section.nb-cell[data-nb-scratch=\"1\"]")
        else {
            return;
        };
        for i in 0..list.length() {
            let Some(el) = list.item(i).and_then(|n| n.dyn_into::<Element>().ok()) else {
                continue;
            };
            let cid = el.get_attribute("data-cell-id").unwrap_or_default();
            if !self.ctrl.cells.iter().any(|c| c.id == cid) {
                let _ = stream.remove_child(&el);
            }
        }
    }

    fn render_md(&self, cell_id: &str, src: &str) {
        let Some(preview) = cell_sec(&self.scope, cell_id).and_then(|s| qs(&s, ".nb-md-preview"))
        else {
            return;
        };
        clear_children(&preview);
        render_md_stream(&self.doc, &preview, src);
    }

    fn trigger_text_download(&self, filename: &str, mime: &str, body: &str) {
        let parts = Array::new();
        parts.push(&JsValue::from_str(body));
        let opts = BlobPropertyBag::new();
        opts.set_type(mime);
        if let Ok(blob) = Blob::new_with_str_sequence_and_options(&parts, &opts) {
            download_blob(&self.doc, filename, &blob);
        }
    }

    fn trigger_png_download(&self) {
        let doc = self.doc.clone();
        let fname = sel3(self.ctrl.id.slug(), ".png", "");
        let cb = Closure::once(move |blob_opt: JsValue| {
            if let Ok(blob) = blob_opt.dyn_into::<Blob>() {
                download_blob(&doc, &fname, &blob);
            }
        });
        let _ = self
            .canvas
            .to_blob_with_type(cb.as_ref().unchecked_ref(), "image/png");
        cb.forget();
    }
}

#[inline(never)]
fn download_blob(doc: &Document, filename: &str, blob: &Blob) {
    let Ok(url) = Url::create_object_url_with_blob(blob) else {
        return;
    };
    if let Some(he) = mk(doc, "a", &[("href", &url), ("download", filename)], "")
        .and_then(|e| e.dyn_into::<HtmlElement>().ok())
    {
        he.click();
    }
}

#[inline(never)]
fn append_kv(doc: &Document, dl: &Element, k: &str, v: &str) {
    if let (Some(dt), Some(dd)) = (mk(doc, "dt", &[], k), mk(doc, "dd", &[], v)) {
        append_child(dl, &dt);
        append_child(dl, &dd);
    }
}

fn append_span(doc: &Document, parent: &Element, txt: &str) {
    if !txt.is_empty() {
        if let Some(sp) = mk(doc, "span", &[], txt) {
            append_child(parent, &sp);
        }
    }
}

#[inline(never)]
fn render_md_inline(doc: &Document, parent: &Element, s: &str) {
    let (mut i, mut start) = (0, 0);
    while i < s.len() {
        if let Some((tag, href, txt, next_i)) = match_span(s, i) {
            append_span(doc, parent, s.get(start..i).unwrap_or_default());
            let attrs: &[(&str, &str)] = if href.is_empty() {
                &[]
            } else {
                &[("href", href), ("rel", "noopener")]
            };
            if let Some(node) = mk(doc, tag, attrs, txt) {
                append_child(parent, &node);
            }
            i = next_i;
            start = next_i;
        } else {
            i += 1;
        }
    }
    append_span(doc, parent, s.get(start..).unwrap_or_default());
}

fn try_render_heading(doc: &Document, preview: &Element, line: &str) -> bool {
    let Some((level, rest)) = parse_heading_line(line) else {
        return false;
    };
    let tag = match level {
        3 => "h3",
        4 => "h4",
        5 => "h5",
        _ => "h6",
    };
    if let Some(h) = mk(doc, tag, &[], "") {
        render_md_inline(doc, &h, rest);
        append_child(preview, &h);
    }
    true
}

fn append_bullet(doc: &Document, preview: &Element, ul: &mut Option<Element>, item: &str) {
    if ul.is_none() {
        if let Some(u) = mk(doc, "ul", &[], "") {
            append_child(preview, &u);
            *ul = Some(u);
        }
    }
    if let (Some(list), Some(li)) = (ul.as_ref(), mk(doc, "li", &[], "")) {
        render_md_inline(doc, &li, item.trim());
        append_child(list, &li);
    }
}

#[inline(never)]
fn render_md_stream(doc: &Document, preview: &Element, src: &str) {
    let mut ul: Option<Element> = None;
    for line in src.lines().map(str::trim) {
        if line.is_empty() || try_render_heading(doc, preview, line) {
            ul = None;
        } else if let Some(item) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            append_bullet(doc, preview, &mut ul, item);
        } else {
            ul = None;
            if let Some(p) = mk(doc, "p", &[], "") {
                render_md_inline(doc, &p, line);
                append_child(preview, &p);
            }
        }
    }
}

#[inline(never)]
fn clone_scratch_cell(scope: &Element, cell: &NotebookCell) -> Option<Element> {
    let base = qs(scope, "section.nb-cell[data-cell-id=\"prose-1\"]")?;
    let sec = base
        .clone_node_with_deep(true)
        .ok()?
        .dyn_into::<Element>()
        .ok()?;
    set_attr(&sec, "id", &sel3("cell-", &cell.id, ""));
    set_attr(&sec, "data-cell-id", &cell.id);
    set_attr(&sec, "data-nb-scratch", "1");
    hid_q(&sec, "[data-nb-cell-del]", false);
    let _ = sec.remove_attribute("data-nb-prose-cell");
    txt_q(&sec, ".nb-cell-title", &cell.title);
    attr_q(&sec, ".nb-md-preview", "data-nb-md-preview", &cell.id);
    hid_q(&sec, ".nb-md-preview", cell.kind.is_code() || cell.editing);
    let ta_id = sel3("nb-ta-", &cell.id, "");
    attr_q(&sec, "label", "for", &ta_id);
    txt_q(&sec, "label", &cell.title);
    if let Some(ta) = qs(&sec, "textarea") {
        set_attr(&ta, "id", &ta_id);
        set_attr(&ta, "data-nb-cell-src", &cell.id);
        set_val(&ta, &cell.source);
    }
    hid_q(
        &sec,
        ".nb-md-editor-wrap",
        !cell.kind.is_code() && !cell.editing,
    );
    Some(sec)
}

fn canvas_coords(canvas: &HtmlCanvasElement, e: &PointerEvent, w: f64, h: f64) -> (f64, f64) {
    let rect = canvas.get_bounding_client_rect();
    let x = ((f64::from(e.client_x()) - rect.left()) / rect.width().max(1.0)) * w;
    let y = ((f64::from(e.client_y()) - rect.top()) / rect.height().max(1.0)) * h;
    (gg_core::clamp_f64(x, 0.0, w), gg_core::clamp_f64(y, 0.0, h))
}

/// Mount all `canvas[data-notebook-preset]` elements on the page.
pub fn mount_all(git_sha: &'static str) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let Some(doc) = window.document() else {
        return;
    };
    let Ok(nodes) = doc.query_selector_all("canvas[data-notebook-preset]") else {
        return;
    };
    for i in 0..nodes.length() {
        if let Some(canvas) = nodes
            .item(i)
            .and_then(|n| n.dyn_into::<HtmlCanvasElement>().ok())
        {
            mount_one(&window, &doc, canvas, git_sha);
        }
    }
}

fn hydrate_prose_and_hash(window: &Window, scope: &Element, ctrl: &mut NotebookController) {
    for cell in &mut ctrl.cells {
        if !cell.kind.is_code() {
            if let Some(ta) = cell_sec(scope, &cell.id).and_then(|s| qs(&s, "textarea")) {
                cell.source = get_val(&ta);
            }
        }
    }
    if let Ok(hash) = window.location().hash() {
        if hash.starts_with("#nb=") {
            let _ = ctrl.decode_and_apply_hash(&hash);
        }
    }
}

fn mount_one(window: &Window, doc: &Document, canvas: HtmlCanvasElement, git_sha: &str) {
    let Some(id) = canvas
        .get_attribute("data-notebook-preset")
        .and_then(|s| NotebookId::from_attr(&s))
    else {
        return;
    };
    let scope = canvas
        .closest("[data-notebook-stage]")
        .ok()
        .flatten()
        .unwrap_or_else(|| canvas.clone().into());
    let dataset_sha = canvas
        .get_attribute("data-dataset-sha256")
        .unwrap_or_else(|| "locked".into());
    let wasm_sha = canvas
        .get_attribute("data-nb-wasm-sha256")
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").into());
    let (css_w, css_h) = layout_for_width(canvas.get_bounding_client_rect().width());
    let mut ctrl = NotebookController::new(id, css_w, css_h, dataset_sha, wasm_sha, git_sha.into());
    hydrate_prose_and_hash(window, &scope, &mut ctrl);

    let state = Rc::new(RefCell::new(MountedNotebook {
        window: window.clone(),
        doc: doc.clone(),
        scope: scope.clone(),
        canvas: canvas.clone(),
        ctrl,
        dragging: false,
        drag_start: (0.0, 0.0),
        last_pt: (0.0, 0.0),
        spec_err: false,
    }));

    state.borrow_mut().render_and_sync();
    set_attr(&scope, "data-stage-mounted", "1");
    wire_events(&scope, &canvas, &state);
}

fn handle_dblclick(m: &mut MountedNotebook, t: &Element) {
    let Some(cid) = t
        .closest("[data-nb-md-preview]")
        .ok()
        .flatten()
        .and_then(|p| p.get_attribute("data-nb-md-preview"))
    else {
        return;
    };
    if let Some(idx) = m.ctrl.focus_by_id(&cid) {
        m.ctrl.cells[idx].editing = true;
        m.render_and_sync();
    }
}

fn wire_events(scope: &Element, canvas: &HtmlCanvasElement, state: &Rc<RefCell<MountedNotebook>>) {
    let s = Rc::clone(state);
    let ev = Closure::<dyn FnMut(Event)>::new(move |e: Event| {
        let Some(t) = e.target().and_then(|x| x.dyn_into::<Element>().ok()) else {
            return;
        };
        // Focus moved by a key handler fires `change` re-entrantly; `input` already applied it.
        let Ok(mut m) = s.try_borrow_mut() else {
            return;
        };
        match e.type_().as_str() {
            "click" => handle_click(&mut m, &t),
            "dblclick" => handle_dblclick(&mut m, &t),
            _ => handle_input(&mut m, &t),
        }
    });
    for kind in ["click", "input", "change", "dblclick"] {
        let _ = scope.add_event_listener_with_callback(kind, ev.as_ref().unchecked_ref());
    }
    ev.forget();

    let s = Rc::clone(state);
    let kd = Closure::<dyn FnMut(KeyboardEvent)>::new(move |e: KeyboardEvent| {
        handle_keydown(&mut s.borrow_mut(), &e);
    });
    let _ = scope.add_event_listener_with_callback("keydown", kd.as_ref().unchecked_ref());
    kd.forget();

    wire_pointer_and_wheel(canvas, state);
    wire_resize(state);
}

/// Lay the plot out again for the canvas's new width whenever the window changes size.
fn wire_resize(state: &Rc<RefCell<MountedNotebook>>) {
    let window = state.borrow().window.clone();
    let s = Rc::clone(state);
    let rs = Closure::<dyn FnMut(Event)>::new(move |_| {
        if let Ok(mut m) = s.try_borrow_mut() {
            m.fit_plot();
        }
    });
    let _ = window.add_event_listener_with_callback("resize", rs.as_ref().unchecked_ref());
    rs.forget();
}

fn handle_view_or_tab_click(m: &mut MountedNotebook, btn: &Element) {
    if let Some(view) = btn.get_attribute("data-nb-param-view") {
        m.ctrl.param_view = match view.as_str() {
            "form" => ParamViewMode::Form,
            "code" => ParamViewMode::Code,
            _ => ParamViewMode::Both,
        };
        m.sync_params();
    } else if let Some(tab) = btn.get_attribute("data-nb-tab") {
        m.ctrl.sidebar_tab = if tab == "vars" {
            SidebarTab::Variables
        } else {
            SidebarTab::Outline
        };
        m.sync_sidebar();
    }
}

fn handle_btn_click(m: &mut MountedNotebook, btn: &Element, cell_id: Option<&str>, t0: f64) {
    if let Some(act) = btn.get_attribute("data-nb-act") {
        dispatch_act(m, &act, cell_id, t0);
    } else if let Some(col_s) = btn.get_attribute("data-nb-sort-col") {
        if let Some(col) = crate::fmt::parse_i32_decimal(&col_s).filter(|&c| c >= 0) {
            m.ctrl.toggle_df_sort(col as usize);
            m.sync_table();
        }
    } else {
        handle_view_or_tab_click(m, btn);
    }
}

#[inline(never)]
fn handle_click(m: &mut MountedNotebook, target: &Element) {
    let t0 = js_sys::Date::now();
    let cell_id = target
        .closest("section.nb-cell[data-cell-id]")
        .ok()
        .flatten()
        .and_then(|c| c.get_attribute("data-cell-id"));
    if let Some(cid) = &cell_id {
        let _ = m.ctrl.focus_by_id(cid);
    }
    match target.closest("button").ok().flatten() {
        Some(btn) => handle_btn_click(m, &btn, cell_id.as_deref(), t0),
        None => m.sync_cells(),
    }
}

fn dispatch_media_export(m: &MountedNotebook, act: &str) -> bool {
    match act {
        "exp-png" => m.trigger_png_download(),
        "copy-share" => focus_el(qs(&m.scope, "[data-nb-share]")),
        _ => return false,
    }
    true
}

fn dispatch_export_act(m: &mut MountedNotebook, act: &str) -> bool {
    match act {
        "exp-json" => m.trigger_text_download(
            &sel3(m.ctrl.id.slug(), ".apr-nb.json", ""),
            "application/json",
            &m.ctrl.export_apr_nb_json(),
        ),
        "exp-ipynb" => m.trigger_text_download(
            &sel3(m.ctrl.id.slug(), ".ipynb", ""),
            "application/x-ipynb+json",
            &m.ctrl.export_ipynb(),
        ),
        "exp-svg" => m.trigger_text_download(
            &sel3(m.ctrl.id.slug(), ".svg", ""),
            "image/svg+xml",
            &m.ctrl.export_svg(),
        ),
        _ => return dispatch_media_export(m, act),
    }
    true
}

fn apply_spec_from_dom(m: &mut MountedNotebook) -> bool {
    let ok =
        qs(&m.scope, "[data-nb-spec]").is_none_or(|ta| m.ctrl.apply_spec(&get_val(&ta)).is_ok());
    m.spec_err = !ok;
    ok
}

fn run_all_from_dom(m: &mut MountedNotebook, dt: f64) {
    if apply_spec_from_dom(m) {
        let _ = m.ctrl.run_all(dt);
    }
}

fn dispatch_run_act(m: &mut MountedNotebook, act: &str, dt: f64) -> Option<bool> {
    match act {
        "run-all" => run_all_from_dom(m, dt),
        "restart" => {
            m.spec_err = false;
            let _ = m.ctrl.restart_and_run_all(dt);
        }
        "reset-p" => {
            m.spec_err = false;
            m.ctrl.reset_params(dt);
        }
        "clear" => m.ctrl.clear_outputs(),
        _ => return dispatch_mode_act(m, act),
    }
    Some(true)
}

fn dispatch_toolbar_act(m: &mut MountedNotebook, act: &str, dt: f64) -> Option<bool> {
    match act {
        "sidebar" => {
            m.ctrl.sidebar_open = !m.ctrl.sidebar_open;
            m.sync_sidebar();
            Some(false)
        }
        "add-code" | "add-text" => {
            m.ctrl
                .insert_scratch_cell(m.ctrl.focused_idx + 1, act == "add-code");
            m.rebuild_dom_order();
            Some(true)
        }
        _ => dispatch_run_act(m, act, dt),
    }
}

fn dispatch_mode_act(m: &mut MountedNotebook, act: &str) -> Option<bool> {
    match act {
        "mode" => m.ctrl.toggle_mode(),
        "scenario" => {
            m.spec_err = false;
            m.ctrl.cycle_scenario();
        }
        "falsify" => {
            m.spec_err = false;
            m.ctrl.falsify();
        }
        "repair" => {
            m.spec_err = false;
            m.ctrl.repair();
        }
        _ => return None,
    }
    Some(true)
}

fn dispatch_cell_edit(m: &mut MountedNotebook, idx: usize, cid: &str) {
    if m.ctrl.cells[idx].kind.is_code() {
        focus_el(cell_sec(&m.scope, cid).and_then(|s| qs(&s, "textarea")));
    } else {
        m.ctrl.toggle_edit(idx);
        if !m.ctrl.cells[idx].editing {
            let src = m.ctrl.cells[idx].source.clone();
            m.render_md(cid, &src);
        }
        m.sync_cells();
    }
}

fn dispatch_cell_link(m: &MountedNotebook, cid: &str) {
    if let Ok(hist) = m.window.history() {
        let _ = hist.replace_state_with_url(&JsValue::NULL, "", Some(&sel3("#cell-", cid, "")));
    }
    if let (Some(inp), Ok(href)) = (qs(&m.scope, "[data-nb-share]"), m.window.location().href()) {
        set_val(&inp, &href);
    }
}

fn dispatch_cell_order(m: &mut MountedNotebook, act: &str, idx: usize) -> Option<bool> {
    let changed = match act {
        "cell-up" => m.ctrl.move_cell_up(idx),
        "cell-down" => m.ctrl.move_cell_down(idx),
        "cell-dup" => m.ctrl.duplicate_cell(idx).is_some(),
        "cell-del" => m.ctrl.delete_cell(idx),
        _ => return None,
    };
    if changed {
        m.rebuild_dom_order();
    }
    Some(true)
}

fn dispatch_cell_run(m: &mut MountedNotebook, idx: usize, cid: &str, dt: f64) -> bool {
    if cid != "params" || apply_spec_from_dom(m) {
        let _ = m.ctrl.run_cell(idx, dt);
    }
    true
}

fn dispatch_cell_meta(m: &mut MountedNotebook, act: &str, idx: usize, cid: &str) {
    match act {
        "cell-fold" => {
            m.ctrl.toggle_collapse(idx);
            m.sync_cells();
        }
        "cell-edit" => dispatch_cell_edit(m, idx, cid),
        "cell-link" => dispatch_cell_link(m, cid),
        _ => {}
    }
}

fn dispatch_cell_act(m: &mut MountedNotebook, act: &str, cid: &str, dt: f64) -> bool {
    let Some(idx) = m.ctrl.focus_by_id(cid) else {
        return false;
    };
    if let Some(render) = dispatch_cell_order(m, act, idx) {
        return render;
    }
    if act == "cell-run" {
        return dispatch_cell_run(m, idx, cid, dt);
    }
    dispatch_cell_meta(m, act, idx, cid);
    false
}

#[inline(never)]
fn dispatch_act(m: &mut MountedNotebook, act: &str, cell_id: Option<&str>, t0: f64) {
    if dispatch_export_act(m, act) {
        return;
    }
    let dt = (js_sys::Date::now() - t0).max(0.1);
    let render = match dispatch_toolbar_act(m, act, dt) {
        Some(r) => r,
        None => cell_id.is_some_and(|cid| dispatch_cell_act(m, act, cid, dt)),
    };
    if render {
        m.render_and_sync();
    }
}

#[inline(never)]
fn handle_input(m: &mut MountedNotebook, target: &Element) {
    let t0 = js_sys::Date::now();
    if let Some(key) = target.get_attribute("data-nb-param") {
        m.spec_err = false;
        let _ = m
            .ctrl
            .set_param_value(&key, &get_val(target), (js_sys::Date::now() - t0).max(0.1));
        m.render_and_sync();
    } else if has_attr(target, "data-nb-spec") {
        m.ctrl.mark_downstream_stale();
        m.sync_cells();
    } else if has_attr(target, "data-nb-df-search") {
        m.ctrl.df_filter = get_val(target);
        m.sync_tbody();
    } else if let Some(cid) = target.get_attribute("data-nb-cell-src") {
        let src = get_val(target);
        if let Some(idx) = m.ctrl.focus_by_id(&cid) {
            m.ctrl.update_cell_source(idx, src.clone());
            if !m.ctrl.cells[idx].kind.is_code() {
                m.render_md(&cid, &src);
            }
        }
    }
}

fn handle_run_shortcut(m: &mut MountedNotebook, action: Shortcut) {
    let t0 = js_sys::Date::now();
    let idx = m.ctrl.focused_idx;
    let is_params = m.ctrl.cells.get(idx).is_some_and(|c| c.id == "params");
    if !is_params || apply_spec_from_dom(m) {
        let _ = m.ctrl.run_cell(idx, (js_sys::Date::now() - t0).max(0.1));
    }
    if action == Shortcut::RunAndAdvance {
        m.ctrl.focus_next();
    } else if action == Shortcut::RunAndInsert {
        m.ctrl.insert_scratch_cell(idx + 1, true);
        m.rebuild_dom_order();
    }
    m.render_and_sync();
    if action != Shortcut::Run {
        focus_current_cell(m);
    }
}

/// Keep DOM focus on the active cell so the next shortcut still lands inside the stage.
fn focus_current_cell(m: &MountedNotebook) {
    let cell = m.ctrl.cells.get(m.ctrl.focused_idx);
    focus_el(cell.and_then(|c| cell_sec(&m.scope, &c.id)));
}

/// Leave a control for its cell (command mode); a second `Escape` leaves the cell.
fn handle_escape_shortcut(m: &MountedNotebook, target: &Element) {
    let overlay = qs(&m.scope, "details[open], dialog[open]").is_some()
        || m.doc.fullscreen_element().is_some();
    if overlay {
        return;
    }
    let cell = target.closest("section.nb-cell").ok().flatten();
    if cell.is_some() && !has_attr(target, "data-cell-id") {
        focus_el(cell);
    } else if let Some(he) = target.dyn_ref::<HtmlElement>() {
        let _ = he.blur();
    }
}

fn handle_enter_edit_shortcut(m: &mut MountedNotebook) {
    let idx = m.ctrl.focused_idx;
    let Some(cell) = m.ctrl.cells.get(idx) else {
        return;
    };
    let cid = cell.id.clone();
    if !cell.kind.is_code() {
        m.ctrl.cells[idx].editing = true;
        m.sync_cells();
    }
    focus_el(cell_sec(&m.scope, &cid).and_then(|s| qs(&s, "textarea")));
}

fn handle_nav_key(m: &mut MountedNotebook, action: Shortcut) {
    match action {
        Shortcut::FocusNext => m.ctrl.focus_next(),
        Shortcut::FocusPrev => m.ctrl.focus_prev(),
        _ => {
            let p = m.ctrl.focused_idx + usize::from(action == Shortcut::InsertBelow);
            m.ctrl.insert_scratch_cell(p, true);
            m.rebuild_dom_order();
            m.render_and_sync();
        }
    }
    // A no-op repaint after an insert; moves the highlight after `j`/`k`.
    m.sync_cells();
    focus_current_cell(m);
}

fn event_shortcut(e: &KeyboardEvent, el: &Element) -> Option<Shortcut> {
    let within = |sel: &str| el.closest(sel).ok().flatten().is_some();
    let target = KeyTarget {
        tag: &el.tag_name(),
        in_stage: within("[data-notebook-stage]"),
        in_link: within("a"),
    };
    let mods = Modifiers {
        shift: e.shift_key(),
        ctrl_meta: e.ctrl_key() || e.meta_key(),
        alt: e.alt_key(),
    };
    shortcut_for(&e.key(), mods, target)
}

#[inline(never)]
fn handle_keydown(m: &mut MountedNotebook, e: &KeyboardEvent) {
    let Some(el) = e.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
        return;
    };
    let Some(action) = event_shortcut(e, &el) else {
        return;
    };
    // Without this, `Enter` on a cell would also type a newline into the textarea it focuses.
    if action != Shortcut::Escape {
        e.prevent_default();
    }
    match action {
        Shortcut::Escape => handle_escape_shortcut(m, &el),
        Shortcut::EditCell => handle_enter_edit_shortcut(m),
        Shortcut::Run | Shortcut::RunAndAdvance | Shortcut::RunAndInsert => {
            handle_run_shortcut(m, action);
        }
        _ => handle_nav_key(m, action),
    }
}

fn on_pointer_move(m: &mut MountedNotebook, pt: (f64, f64)) {
    let readout = m.ctrl.set_hover(pt.0, pt.1);
    txt_q(&m.scope, "[data-nb-live]", &readout);
    if m.dragging {
        let (dx, dy) = (pt.0 - m.last_pt.0, pt.1 - m.last_pt.1);
        let drag_start = m.drag_start;
        match m.ctrl.mode {
            InteractionMode::Pan => m.ctrl.apply_pan(dx, dy),
            InteractionMode::Brush => {
                m.ctrl.brush_rect = Some((drag_start.0, drag_start.1, pt.0, pt.1));
            }
        }
        m.last_pt = pt;
    }
    let dpr = m.window.device_pixel_ratio();
    paint_canvas(&m.canvas, dpr, &m.ctrl);
}

fn on_pointer_up(m: &mut MountedNotebook, pt: (f64, f64)) {
    if !m.dragging {
        return;
    }
    m.dragging = false;
    if m.ctrl.mode == InteractionMode::Brush {
        let (x0, y0) = m.drag_start;
        m.ctrl.commit_brush(x0, y0, pt.0, pt.1);
    }
    m.render_and_sync();
}

fn on_pointer_event(m: &mut MountedNotebook, e: &PointerEvent) {
    let pt = canvas_coords(&m.canvas, e, m.ctrl.width, m.ctrl.height);
    match e.type_().as_str() {
        "pointerdown" => {
            m.dragging = true;
            m.drag_start = pt;
            m.last_pt = pt;
            let _ = m.canvas.set_pointer_capture(e.pointer_id());
        }
        "pointermove" => on_pointer_move(m, pt),
        _ => on_pointer_up(m, pt),
    }
}

fn wire_pointer_and_wheel(canvas: &HtmlCanvasElement, state: &Rc<RefCell<MountedNotebook>>) {
    let s = Rc::clone(state);
    let ptr = Closure::<dyn FnMut(PointerEvent)>::new(move |e: PointerEvent| {
        on_pointer_event(&mut s.borrow_mut(), &e);
    });
    for kind in ["pointerdown", "pointermove", "pointerup"] {
        let _ = canvas.add_event_listener_with_callback(kind, ptr.as_ref().unchecked_ref());
    }
    ptr.forget();

    let s = Rc::clone(state);
    let wheel = Closure::<dyn FnMut(WheelEvent)>::new(move |e: WheelEvent| {
        e.prevent_default();
        let mut m = s.borrow_mut();
        m.ctrl.apply_wheel(e.delta_y());
        m.render_and_sync();
    });
    let opts = AddEventListenerOptions::new();
    opts.set_passive(false);
    let _ = canvas.add_event_listener_with_callback_and_add_event_listener_options(
        "wheel",
        wheel.as_ref().unchecked_ref(),
        &opts,
    );
    wheel.forget();
}
