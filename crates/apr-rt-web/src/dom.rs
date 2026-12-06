//! Browser DOM mounting, `fetch()` loading, SHA-256 verification, HiDPI Canvas2D, and pointer interaction.

use std::cell::RefCell;
use std::rc::Rc;

use js_sys::Uint8Array;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};
use web_sys::{
    CanvasRenderingContext2d, Document, Element, HtmlCanvasElement, PointerEvent, Response, Window,
};

use crate::format::{is_valid_sha256_hex, ModelKind};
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
    let expected_kind = match ModelKind::from_slug(&slug) {
        Ok(k) => k,
        Err(e) => {
            set_text(&targets.status, e.as_str());
            return;
        }
    };

    let _ = targets.canvas.set_attribute("data-apr-mounted", "1");
    set_text(&targets.status, "Loading APR1...");
    spawn_local(async move {
        match fetch_bytes(&window, &url).await {
            Ok(bytes) => finish_mount(targets, &bytes, &expected_sha, expected_kind),
            Err(msg) => set_text(&targets.status, &msg),
        }
    });
}

async fn fetch_bytes(window: &Window, url: &str) -> Result<Vec<u8>, String> {
    let resp_val = JsFuture::from(window.fetch_with_str(url))
        .await
        .map_err(|_| "APR1 fetch failed".to_string())?;
    let resp: Response = resp_val
        .dyn_into()
        .map_err(|_| "APR1 invalid response".to_string())?;
    if !resp.ok() {
        return Err(format!("APR1 HTTP {}", resp.status()));
    }
    let buf_promise = resp
        .array_buffer()
        .map_err(|_| "APR1 array_buffer failed".to_string())?;
    let buf = JsFuture::from(buf_promise)
        .await
        .map_err(|_| "APR1 body read failed".to_string())?;
    Ok(Uint8Array::new(&buf).to_vec())
}

fn finish_mount(targets: MountTargets, bytes: &[u8], expected_sha: &str, expected_kind: ModelKind) {
    let model = match AprModel::from_bytes(bytes, Some(expected_sha), Some(expected_kind)) {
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

    let state = Rc::new(RefCell::new(LiveState {
        window: targets.window,
        model,
        query: None,
        canvas: targets.canvas.clone(),
        ctx,
        metric: targets.metric,
        poster: targets.poster,
    }));
    state.borrow().redraw();

    attach_canvas_click(&targets.canvas, Rc::clone(&state));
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

        let mut st = state.borrow_mut();
        let bounds = PlotBounds::for_model(&st.model);
        st.query = Some(bounds.from_px(px, py, css_w as f32, css_h as f32));
        st.redraw();
    });
    let _ = canvas.add_event_listener_with_callback("pointerdown", cb.as_ref().unchecked_ref());
    cb.forget();
}

fn attach_reset_click(btn: &Element, state: Rc<RefCell<LiveState>>) {
    let cb = Closure::<dyn FnMut(web_sys::Event)>::new(move |_: web_sys::Event| {
        let mut st = state.borrow_mut();
        st.query = None;
        st.redraw();
    });
    let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
    cb.forget();
}
