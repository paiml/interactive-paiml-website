//! Browser DOM host for `nb-pack-01-web` (`wasm32`):
//! mounts `canvas[data-notebook-preset]`, binds PointerEvent Pan/Brush + WheelEvent zoom,
//! updates `<output aria-live="polite">`, and exports `.apr-nb.json` / `.ipynb` / `.svg` / `.png`.

use std::cell::RefCell;
use std::rc::Rc;

use js_sys::Array;
use nb_core::NotebookId;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{
    AddEventListenerOptions, Blob, BlobPropertyBag, Document, Element, Event, HtmlAnchorElement,
    HtmlCanvasElement, HtmlInputElement, HtmlTextAreaElement, PointerEvent, Url, WheelEvent,
    Window,
};

use crate::controller::{InteractionMode, NotebookController};
use crate::render::paint_canvas;

struct MountedNotebook {
    window: Window,
    doc: Document,
    canvas: HtmlCanvasElement,
    ctrl: NotebookController,
    poster_el: Option<Element>,
    mode_btn: Option<Element>,
    live_el: Option<Element>,
    assert_el: Option<Element>,
    telemetry_el: Option<Element>,
    thead_el: Option<Element>,
    table_el: Option<Element>,
    spec_el: Option<HtmlTextAreaElement>,
    share_el: Option<HtmlInputElement>,
    dragging: bool,
    drag_start: (f64, f64),
    last_pt: (f64, f64),
}

impl MountedNotebook {
    fn render_and_sync(&mut self) {
        let dpr = self.window.device_pixel_ratio();
        paint_canvas(&self.canvas, dpr, &self.ctrl);
        if let Some(poster) = &self.poster_el {
            let _ = poster.set_attribute("hidden", "");
        }
        let _ = self
            .canvas
            .set_attribute("class", self.ctrl.mode.css_class());
        set_text(&self.mode_btn, self.ctrl.mode.label());
        set_text(&self.live_el, &self.ctrl.crosshair_text());
        set_text(&self.assert_el, &self.ctrl.frame.assertion_msg);
        set_text(&self.telemetry_el, &self.ctrl.frame.telemetry);
        if let Some(el) = &self.assert_el {
            let state = if self.ctrl.frame.assertion_ok {
                "ok"
            } else {
                "falsified"
            };
            let _ = el.set_attribute("data-assertion-state", state);
        }
        if let Some(ta) = &self.spec_el {
            ta.set_value(&self.ctrl.spec);
        }
        self.sync_table();
        self.sync_share_url();
    }

    fn sync_table(&self) {
        self.sync_thead();
        self.sync_tbody();
    }

    fn sync_thead(&self) {
        let Some(thead) = &self.thead_el else {
            return;
        };
        clear_children(thead);
        let Ok(tr) = self.doc.create_element("tr") else {
            return;
        };
        for hdr in &self.ctrl.frame.table_headers {
            append_cell(&self.doc, &tr, "th", hdr);
        }
        let _ = thead.append_child(&tr);
    }

    fn sync_tbody(&self) {
        let Some(tbody) = &self.table_el else {
            return;
        };
        clear_children(tbody);
        for row in &self.ctrl.frame.table_rows {
            let Ok(tr) = self.doc.create_element("tr") else {
                continue;
            };
            for cell in row {
                append_cell(&self.doc, &tr, "td", cell);
            }
            let _ = tbody.append_child(&tr);
        }
    }

    fn sync_share_url(&self) {
        let Some(hash) = self.ctrl.encode_hash() else {
            return;
        };
        if let Ok(hist) = self.window.history() {
            let _ = hist.replace_state_with_url(&JsValue::NULL, "", Some(&hash));
        }
        let full = self
            .window
            .location()
            .href()
            .unwrap_or_else(|_| hash.clone());
        if let Some(inp) = &self.share_el {
            inp.set_value(&full);
        }
    }

    fn trigger_text_download(&self, filename: &str, mime: &str, body: &str) {
        let parts = Array::new();
        parts.push(&JsValue::from_str(body));
        let opts = BlobPropertyBag::new();
        opts.set_type(mime);
        let Ok(blob) = Blob::new_with_str_sequence_and_options(&parts, &opts) else {
            return;
        };
        self.download_blob(filename, &blob);
    }

    fn download_blob(&self, filename: &str, blob: &Blob) {
        let Ok(url) = Url::create_object_url_with_blob(blob) else {
            return;
        };
        if let Ok(el) = self.doc.create_element("a") {
            if let Ok(a) = el.dyn_into::<HtmlAnchorElement>() {
                a.set_href(&url);
                a.set_download(filename);
                a.click();
            }
        }
        // Deferred revoke (5,000 ms) so slow downloads never race URL revocation
        let revoke_url = url.clone();
        let cb = Closure::once(move || {
            let _ = Url::revoke_object_url(&revoke_url);
        });
        let _ = self
            .window
            .set_timeout_with_callback_and_timeout_and_arguments_0(
                cb.as_ref().unchecked_ref(),
                5000,
            );
        cb.forget();
    }

    fn trigger_png_download(&self) {
        let doc = self.doc.clone();
        let win = self.window.clone();
        let fname = format!("{}.png", self.ctrl.id.slug());
        let cb = Closure::once(move |blob_opt: JsValue| {
            let Ok(blob) = blob_opt.dyn_into::<Blob>() else {
                return;
            };
            let Ok(url) = Url::create_object_url_with_blob(&blob) else {
                return;
            };
            if let Ok(el) = doc.create_element("a") {
                if let Ok(a) = el.dyn_into::<HtmlAnchorElement>() {
                    a.set_href(&url);
                    a.set_download(&fname);
                    a.click();
                }
            }
            let revoke = url.clone();
            let rev_cb = Closure::once(move || {
                let _ = Url::revoke_object_url(&revoke);
            });
            let _ = win.set_timeout_with_callback_and_timeout_and_arguments_0(
                rev_cb.as_ref().unchecked_ref(),
                5000,
            );
            rev_cb.forget();
        });
        let _ = self
            .canvas
            .to_blob_with_type(cb.as_ref().unchecked_ref(), "image/png");
        cb.forget();
    }
}

fn clear_children(el: &Element) {
    while let Some(child) = el.first_child() {
        let _ = el.remove_child(&child);
    }
}

fn append_cell(doc: &Document, tr: &Element, tag: &str, text: &str) {
    if let Ok(cell) = doc.create_element(tag) {
        cell.set_text_content(Some(text));
        let _ = tr.append_child(&cell);
    }
}

fn set_text(el: &Option<Element>, txt: &str) {
    if let Some(node) = el {
        node.set_text_content(Some(txt));
    }
}

fn canvas_coords(canvas: &HtmlCanvasElement, e: &PointerEvent, w: f64, h: f64) -> (f64, f64) {
    let rect = canvas.get_bounding_client_rect();
    let rw = rect.width().max(1.0);
    let rh = rect.height().max(1.0);
    let x = ((f64::from(e.client_x()) - rect.left()) / rw) * w;
    let y = ((f64::from(e.client_y()) - rect.top()) / rh) * h;
    (gg_core::clamp_f64(x, 0.0, w), gg_core::clamp_f64(y, 0.0, h))
}

fn bind_click(scope: &Element, sel: &str, mut f: Box<dyn FnMut()>) {
    let Ok(Some(el)) = scope.query_selector(sel) else {
        return;
    };
    let cb = Closure::<dyn FnMut(Event)>::new(move |_e: Event| f());
    let _ = el.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
    cb.forget();
}

/// Mount all `canvas[data-notebook-preset]` elements on the page.
pub fn mount_all() {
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
        let Some(node) = nodes.item(i) else {
            continue;
        };
        let Ok(canvas) = node.dyn_into::<HtmlCanvasElement>() else {
            continue;
        };
        mount_one(&window, &doc, canvas);
    }
}

fn mount_one(window: &Window, doc: &Document, canvas: HtmlCanvasElement) {
    let Some(preset_attr) = canvas.get_attribute("data-notebook-preset") else {
        return;
    };
    let Some(id) = NotebookId::from_attr(&preset_attr) else {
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

    let rect = canvas.get_bounding_client_rect();
    let css_w = if rect.width() >= 280.0 {
        rect.width()
    } else {
        640.0
    };
    let css_h = if css_w < 540.0 { 460.0 } else { 380.0 };
    let mut ctrl = NotebookController::new(id, css_w, css_h, dataset_sha, wasm_sha);
    if let Ok(hash) = window.location().hash() {
        if hash.starts_with("#nb=") {
            let _ = ctrl.decode_and_apply_hash(&hash);
        }
    }

    let poster_el = scope.query_selector(".poster").ok().flatten();
    let mode_btn = scope.query_selector("[data-nb-mode]").ok().flatten();
    let live_el = scope.query_selector("[data-nb-live]").ok().flatten();
    let assert_el = scope.query_selector("[data-nb-assertion]").ok().flatten();
    let telemetry_el = scope.query_selector("[data-nb-telemetry]").ok().flatten();
    let thead_el = scope.query_selector("[data-nb-thead]").ok().flatten();
    let table_el = scope.query_selector("[data-nb-table]").ok().flatten();
    let spec_el = scope
        .query_selector("[data-nb-spec]")
        .ok()
        .flatten()
        .and_then(|e| e.dyn_into::<HtmlTextAreaElement>().ok());
    let share_el = scope
        .query_selector("[data-nb-share]")
        .ok()
        .flatten()
        .and_then(|e| e.dyn_into::<HtmlInputElement>().ok());

    let state = Rc::new(RefCell::new(MountedNotebook {
        window: window.clone(),
        doc: doc.clone(),
        canvas: canvas.clone(),
        ctrl,
        poster_el,
        mode_btn,
        live_el,
        assert_el,
        telemetry_el,
        thead_el,
        table_el,
        spec_el,
        share_el,
        dragging: false,
        drag_start: (0.0, 0.0),
        last_pt: (0.0, 0.0),
    }));

    state.borrow_mut().render_and_sync();
    let _ = scope.set_attribute("data-stage-mounted", "1");
    wire_controls(&scope, &state);
    wire_pointer_and_wheel(&canvas, &state);
}

fn wire_controls(scope: &Element, state: &Rc<RefCell<MountedNotebook>>) {
    let s = Rc::clone(state);
    bind_click(
        scope,
        "[data-nb-apply]",
        Box::new(move || {
            let mut m = s.borrow_mut();
            if let Some(ta) = &m.spec_el {
                let raw = ta.value();
                let _ = m.ctrl.apply_spec(&raw);
            }
            m.render_and_sync();
        }),
    );

    let s = Rc::clone(state);
    bind_click(
        scope,
        "[data-nb-mode]",
        Box::new(move || {
            let mut m = s.borrow_mut();
            m.ctrl.toggle_mode();
            m.render_and_sync();
        }),
    );

    let s = Rc::clone(state);
    bind_click(
        scope,
        "[data-nb-scenario]",
        Box::new(move || {
            let mut m = s.borrow_mut();
            m.ctrl.cycle_scenario();
            m.render_and_sync();
        }),
    );

    let s = Rc::clone(state);
    bind_click(
        scope,
        "[data-nb-falsify]",
        Box::new(move || {
            let mut m = s.borrow_mut();
            m.ctrl.falsify();
            m.render_and_sync();
        }),
    );

    let s = Rc::clone(state);
    bind_click(
        scope,
        "[data-nb-repair]",
        Box::new(move || {
            let mut m = s.borrow_mut();
            m.ctrl.repair();
            m.render_and_sync();
        }),
    );

    wire_exports(scope, state);
}

fn wire_exports(scope: &Element, state: &Rc<RefCell<MountedNotebook>>) {
    let s = Rc::clone(state);
    bind_click(
        scope,
        "[data-nb-export-json]",
        Box::new(move || {
            let m = s.borrow();
            let name = format!("{}.apr-nb.json", m.ctrl.id.slug());
            let body = m.ctrl.export_apr_nb_json();
            m.trigger_text_download(&name, "application/json", &body);
        }),
    );

    let s = Rc::clone(state);
    bind_click(
        scope,
        "[data-nb-export-ipynb]",
        Box::new(move || {
            let m = s.borrow();
            let name = format!("{}.ipynb", m.ctrl.id.slug());
            let body = m.ctrl.export_ipynb();
            m.trigger_text_download(&name, "application/x-ipynb+json", &body);
        }),
    );

    let s = Rc::clone(state);
    bind_click(
        scope,
        "[data-nb-export-svg]",
        Box::new(move || {
            let m = s.borrow();
            let name = format!("{}.svg", m.ctrl.id.slug());
            let body = m.ctrl.export_svg();
            m.trigger_text_download(&name, "image/svg+xml", &body);
        }),
    );

    let s = Rc::clone(state);
    bind_click(
        scope,
        "[data-nb-export-png]",
        Box::new(move || {
            s.borrow().trigger_png_download();
        }),
    );
}

fn wire_pointer_and_wheel(canvas: &HtmlCanvasElement, state: &Rc<RefCell<MountedNotebook>>) {
    wire_pointer_down_and_move(canvas, state);
    wire_pointer_up_and_wheel(canvas, state);
}

fn wire_pointer_down_and_move(canvas: &HtmlCanvasElement, state: &Rc<RefCell<MountedNotebook>>) {
    let s = Rc::clone(state);
    let down = Closure::<dyn FnMut(PointerEvent)>::new(move |e: PointerEvent| {
        let mut m = s.borrow_mut();
        let pt = canvas_coords(&m.canvas, &e, m.ctrl.width, m.ctrl.height);
        m.dragging = true;
        m.drag_start = pt;
        m.last_pt = pt;
        let _ = m.canvas.set_pointer_capture(e.pointer_id());
    });
    let _ = canvas.add_event_listener_with_callback("pointerdown", down.as_ref().unchecked_ref());
    down.forget();

    let s = Rc::clone(state);
    let mv = Closure::<dyn FnMut(PointerEvent)>::new(move |e: PointerEvent| {
        let mut m = s.borrow_mut();
        let pt = canvas_coords(&m.canvas, &e, m.ctrl.width, m.ctrl.height);
        let readout = m.ctrl.set_hover(pt.0, pt.1);
        set_text(&m.live_el, &readout);
        if m.dragging {
            apply_drag_move(&mut m, pt);
        }
        let dpr = m.window.device_pixel_ratio();
        paint_canvas(&m.canvas, dpr, &m.ctrl);
    });
    let _ = canvas.add_event_listener_with_callback("pointermove", mv.as_ref().unchecked_ref());
    mv.forget();
}

fn apply_drag_move(m: &mut MountedNotebook, pt: (f64, f64)) {
    match m.ctrl.mode {
        InteractionMode::Pan => m.ctrl.apply_pan(pt.0 - m.last_pt.0, pt.1 - m.last_pt.1),
        InteractionMode::Brush => {
            m.ctrl.brush_rect = Some((m.drag_start.0, m.drag_start.1, pt.0, pt.1));
        }
    }
    m.last_pt = pt;
}

fn wire_pointer_up_and_wheel(canvas: &HtmlCanvasElement, state: &Rc<RefCell<MountedNotebook>>) {
    let s = Rc::clone(state);
    let up = Closure::<dyn FnMut(PointerEvent)>::new(move |e: PointerEvent| {
        let mut m = s.borrow_mut();
        if m.dragging {
            let pt = canvas_coords(&m.canvas, &e, m.ctrl.width, m.ctrl.height);
            m.dragging = false;
            if m.ctrl.mode == InteractionMode::Brush {
                let (x0, y0) = m.drag_start;
                m.ctrl.commit_brush(x0, y0, pt.0, pt.1);
            }
            m.render_and_sync();
        }
    });
    let _ = canvas.add_event_listener_with_callback("pointerup", up.as_ref().unchecked_ref());
    up.forget();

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
