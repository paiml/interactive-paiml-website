//! Browser DOM mounting, `fetch()` loading, SHA-256 verification, HiDPI Canvas2D, and pointer interaction.

use std::cell::RefCell;
use std::rc::Rc;

use js_sys::Uint8Array;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{
    CanvasRenderingContext2d, Document, Element, HtmlCanvasElement, PointerEvent, Response, Window,
};

use crate::format::{is_valid_sha256_hex, ModelKind, ModelSpec};
use crate::models::AprModel;
use crate::render::{render_model, PlotBounds};

struct MountTargets {
    window: Window,
    canvas: HtmlCanvasElement,
    status: Option<Element>,
    metric: Option<Element>,
    reset: Option<Element>,
    poster: Option<Element>,
}

struct LiveState {
    window: Window,
    model: AprModel,
    query: Option<[f32; 2]>,
    canvas: HtmlCanvasElement,
    ctx: CanvasRenderingContext2d,
    metric: Option<Element>,
    poster: Option<Element>,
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

impl LiveState {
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
            self.query,
        );
        if let Some(poster) = &self.poster {
            let _ = poster.set_attribute("hidden", "");
            let _ = poster.set_attribute("style", "display:none");
        }
        if let Some(el) = &self.metric {
            el.set_text_content(Some(&self.model.format_metric(self.query)));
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
    for _ in 0..4 {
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

fn set_text(el: &Option<Element>, text: &str) {
    if let Some(node) = el {
        node.set_text_content(Some(text));
    }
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
        status: find_scoped(&doc, el, "[data-apr-status]"),
        metric: find_scoped(&doc, el, "[data-apr-metric]"),
        reset: find_scoped(&doc, el, "[data-apr-reset]"),
        poster: find_parent_poster(el),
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

    let window_ref = targets.window.clone();
    let state = Rc::new(RefCell::new(LiveState {
        window: targets.window,
        model,
        query: None,
        canvas: targets.canvas.clone(),
        ctx,
        metric: targets.metric,
        poster: targets.poster,
    }));
    if let Ok(st) = state.try_borrow() {
        st.redraw();
    }

    attach_canvas_click(&targets.canvas, Rc::clone(&state));
    attach_resize_redraw(&window_ref, Rc::clone(&state));
    if let Some(reset_btn) = targets.reset {
        attach_reset_click(&reset_btn, state);
    }
}

fn attach_canvas_click(canvas: &HtmlCanvasElement, state: Rc<RefCell<LiveState>>) {
    let canvas_ref = canvas.clone();
    let cb = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
        let rect = canvas_ref.get_bounding_client_rect();
        let (css_w, css_h) = css_dimensions(&canvas_ref);
        let px = (f64::from(ev.client_x()) - rect.left()) as f32;
        let py = (f64::from(ev.client_y()) - rect.top()) as f32;

        if let Ok(mut st) = state.try_borrow_mut() {
            let bounds = PlotBounds::for_model(&st.model);
            st.query = Some(bounds.from_px(px, py, css_w as f32, css_h as f32));
            st.redraw();
        }
    });
    let _ = canvas.add_event_listener_with_callback("pointerdown", cb.as_ref().unchecked_ref());
    cb.forget();
}

fn attach_resize_redraw(window: &Window, state: Rc<RefCell<LiveState>>) {
    let cb = Closure::<dyn FnMut(web_sys::Event)>::new(move |_: web_sys::Event| {
        if let Ok(st) = state.try_borrow() {
            st.redraw();
        }
    });
    let _ = window.add_event_listener_with_callback("resize", cb.as_ref().unchecked_ref());
    cb.forget();
}

fn attach_reset_click(btn: &Element, state: Rc<RefCell<LiveState>>) {
    let cb = Closure::<dyn FnMut(web_sys::Event)>::new(move |_: web_sys::Event| {
        if let Ok(mut st) = state.try_borrow_mut() {
            st.query = None;
            st.redraw();
        }
    });
    let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
    cb.forget();
}
