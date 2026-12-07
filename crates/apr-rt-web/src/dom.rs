//! Browser DOM mounting, `fetch()` loading, SHA-256 verification, Live Artifact Inspector,
//! real microbenchmarking, HiDPI 2-panel Canvas2D, and full studio interactivity.

use std::cell::RefCell;
use std::rc::Rc;

use js_sys::Uint8Array;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{
    CanvasRenderingContext2d, Document, Element, HtmlCanvasElement, HtmlInputElement,
    HtmlSelectElement, HtmlTextAreaElement, KeyboardEvent, PointerEvent, Response, Window,
};

use crate::format::{is_valid_sha256_hex, ModelKind, ModelSpec};
use crate::inspect::{parse_f32, parse_usize};
use crate::models::{push_fp, push_u64, AprModel};
use crate::render::{left_panel_width, render_histogram, render_model, PlotBounds, RenderParams};

struct MountTargets {
    window: Window,
    doc: Document,
    canvas: HtmlCanvasElement,
    status: Option<Element>,
    metric: Option<Element>,
    reset: Option<Element>,
    poster: Option<Element>,
    latency: Option<Element>,
    header: Option<Element>,
    tensors: Option<Element>,
    graph: Option<Element>,
    hist_canvas: Option<HtmlCanvasElement>,
    tensor_select: Option<HtmlSelectElement>,
    bars: Option<Element>,
    spec_area: Option<HtmlTextAreaElement>,
    invariant: Option<Element>,
    fix_btn: Option<Element>,
    share_url: Option<HtmlInputElement>,
    query_btn: Option<Element>,
}

struct LiveState {
    window: Window,
    doc: Document,
    model: AprModel,
    params: RenderParams,
    pending_hover: Option<[f32; 2]>,
    raf_pending: bool,
    canvas: HtmlCanvasElement,
    ctx: CanvasRenderingContext2d,
    metric: Option<Element>,
    poster: Option<Element>,
    bars: Option<Element>,
    hist_canvas: Option<HtmlCanvasElement>,
    tensor_select: Option<HtmlSelectElement>,
    spec_area: Option<HtmlTextAreaElement>,
    invariant: Option<Element>,
    share_url: Option<HtmlInputElement>,
}

fn clamped_dpr(window: &Window) -> f64 {
    let raw = window.device_pixel_ratio();
    if raw.is_finite() && raw > 0.0 {
        raw.clamp(1.0, 2.0)
    } else {
        1.0
    }
}

fn css_dimensions(canvas: &HtmlCanvasElement) -> (f64, f64) {
    let rect = canvas.get_bounding_client_rect();
    let w = if rect.width().is_finite() && rect.width() >= 1.0 {
        rect.width()
    } else {
        f64::from(canvas.width()).max(1.0)
    };
    let h = if rect.height().is_finite() && rect.height() >= 1.0 {
        rect.height()
    } else {
        f64::from(canvas.height()).max(1.0)
    };
    (w, h)
}

fn fmt_f(v: f32, dp: u8) -> String {
    let mut s = String::new();
    push_fp(&mut s, v, dp);
    s
}

fn fmt_u(v: usize) -> String {
    let mut s = String::new();
    push_u64(&mut s, v as u64);
    s
}

fn set_text(el: &Option<Element>, text: &str) {
    if let Some(node) = el {
        node.set_text_content(Some(text));
    }
}

impl LiveState {
    fn default_query(&self) -> [f32; 2] {
        let b = PlotBounds::for_model(&self.model);
        [0.5 * (b.x_min + b.x_max), 0.5 * (b.y_min + b.y_max)]
    }

    fn redraw(&self) {
        if !self.canvas.is_connected() {
            return;
        }
        let dpr = clamped_dpr(&self.window);
        let (css_w, css_h) = css_dimensions(&self.canvas);
        let bw = (css_w * dpr).round().max(1.0) as u32;
        let bh = (css_h * dpr).round().max(1.0) as u32;
        if self.canvas.width() != bw {
            self.canvas.set_width(bw);
        }
        if self.canvas.height() != bh {
            self.canvas.set_height(bh);
        }
        let _ = self.ctx.set_transform(dpr, 0.0, 0.0, dpr, 0.0, 0.0);
        render_model(
            &self.ctx,
            css_w as f32,
            css_h as f32,
            &self.model,
            self.params,
        );
        if let Some(poster) = &self.poster {
            let _ = poster.set_attribute("hidden", "");
            let _ = poster.set_attribute("style", "display:none");
        }
        if let Some(el) = &self.metric {
            el.set_text_content(Some(
                &self
                    .model
                    .format_metric_with_param(self.params.query, self.params.param),
            ));
        }
        self.render_bars();
    }

    fn clear_falsified(&self) {
        if let Some(el) = &self.invariant {
            if el
                .text_content()
                .is_some_and(|t| t.starts_with("FALSIFIED"))
            {
                el.set_text_content(Some("OK: contract bounds satisfied"));
            }
        }
    }

    fn render_bars(&self) {
        let Some(host) = &self.bars else {
            return;
        };
        host.set_text_content(Some(""));
        for (lbl, frac) in
            self.model
                .gauge_bars(self.params.query, self.params.threshold, self.params.param)
        {
            let Ok(row) = self.doc.create_element("div") else {
                continue;
            };
            let _ = row.set_attribute("class", "apr-bar-row");
            if let Ok(name) = self.doc.create_element("span") {
                name.set_text_content(Some(&lbl));
                let _ = row.append_child(&name);
            }
            if let Ok(track) = self.doc.create_element("span") {
                let _ = track.set_attribute("class", "apr-bar-track");
                if let Ok(fill) = self.doc.create_element("span") {
                    let _ = fill.set_attribute("class", "apr-bar-fill");
                    let mut st = String::from("width:");
                    push_fp(&mut st, (frac * 100.0).clamp(0.0, 100.0), 1);
                    st.push('%');
                    let _ = fill.set_attribute("style", &st);
                    let _ = track.append_child(&fill);
                }
                let _ = row.append_child(&track);
            }
            if let Ok(val) = self.doc.create_element("span") {
                val.set_text_content(Some(&fmt_f(frac, 3)));
                let _ = row.append_child(&val);
            }
            let _ = host.append_child(&row);
        }
    }

    fn redraw_histogram(&self) {
        let Some(hc) = &self.hist_canvas else {
            return;
        };
        let Ok(Some(obj)) = hc.get_context("2d") else {
            return;
        };
        let Ok(ctx) = obj.dyn_into::<CanvasRenderingContext2d>() else {
            return;
        };
        let idx = self
            .tensor_select
            .as_ref()
            .and_then(|s| parse_usize(&s.value()))
            .unwrap_or(0);
        let inv = self.model.tensor_inventory();
        let title = inv.get(idx).map_or("weights", |t| t.name);
        let vals = self.model.tensor_values(idx);

        let dpr = clamped_dpr(&self.window);
        let (css_w, css_h) = css_dimensions(hc);
        let bw = (css_w * dpr).round().max(1.0) as u32;
        let bh = (css_h * dpr).round().max(1.0) as u32;
        if hc.width() != bw {
            hc.set_width(bw);
        }
        if hc.height() != bh {
            hc.set_height(bh);
        }
        let _ = ctx.set_transform(dpr, 0.0, 0.0, dpr, 0.0, 0.0);
        render_histogram(&ctx, css_w as f32, css_h as f32, &vals, title);
    }

    fn sync_sliders_and_url(&self) {
        let q = self.params.query.unwrap_or_else(|| self.default_query());
        for (name, val) in [
            ("x1", q[0]),
            ("x2", q[1]),
            ("threshold", self.params.threshold),
            ("param", self.params.param),
        ] {
            let mut sel = String::from("input[data-apr-slider='");
            sel.push_str(name);
            sel.push_str("']");
            if let Ok(Some(el)) = self.doc.query_selector(&sel) {
                if let Ok(inp) = el.dyn_into::<HtmlInputElement>() {
                    inp.set_value(&fmt_f(val, 2));
                }
            }
            let mut vsel = String::from("[data-apr-slider-val='");
            vsel.push_str(name);
            vsel.push_str("']");
            if let Ok(Some(vel)) = self.doc.query_selector(&vsel) {
                vel.set_text_content(Some(&fmt_f(val, 2)));
            }
        }
        if let Some(ta) = &self.spec_area {
            ta.set_value(&AprModel::default_spec(
                q,
                self.params.threshold,
                self.params.param,
            ));
        }
        self.update_share_hash(q);
    }

    fn update_share_hash(&self, q: [f32; 2]) {
        let mut hash = String::from("#p=");
        push_fp(&mut hash, q[0], 2);
        hash.push(',');
        push_fp(&mut hash, q[1], 2);
        hash.push(',');
        push_fp(&mut hash, self.params.threshold, 2);
        hash.push(',');
        push_fp(&mut hash, self.params.param, 2);

        if let Ok(hist) = self.window.history() {
            let _ = hist.replace_state_with_url(&JsValue::NULL, "", Some(&hash));
        }
        if let Some(inp) = &self.share_url {
            let href = self
                .window
                .location()
                .href()
                .unwrap_or_else(|_| hash.clone());
            inp.set_value(&href);
        }
    }
}

/// Mount all `<canvas data-apr-model="...">` elements in the document.
pub fn mount_all() {
    let Some(window) = web_sys::window() else {
        return;
    };
    let Some(doc) = window.document() else {
        return;
    };
    let Ok(list) = doc.query_selector_all("canvas[data-apr-model]") else {
        return;
    };

    for i in 0..list.length() {
        let Some(node) = list.item(i) else {
            continue;
        };
        let Ok(canvas) = node.dyn_into::<HtmlCanvasElement>() else {
            continue;
        };
        mount_one(window.clone(), doc.clone(), canvas);
    }
}

fn find_scoped(doc: &Document, canvas: &Element, selector: &str) -> Option<Element> {
    let mut cur = canvas.parent_element();
    for _ in 0..5 {
        let Some(parent) = cur else {
            break;
        };
        if let Ok(Some(found)) = parent.query_selector(selector) {
            return Some(found);
        }
        cur = parent.parent_element();
    }
    doc.query_selector(selector).ok().flatten()
}

fn find_parent_poster(canvas: &Element) -> Option<Element> {
    let parent = canvas.parent_element()?;
    parent
        .query_selector("[data-apr-poster], [data-sim-poster]")
        .ok()
        .flatten()
}

fn mount_one(window: Window, doc: Document, canvas: HtmlCanvasElement) {
    let el: &Element = canvas.as_ref();
    if el.get_attribute("data-apr-mounted").as_deref() == Some("1") {
        return;
    }

    let slug = el.get_attribute("data-apr-model").unwrap_or_default();
    let url = el.get_attribute("data-apr-url").unwrap_or_default();
    let expected_sha = el
        .get_attribute("data-apr-sha256")
        .map(|s| s.trim().to_string())
        .unwrap_or_default();

    let targets = MountTargets {
        window: window.clone(),
        doc: doc.clone(),
        status: find_scoped(&doc, el, "[data-apr-status]"),
        metric: find_scoped(&doc, el, "[data-apr-metric]"),
        reset: find_scoped(&doc, el, "[data-apr-reset]"),
        poster: find_parent_poster(el),
        latency: find_scoped(&doc, el, "[data-apr-latency]"),
        header: find_scoped(&doc, el, "[data-apr-header]"),
        tensors: find_scoped(&doc, el, "[data-apr-tensors]"),
        graph: find_scoped(&doc, el, "[data-apr-graph]"),
        hist_canvas: find_scoped(&doc, el, "[data-apr-hist-canvas]")
            .and_then(|e| e.dyn_into::<HtmlCanvasElement>().ok()),
        tensor_select: doc
            .get_element_by_id("apr-tensor-select")
            .and_then(|e| e.dyn_into::<HtmlSelectElement>().ok()),
        bars: find_scoped(&doc, el, "[data-apr-bars]"),
        spec_area: find_scoped(&doc, el, "textarea[data-apr-spec]")
            .and_then(|e| e.dyn_into::<HtmlTextAreaElement>().ok()),
        invariant: find_scoped(&doc, el, "[data-sim-invariant]"),
        fix_btn: find_scoped(&doc, el, "[data-apr-fix]"),
        share_url: find_scoped(&doc, el, "input[data-apr-share-url]")
            .and_then(|e| e.dyn_into::<HtmlInputElement>().ok()),
        query_btn: find_scoped(&doc, el, "[data-apr-query]"),
        canvas,
    };

    if url.is_empty() {
        set_text(&targets.status, "APR1 error: missing data-apr-url");
        return;
    }
    if !is_valid_sha256_hex(&expected_sha) {
        set_text(
            &targets.status,
            "APR1 error: missing or invalid data-apr-sha256",
        );
        return;
    }
    let expected_spec = match ModelKind::spec_from_slug(&slug) {
        Ok(k) => k,
        Err(e) => {
            set_text(&targets.status, e.as_str());
            return;
        }
    };

    let _ = targets.canvas.set_attribute("data-apr-mounted", "1");
    set_text(&targets.status, "Loading APR1...");
    fetch_and_mount(window, url, targets, expected_sha, expected_spec);
}

fn fetch_and_mount(
    window: Window,
    url: String,
    targets: MountTargets,
    expected_sha: String,
    expected_spec: ModelSpec,
) {
    let targets = Rc::new(RefCell::new(Some(targets)));
    let targets_ok = Rc::clone(&targets);
    let targets_err = Rc::clone(&targets);

    let on_err = Closure::once(move |_: JsValue| {
        if let Some(t) = targets_err.borrow_mut().take() {
            set_text(&t.status, "APR1 fetch failed");
        }
    });

    let on_buf = Closure::once(move |buf: JsValue| {
        if let Some(t) = targets_ok.borrow_mut().take() {
            let bytes = Uint8Array::new(&buf).to_vec();
            finish_mount(t, &bytes, &expected_sha, expected_spec);
        }
    });

    let targets_resp = Rc::clone(&targets);
    let on_resp = Closure::once(move |val: JsValue| {
        let Ok(resp) = val.dyn_into::<Response>() else {
            if let Some(t) = targets_resp.borrow_mut().take() {
                set_text(&t.status, "APR1 invalid response");
            }
            return;
        };
        if !resp.ok() {
            if let Some(t) = targets_resp.borrow_mut().take() {
                set_text(&t.status, "APR1 HTTP error");
            }
            return;
        }
        let Ok(buf_promise) = resp.array_buffer() else {
            if let Some(t) = targets_resp.borrow_mut().take() {
                set_text(&t.status, "APR1 array_buffer failed");
            }
            return;
        };
        let _ = buf_promise.then2(&on_buf, &on_err);
        on_buf.forget();
        on_err.forget();
    });

    let on_fetch_err = Closure::once(move |_: JsValue| {
        if let Some(t) = targets.borrow_mut().take() {
            set_text(&t.status, "APR1 fetch failed");
        }
    });

    let _ = window.fetch_with_str(&url).then2(&on_resp, &on_fetch_err);
    on_resp.forget();
    on_fetch_err.forget();
}

fn measure_latency(window: &Window, model: &AprModel) -> String {
    let Some(perf) = window.performance() else {
        return String::from("p50 -- us | p95 -- us");
    };
    let mut samples = [0.0f64; 32];
    let q = Some([1.5, 2.5]);
    for slot in &mut samples {
        let t0 = perf.now();
        for _ in 0..8 {
            let _ = model.format_metric(q);
        }
        let t1 = perf.now();
        *slot = ((t1 - t0).max(0.0) * 1000.0) / 8.0;
    }
    for i in 1..samples.len() {
        let key = samples[i];
        let mut j = i;
        while j > 0 && samples[j - 1] > key {
            samples[j] = samples[j - 1];
            j -= 1;
        }
        samples[j] = key;
    }
    let p50 = samples[16] as f32;
    let p95 = samples[30] as f32;
    let mut s = String::from("p50 ");
    push_fp(&mut s, p50, 1);
    s.push_str(" us | p95 ");
    push_fp(&mut s, p95, 1);
    s.push_str(" us");
    s
}

fn populate_tensor_table(doc: &Document, tbody: &Element, inv: &[crate::models::TensorMeta]) {
    tbody.set_text_content(Some(""));
    for t in inv {
        let Ok(tr) = doc.create_element("tr") else {
            continue;
        };
        let cells = [
            t.name.to_string(),
            t.shape.clone(),
            t.dtype.to_string(),
            fmt_u(t.bytes),
            fmt_f(t.min, 3),
            fmt_f(t.max, 3),
            fmt_f(t.mean, 3),
            fmt_f(t.std, 3),
            fmt_f(t.zero_pct, 1),
        ];
        for c in cells {
            if let Ok(td) = doc.create_element("td") {
                td.set_text_content(Some(&c));
                let _ = tr.append_child(&td);
            }
        }
        let _ = tbody.append_child(&tr);
    }
}

fn populate_graph_list(doc: &Document, g: &Element, model: &AprModel) {
    g.set_text_content(Some(""));
    for node in model.graph_layers() {
        let Ok(li) = doc.create_element("li") else {
            continue;
        };
        let mut s = String::from(node.name);
        s.push_str(": ");
        s.push_str(&node.input_shape);
        s.push_str(" -> ");
        s.push_str(node.op);
        s.push_str(" -> ");
        s.push_str(&node.output_shape);
        s.push_str(" (");
        push_u64(&mut s, node.params as u64);
        s.push_str(" params, ");
        push_u64(&mut s, node.macs as u64);
        s.push_str(" MACs)");
        li.set_text_content(Some(&s));
        let _ = g.append_child(&li);
    }
}

fn populate_inspector(targets: &MountTargets, model: &AprModel, byte_len: usize, sha: &str) {
    if let Some(hdr) = &targets.header {
        let mut s = String::from("APR1 v1 | ");
        push_u64(&mut s, byte_len as u64);
        s.push_str(" B | SHA-256 ");
        s.push_str(sha.get(..12).unwrap_or(sha));
        s.push_str(".. verified");
        hdr.set_text_content(Some(&s));
    }
    let inv = model.tensor_inventory();
    if let Some(tbody) = &targets.tensors {
        populate_tensor_table(&targets.doc, tbody, &inv);
    }
    if let Some(sel) = &targets.tensor_select {
        sel.set_text_content(Some(""));
        for (i, t) in inv.iter().enumerate() {
            if let Ok(opt) = targets.doc.create_element("option") {
                let _ = opt.set_attribute("value", &fmt_u(i));
                let mut txt = String::from(t.name);
                txt.push(' ');
                txt.push_str(&t.shape);
                opt.set_text_content(Some(&txt));
                let _ = sel.append_child(&opt);
            }
        }
    }
    if let Some(g) = &targets.graph {
        populate_graph_list(&targets.doc, g, model);
    }
}

fn parse_csv_f32(raw: &str, out: &mut [f32]) -> usize {
    let mut n = 0usize;
    for part in raw.split(',') {
        if n >= out.len() {
            break;
        }
        if let Some(v) = parse_f32(part) {
            out[n] = v;
            n += 1;
        }
    }
    n
}

fn parse_initial_hash(window: &Window) -> Option<RenderParams> {
    let hash = window.location().hash().ok()?;
    let raw = hash.strip_prefix("#p=")?;
    let mut parts = [0.0f32; 4];
    if parse_csv_f32(raw, &mut parts) >= 4 {
        Some(RenderParams {
            query: Some([parts[0].clamp(-20.0, 20.0), parts[1].clamp(-20.0, 20.0)]),
            hover: None,
            threshold: parts[2].clamp(0.05, 0.95),
            param: parts[3].clamp(0.05, 10.0),
        })
    } else {
        None
    }
}

fn finish_mount(targets: MountTargets, bytes: &[u8], expected_sha: &str, expected_spec: ModelSpec) {
    let model = match AprModel::from_bytes_spec(bytes, Some(expected_sha), Some(expected_spec)) {
        Ok(m) => m,
        Err(e) => {
            set_text(&targets.status, e.as_str());
            return;
        }
    };

    let Ok(Some(ctx_obj)) = targets.canvas.get_context("2d") else {
        set_text(&targets.status, "APR1 error: 2D context unavailable");
        return;
    };
    let Ok(ctx) = ctx_obj.dyn_into::<CanvasRenderingContext2d>() else {
        set_text(&targets.status, "APR1 error: 2D context cast failed");
        return;
    };

    set_text(&targets.status, "APR1 SHA-256 verified");
    set_text(&targets.latency, &measure_latency(&targets.window, &model));
    populate_inspector(&targets, &model, bytes.len(), expected_sha);

    let initial_params = parse_initial_hash(&targets.window).unwrap_or_default();
    let window_ref = targets.window.clone();
    let doc_ref = targets.doc.clone();
    let canvas_ref = targets.canvas.clone();
    let reset_ref = targets.reset.clone();
    let select_ref = targets.tensor_select.clone();
    let spec_ref = targets.spec_area.clone();
    let fix_ref = targets.fix_btn.clone();
    let query_btn_ref = targets.query_btn.clone();

    let state = Rc::new(RefCell::new(LiveState {
        window: targets.window,
        doc: targets.doc,
        model,
        params: initial_params,
        pending_hover: None,
        raf_pending: false,
        canvas: targets.canvas,
        ctx,
        metric: targets.metric,
        poster: targets.poster,
        bars: targets.bars,
        hist_canvas: targets.hist_canvas,
        tensor_select: targets.tensor_select,
        spec_area: targets.spec_area,
        invariant: targets.invariant,
        share_url: targets.share_url,
    }));

    if let Ok(st) = state.try_borrow() {
        st.redraw();
        st.redraw_histogram();
        st.sync_sliders_and_url();
    }

    attach_canvas_events(&canvas_ref, Rc::clone(&state));
    attach_resize_redraw(&window_ref, Rc::clone(&state));
    if let Some(btn) = reset_ref {
        attach_reset_click(&btn, Rc::clone(&state));
    }
    if let Some(sel) = select_ref {
        attach_tensor_select(&sel, Rc::clone(&state));
    }
    attach_sliders(&doc_ref, Rc::clone(&state));
    attach_challenges(&doc_ref, Rc::clone(&state));
    if let Some(qbtn) = query_btn_ref {
        attach_worked_query(&qbtn, Rc::clone(&state));
    }
    if let Some(ta) = spec_ref {
        attach_contract_editor(&ta, fix_ref, state);
    }
}

fn attach_pointer_down(canvas: &HtmlCanvasElement, state: Rc<RefCell<LiveState>>) {
    let canvas_down = canvas.clone();
    let on_down = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
        let rect = canvas_down.get_bounding_client_rect();
        let (css_w, css_h) = css_dimensions(&canvas_down);
        let lw = left_panel_width(css_w as f32);
        let px = (f64::from(ev.client_x()) - rect.left()) as f32;
        let py = (f64::from(ev.client_y()) - rect.top()) as f32;
        if px > lw {
            return;
        }
        if let Ok(mut st) = state.try_borrow_mut() {
            let bounds = PlotBounds::for_model(&st.model);
            st.params.query = Some(bounds.from_px(px, py, lw, css_h as f32));
            st.redraw();
            st.sync_sliders_and_url();
            st.clear_falsified();
        }
    });
    let _ =
        canvas.add_event_listener_with_callback("pointerdown", on_down.as_ref().unchecked_ref());
    on_down.forget();
}

fn schedule_hover_raf(state: &Rc<RefCell<LiveState>>, st: &mut LiveState) {
    if st.raf_pending {
        return;
    }
    st.raf_pending = true;
    let st_raf = Rc::clone(state);
    let cb = Closure::once(move || {
        if let Ok(mut inner) = st_raf.try_borrow_mut() {
            inner.raf_pending = false;
            inner.params.hover = inner.pending_hover;
            inner.redraw();
        }
    });
    let _ = st
        .window
        .request_animation_frame(cb.as_ref().unchecked_ref());
    cb.forget();
}

fn attach_pointer_move(canvas: &HtmlCanvasElement, state: Rc<RefCell<LiveState>>) {
    let canvas_move = canvas.clone();
    let on_move = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
        let rect = canvas_move.get_bounding_client_rect();
        let (css_w, css_h) = css_dimensions(&canvas_move);
        let lw = left_panel_width(css_w as f32);
        let px = (f64::from(ev.client_x()) - rect.left()) as f32;
        let py = (f64::from(ev.client_y()) - rect.top()) as f32;
        if let Ok(mut st) = state.try_borrow_mut() {
            st.pending_hover = if px <= lw {
                let bounds = PlotBounds::for_model(&st.model);
                Some(bounds.from_px(px, py, lw, css_h as f32))
            } else {
                None
            };
            schedule_hover_raf(&state, &mut st);
        }
    });
    let _ =
        canvas.add_event_listener_with_callback("pointermove", on_move.as_ref().unchecked_ref());
    on_move.forget();
}

fn attach_pointer_leave(canvas: &HtmlCanvasElement, state: Rc<RefCell<LiveState>>) {
    let on_leave = Closure::<dyn FnMut(web_sys::Event)>::new(move |_: web_sys::Event| {
        if let Ok(mut st) = state.try_borrow_mut() {
            st.pending_hover = None;
            st.params.hover = None;
            st.redraw();
        }
    });
    let _ =
        canvas.add_event_listener_with_callback("pointerleave", on_leave.as_ref().unchecked_ref());
    on_leave.forget();
}

fn attach_canvas_keys(canvas: &HtmlCanvasElement, state: Rc<RefCell<LiveState>>) {
    let on_key = Closure::<dyn FnMut(KeyboardEvent)>::new(move |ev: KeyboardEvent| {
        let key = ev.key();
        let (dx, dy) = match key.as_str() {
            "ArrowLeft" => (-0.05f32, 0.0f32),
            "ArrowRight" => (0.05, 0.0),
            "ArrowUp" => (0.0, 0.05),
            "ArrowDown" => (0.0, -0.05),
            _ => return,
        };
        ev.prevent_default();
        if let Ok(mut st) = state.try_borrow_mut() {
            let b = PlotBounds::for_model(&st.model);
            let mut q = st.params.query.unwrap_or_else(|| st.default_query());
            q[0] = (q[0] + dx * (b.x_max - b.x_min)).max(b.x_min).min(b.x_max);
            q[1] = (q[1] + dy * (b.y_max - b.y_min)).max(b.y_min).min(b.y_max);
            st.params.query = Some(q);
            st.redraw();
            st.sync_sliders_and_url();
            st.clear_falsified();
        }
    });
    let _ = canvas.add_event_listener_with_callback("keydown", on_key.as_ref().unchecked_ref());
    on_key.forget();
}

fn attach_canvas_events(canvas: &HtmlCanvasElement, state: Rc<RefCell<LiveState>>) {
    attach_pointer_down(canvas, Rc::clone(&state));
    attach_pointer_move(canvas, Rc::clone(&state));
    attach_pointer_leave(canvas, Rc::clone(&state));
    attach_canvas_keys(canvas, state);
}

fn attach_resize_redraw(window: &Window, state: Rc<RefCell<LiveState>>) {
    let cb = Closure::<dyn FnMut(web_sys::Event)>::new(move |_: web_sys::Event| {
        if let Ok(st) = state.try_borrow() {
            st.redraw();
            st.redraw_histogram();
        }
    });
    let _ = window.add_event_listener_with_callback("resize", cb.as_ref().unchecked_ref());
    cb.forget();
}

fn attach_reset_click(btn: &Element, state: Rc<RefCell<LiveState>>) {
    let cb = Closure::<dyn FnMut(web_sys::Event)>::new(move |_: web_sys::Event| {
        if let Ok(mut st) = state.try_borrow_mut() {
            st.params = RenderParams::default();
            st.redraw();
            st.sync_sliders_and_url();
            set_text(&st.invariant, "OK: defaults restored");
        }
    });
    let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
    cb.forget();
}

fn attach_tensor_select(sel: &HtmlSelectElement, state: Rc<RefCell<LiveState>>) {
    let cb = Closure::<dyn FnMut(web_sys::Event)>::new(move |_: web_sys::Event| {
        if let Ok(st) = state.try_borrow() {
            st.redraw_histogram();
        }
    });
    let _ = sel.add_event_listener_with_callback("change", cb.as_ref().unchecked_ref());
    cb.forget();
}

fn attach_sliders(doc: &Document, state: Rc<RefCell<LiveState>>) {
    let Ok(list) = doc.query_selector_all("input[data-apr-slider]") else {
        return;
    };
    for i in 0..list.length() {
        let Some(node) = list.item(i) else {
            continue;
        };
        let Ok(inp) = node.dyn_into::<HtmlInputElement>() else {
            continue;
        };
        let name = inp.get_attribute("data-apr-slider").unwrap_or_default();
        let inp_ref = inp.clone();
        let st_ref = Rc::clone(&state);
        let cb = Closure::<dyn FnMut(web_sys::Event)>::new(move |_: web_sys::Event| {
            let Some(v) = parse_f32(&inp_ref.value()) else {
                return;
            };
            if let Ok(mut st) = st_ref.try_borrow_mut() {
                let mut q = st.params.query.unwrap_or_else(|| st.default_query());
                match name.as_str() {
                    "x1" => {
                        q[0] = v;
                        st.params.query = Some(q);
                    }
                    "x2" => {
                        q[1] = v;
                        st.params.query = Some(q);
                    }
                    "threshold" => st.params.threshold = v.clamp(0.05, 0.95),
                    "param" => st.params.param = v.clamp(0.05, 10.0),
                    _ => return,
                }
                st.redraw();
                st.sync_sliders_and_url();
                st.clear_falsified();
            }
        });
        let _ = inp.add_event_listener_with_callback("input", cb.as_ref().unchecked_ref());
        cb.forget();
    }
}

fn attach_challenges(doc: &Document, state: Rc<RefCell<LiveState>>) {
    let Ok(list) = doc.query_selector_all("[data-apr-challenge]") else {
        return;
    };
    for i in 0..list.length() {
        let Some(node) = list.item(i) else {
            continue;
        };
        let Ok(btn) = node.dyn_into::<Element>() else {
            continue;
        };
        let btn_ref = btn.clone();
        let st_ref = Rc::clone(&state);
        let cb = Closure::<dyn FnMut(web_sys::Event)>::new(move |_: web_sys::Event| {
            if let Ok(mut st) = st_ref.try_borrow_mut() {
                let mut q = st.params.query.unwrap_or_else(|| st.default_query());
                if let Some(x1) = btn_ref.get_attribute("data-x1").and_then(|s| parse_f32(&s)) {
                    q[0] = x1;
                }
                if let Some(x2) = btn_ref.get_attribute("data-x2").and_then(|s| parse_f32(&s)) {
                    q[1] = x2;
                }
                if let Some(thr) = btn_ref
                    .get_attribute("data-threshold")
                    .and_then(|s| parse_f32(&s))
                {
                    st.params.threshold = thr.clamp(0.05, 0.95);
                }
                if let Some(p) = btn_ref
                    .get_attribute("data-param")
                    .and_then(|s| parse_f32(&s))
                {
                    st.params.param = p.clamp(0.05, 10.0);
                }
                st.params.query = Some(q);
                st.redraw();
                st.sync_sliders_and_url();
                st.clear_falsified();
            }
        });
        let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
        cb.forget();
    }
}

fn attach_worked_query(btn: &Element, state: Rc<RefCell<LiveState>>) {
    let btn_ref = btn.clone();
    let cb = Closure::<dyn FnMut(web_sys::Event)>::new(move |_: web_sys::Event| {
        if let Ok(mut st) = state.try_borrow_mut() {
            let mut q = st.default_query();
            if let Some(raw) = btn_ref.get_attribute("data-apr-query") {
                let mut parts = [0.0f32; 2];
                if parse_csv_f32(&raw, &mut parts) >= 2 {
                    q = parts;
                }
            }
            if let Some(x1) = btn_ref.get_attribute("data-x1").and_then(|s| parse_f32(&s)) {
                q[0] = x1;
            }
            if let Some(x2) = btn_ref.get_attribute("data-x2").and_then(|s| parse_f32(&s)) {
                q[1] = x2;
            }
            st.params.query = Some(q);
            st.redraw();
            st.sync_sliders_and_url();
            st.clear_falsified();
        }
    });
    let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
    cb.forget();
}

fn attach_contract_editor(
    ta: &HtmlTextAreaElement,
    fix_btn: Option<Element>,
    state: Rc<RefCell<LiveState>>,
) {
    let ta_ref = ta.clone();
    let st_in = Rc::clone(&state);
    let on_in = Closure::<dyn FnMut(web_sys::Event)>::new(move |_: web_sys::Event| {
        let text = ta_ref.value();
        if let Ok(mut st) = st_in.try_borrow_mut() {
            match st.model.eval_contract(&text) {
                Ok((vals, msg)) => {
                    st.params.query = Some([vals[0], vals[1]]);
                    st.params.threshold = vals[2];
                    st.params.param = vals[3];
                    set_text(&st.invariant, &msg);
                    st.redraw();
                    st.update_share_hash([vals[0], vals[1]]);
                }
                Err(err) => {
                    set_text(&st.invariant, &err);
                }
            }
        }
    });
    let _ = ta.add_event_listener_with_callback("input", on_in.as_ref().unchecked_ref());
    on_in.forget();

    if let Some(btn) = fix_btn {
        let on_fix = Closure::<dyn FnMut(web_sys::Event)>::new(move |_: web_sys::Event| {
            if let Ok(mut st) = state.try_borrow_mut() {
                let q = st.default_query();
                st.params = RenderParams {
                    query: Some(q),
                    hover: None,
                    threshold: 0.5,
                    param: 1.0,
                };
                st.redraw();
                st.sync_sliders_and_url();
                let spec = AprModel::default_spec(q, 0.5, 1.0);
                if let Ok((_, msg)) = st.model.eval_contract(&spec) {
                    set_text(&st.invariant, &msg);
                }
            }
        });
        let _ = btn.add_event_listener_with_callback("click", on_fix.as_ref().unchecked_ref());
        on_fix.forget();
    }
}
