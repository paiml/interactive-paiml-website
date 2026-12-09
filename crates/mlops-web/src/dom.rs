//! Browser Canvas2D mount, interactive LLM/MLOps controls, HF `config.json` ingestion,
//! 6-artifact Run Pack exporter, `sim-state-v1` URL hash sync, and `window.__paimlSim` bridge (`wasm32` only).

#![cfg(target_arch = "wasm32")]

use crate::scene::{DrawOp, STAGE_H, STAGE_W};
use crate::MlopsApp;
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{
    CanvasRenderingContext2d, Document, Element, Event, HtmlCanvasElement, HtmlElement,
    HtmlInputElement, HtmlSelectElement, HtmlTextAreaElement, Window,
};

const DEFAULT_SEED: u64 = 7003;

struct Mount {
    app: MlopsApp,
    canvas: HtmlCanvasElement,
    ctx: CanvasRenderingContext2d,
    root: Element,
    manual_step: bool,
    last_ms: Option<f64>,
}

impl Mount {
    fn render(&self) {
        let dpr = web_sys::window()
            .map_or(1.0, |w| w.device_pixel_ratio())
            .clamp(1.0, 2.0);
        let rect = self.canvas.get_bounding_client_rect();
        let pw = (rect.width().max(320.0) * dpr).round() as u32;
        let ph = (rect.height().max(180.0) * dpr).round() as u32;
        if self.canvas.width() != pw || self.canvas.height() != ph {
            self.canvas.set_width(pw);
            self.canvas.set_height(ph);
        }
        let _ = self.ctx.set_transform(
            (pw as f64) / STAGE_W,
            0.0,
            0.0,
            (ph as f64) / STAGE_H,
            0.0,
            0.0,
        );
        for op in self.app.scene() {
            draw_op(&self.ctx, &op);
        }
    }

    fn sync_ui(&self) {
        set_text(&self.root, "[data-sim-steps]", &self.app.steps.to_string());
        set_text(
            &self.root,
            "[data-sim-invariant]",
            &self.app.invariant_readout(),
        );
        set_text(&self.root, "[data-sim-metric]", &self.app.metric_readout());
        set_text(
            &self.root,
            "button[data-sim-scenario]",
            &self.app.scenario_label(),
        );
        set_text(&self.root, "[data-mlops-hf-status]", &self.app.hf_status);
        set_select(
            &self.root,
            "select[data-mlops-model]",
            &self.app.sim.model.id,
        );
        set_select(&self.root, "select[data-mlops-gpu]", self.app.sim.gpu.id);
        set_select(
            &self.root,
            "select[data-mlops-method]",
            self.app.current_method_slug(),
        );
        set_select(
            &self.root,
            "select[data-mlops-quant]",
            self.app.current_quant_slug(),
        );
        set_select(
            &self.root,
            "select[data-mlops-shard]",
            self.app.current_sharding_slug(),
        );
        let artifact = self.app.export_artifact(&self.app.export_kind);
        set_text(&self.root, "[data-mlops-export-out]", &artifact);
        if let Ok(Some(el)) = self.root.query_selector("input[data-sim-share-url]") {
            if let Ok(inp) = el.dyn_into::<HtmlInputElement>() {
                inp.set_value(&self.app.export_url_hash());
            }
        }
    }
}

fn draw_op(ctx: &CanvasRenderingContext2d, op: &DrawOp) {
    match op {
        DrawOp::FillRect { x, y, w, h, color } => {
            ctx.set_fill_style_str(color);
            ctx.fill_rect(*x, *y, *w, *h);
        }
        DrawOp::StrokeRect {
            x,
            y,
            w,
            h,
            color,
            width,
        } => {
            ctx.set_stroke_style_str(color);
            ctx.set_line_width(*width);
            ctx.stroke_rect(*x, *y, *w, *h);
        }
        DrawOp::FillCircle { cx, cy, r, color } => {
            ctx.begin_path();
            let _ = ctx.arc(*cx, *cy, *r, 0.0, std::f64::consts::TAU);
            ctx.set_fill_style_str(color);
            ctx.fill();
        }
        DrawOp::Line {
            x1,
            y1,
            x2,
            y2,
            color,
            width,
        } => {
            ctx.begin_path();
            ctx.move_to(*x1, *y1);
            ctx.line_to(*x2, *y2);
            ctx.set_stroke_style_str(color);
            ctx.set_line_width(*width);
            ctx.stroke();
        }
        DrawOp::Text {
            x,
            y,
            size,
            color,
            text,
        } => {
            ctx.set_fill_style_str(color);
            ctx.set_font(&format!("700 {size}px monospace"));
            let _ = ctx.fill_text(text, *x, *y);
        }
    }
}

fn set_text(root: &Element, selector: &str, text: &str) {
    if let Ok(Some(el)) = root.query_selector(selector) {
        el.set_text_content(Some(text));
    }
}

fn set_select(root: &Element, selector: &str, value: &str) {
    if let Ok(Some(el)) = root.query_selector(selector) {
        if let Ok(sel) = el.dyn_into::<HtmlSelectElement>() {
            sel.set_value(value);
        }
    }
}

fn hide_poster(root: &Element) {
    if let Ok(Some(el)) = root.query_selector("[data-sim-poster]") {
        let _ = el.set_attribute("hidden", "");
        if let Ok(h) = el.dyn_into::<HtmlElement>() {
            let _ = h.style().set_property("display", "none");
        }
    }
}

#[wasm_bindgen(start)]
pub fn start() {
    let Some(window) = web_sys::window() else {
        return;
    };
    let Some(document) = window.document() else {
        return;
    };
    if document.ready_state() == "loading" {
        let win = window.clone();
        let doc = document.clone();
        let cb = Closure::once(move |_ev: Event| mount_all(&win, &doc));
        let _ = document
            .add_event_listener_with_callback("DOMContentLoaded", cb.as_ref().unchecked_ref());
        cb.forget();
    } else {
        mount_all(&window, &document);
    }
}

fn mount_all(window: &Window, document: &Document) {
    let Ok(nodes) = document.query_selector_all("canvas[data-sim-preset='llm_gpu_theater']") else {
        return;
    };
    for i in 0..nodes.length() {
        let Some(canvas) = nodes
            .item(i)
            .and_then(|n| n.dyn_into::<HtmlCanvasElement>().ok())
        else {
            continue;
        };
        mount_one(window, canvas, i == 0);
    }
}

fn mount_one(window: &Window, canvas: HtmlCanvasElement, bind_bridge: bool) {
    let Ok(Some(ctx_obj)) = canvas.get_context("2d") else {
        return;
    };
    let Ok(ctx) = ctx_obj.dyn_into::<CanvasRenderingContext2d>() else {
        return;
    };
    let root = canvas
        .closest("[data-sim-root]")
        .ok()
        .flatten()
        .unwrap_or_else(|| canvas.clone().into());
    let seed = canvas
        .get_attribute("data-sim-seed")
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(DEFAULT_SEED);

    let mut app = MlopsApp::new(seed);
    let search = window.location().search().unwrap_or_default();
    app.apply_query_string(&search);
    if let Ok(hash) = window.location().hash() {
        if hash.starts_with("#s=") {
            let _ = app.import_url_hash(&hash);
        }
    }
    let mount = Rc::new(RefCell::new(Mount {
        app,
        canvas,
        ctx,
        root: root.clone(),
        manual_step: search.contains("manual_step=1"),
        last_ms: None,
    }));

    if let Ok(m) = mount.try_borrow() {
        m.render();
        m.sync_ui();
        hide_poster(&m.root);
    }

    wire_buttons(&root, &mount);
    wire_selects(&root, &mount);
    wire_hf_ingest(&root, &mount);
    if bind_bridge {
        expose_bridge(window, &mount);
    }
    start_raf(window, mount);
}

fn wire_buttons(root: &Element, mount: &Rc<RefCell<Mount>>) {
    wire_toggle(root, mount);
    if let Ok(Some(btn)) = root.query_selector("[data-sim-reset]") {
        on_click(&btn, mount, |s| s.app.reset());
    }
    if let Ok(Some(btn)) = root.query_selector("button[data-sim-scenario]") {
        on_click(&btn, mount, |s| s.app.cycle_scenario());
    }
}

fn wire_toggle(root: &Element, mount: &Rc<RefCell<Mount>>) {
    if let Ok(Some(btn)) = root.query_selector("[data-sim-toggle]") {
        let m = Rc::clone(mount);
        let b = btn.clone();
        let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            if let Ok(mut s) = m.try_borrow_mut() {
                s.app.playing = !s.app.playing;
                b.set_text_content(Some(if s.app.playing { "Pause" } else { "Play" }));
                let _ =
                    b.set_attribute("aria-pressed", if s.app.playing { "true" } else { "false" });
            }
        });
        let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
        cb.forget();
    }
}

/// Run `act` on the mount at each click, then redraw.
fn on_click(el: &Element, mount: &Rc<RefCell<Mount>>, act: impl Fn(&mut Mount) + 'static) {
    let m = Rc::clone(mount);
    let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
        if let Ok(mut s) = m.try_borrow_mut() {
            act(&mut s);
            s.render();
            s.sync_ui();
        }
    });
    let _ = el.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
    cb.forget();
}

fn wire_select(
    root: &Element,
    selector: &str,
    mount: &Rc<RefCell<Mount>>,
    apply: fn(&mut MlopsApp, &str),
) {
    let Ok(Some(el)) = root.query_selector(selector) else {
        return;
    };
    let Ok(sel) = el.dyn_into::<HtmlSelectElement>() else {
        return;
    };
    let m = Rc::clone(mount);
    let s_el = sel.clone();
    let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
        let val = s_el.value();
        if let Ok(mut st) = m.try_borrow_mut() {
            apply(&mut st.app, &val);
            st.render();
            st.sync_ui();
        }
    });
    let _ = sel.add_event_listener_with_callback("change", cb.as_ref().unchecked_ref());
    cb.forget();
}

fn wire_selects(root: &Element, mount: &Rc<RefCell<Mount>>) {
    wire_select(root, "select[data-mlops-model]", mount, |a, v| {
        a.set_model(v)
    });
    wire_select(root, "select[data-mlops-gpu]", mount, |a, v| a.set_gpu(v));
    wire_select(root, "select[data-mlops-method]", mount, |a, v| {
        a.set_method(v)
    });
    wire_select(root, "select[data-mlops-quant]", mount, |a, v| {
        a.set_quant(v)
    });
    wire_select(root, "select[data-mlops-shard]", mount, |a, v| {
        a.set_sharding(v)
    });
    wire_select(root, "select[data-mlops-batch]", mount, |a, v| {
        if let Ok(b) = v.parse::<usize>() {
            a.set_batch(b);
        }
    });
    wire_select(root, "select[data-mlops-seq]", mount, |a, v| {
        if let Ok(s) = v.parse::<usize>() {
            a.set_seq_len(s);
        }
    });
    wire_select(root, "select[data-mlops-dp]", mount, |a, v| {
        if let Ok(d) = v.parse::<usize>() {
            a.set_dp(d);
        }
    });
    wire_select(root, "select[data-mlops-export-kind]", mount, |a, v| {
        a.export_kind = v.to_string();
    });
}

fn wire_hf_ingest(root: &Element, mount: &Rc<RefCell<Mount>>) {
    let ta = root
        .query_selector("textarea[data-mlops-hf-json]")
        .ok()
        .flatten()
        .and_then(|e| e.dyn_into::<HtmlTextAreaElement>().ok());
    let btn = root
        .query_selector("button[data-mlops-parse-hf]")
        .ok()
        .flatten();
    if let (Some(ta), Some(btn)) = (ta, btn) {
        let m = Rc::clone(mount);
        let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            let text = ta.value();
            if let Ok(mut s) = m.try_borrow_mut() {
                if let Err(err) = s.app.ingest_hf_json(&text) {
                    s.app.hf_status = format!("FAIL: {err}");
                }
                s.render();
                s.sync_ui();
            }
        });
        let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
        cb.forget();
    }
}

fn set_prop(obj: &js_sys::Object, k: &str, v: &JsValue) {
    let _ = js_sys::Reflect::set(obj, &JsValue::from_str(k), v);
}

fn expose_bridge(window: &Window, mount: &Rc<RefCell<Mount>>) {
    let bridge = js_sys::Object::new();
    expose_inputs(&bridge, mount);
    expose_steps(&bridge, mount);
    expose_outputs(&bridge, mount);
    let _ = js_sys::Reflect::set(window, &JsValue::from_str("__paimlSim"), &bridge);
}

fn expose_inputs(bridge: &js_sys::Object, mount: &Rc<RefCell<Mount>>) {
    let m = Rc::clone(mount);
    let f = Closure::<dyn FnMut(bool)>::new(move |en: bool| {
        if let Ok(mut s) = m.try_borrow_mut() {
            s.manual_step = en;
        }
    });
    set_prop(bridge, "setManualStep", f.as_ref());
    f.forget();

    let m = Rc::clone(mount);
    let f = Closure::<dyn FnMut(String)>::new(move |spec: String| {
        if let Ok(mut s) = m.try_borrow_mut() {
            s.app.apply_params(&spec);
            s.sync_ui();
            s.render();
        }
    });
    set_prop(bridge, "setParams", f.as_ref());
    f.forget();
}

fn expose_steps(bridge: &js_sys::Object, mount: &Rc<RefCell<Mount>>) {
    let m = Rc::clone(mount);
    let f = Closure::<dyn FnMut(f64)>::new(move |dt: f64| {
        if let Ok(mut s) = m.try_borrow_mut() {
            s.app.step_deterministic(dt);
            s.sync_ui();
            if !s.manual_step {
                s.render();
            }
        }
    });
    set_prop(bridge, "step", f.as_ref());
    f.forget();

    let m = Rc::clone(mount);
    let f = Closure::<dyn FnMut(f64)>::new(move |t: f64| {
        if let Ok(mut s) = m.try_borrow_mut() {
            s.app.step_to(t);
            s.sync_ui();
            if !s.manual_step {
                s.render();
            }
        }
    });
    set_prop(bridge, "stepTo", f.as_ref());
    f.forget();
}

fn expose_outputs(bridge: &js_sys::Object, mount: &Rc<RefCell<Mount>>) {
    let m = Rc::clone(mount);
    let f = Closure::<dyn FnMut()>::new(move || {
        if let Ok(s) = m.try_borrow() {
            s.render();
        }
    });
    set_prop(bridge, "render", f.as_ref());
    set_prop(bridge, "renderFrame", f.as_ref());
    f.forget();

    let m = Rc::clone(mount);
    let f = Closure::<dyn FnMut() -> String>::new(move || {
        m.try_borrow()
            .map_or_else(|_| String::new(), |s| s.app.state_hash_hex())
    });
    set_prop(bridge, "stateHash", f.as_ref());
    f.forget();

    let m = Rc::clone(mount);
    let f = Closure::<dyn FnMut() -> String>::new(move || {
        m.try_borrow()
            .map_or_else(|_| String::new(), |s| s.app.export_url_hash())
    });
    set_prop(bridge, "exportUrl", f.as_ref());
    f.forget();
}

type RafSlot = Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>>;

fn start_raf(window: &Window, mount: Rc<RefCell<Mount>>) {
    let slot: RafSlot = Rc::new(RefCell::new(None));
    let slot_c = Rc::clone(&slot);
    let win_c = window.clone();
    *slot.borrow_mut() = Some(Closure::new(move |ts: f64| {
        let keep = if let Ok(mut s) = mount.try_borrow_mut() {
            if !s.canvas.is_connected() {
                false
            } else {
                let dt = s
                    .last_ms
                    .map_or(1.0 / 60.0, |p| ((ts - p) * 0.001).clamp(0.001, 0.05));
                s.last_ms = Some(ts);
                if s.app.playing && !s.manual_step {
                    s.app.step_deterministic(dt);
                    s.render();
                }
                true
            }
        } else {
            true
        };
        if !keep {
            *slot_c.borrow_mut() = None;
            return;
        }
        if let Some(cb) = slot_c.borrow().as_ref() {
            let _ = win_c.request_animation_frame(cb.as_ref().unchecked_ref());
        }
    }));
    let guard = slot.borrow();
    if let Some(cb) = guard.as_ref() {
        let _ = window.request_animation_frame(cb.as_ref().unchecked_ref());
    }
}
