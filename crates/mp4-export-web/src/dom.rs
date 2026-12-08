//! Browser DOM export controller (`wasm32` only):
//! - Zero `wasm-bindgen-futures`, zero `thread_local!`, zero `Closure::once`
//!   so `mp4_export_web_bg.wasm.gz` stays comfortably under `28,672 B`.
//! - Offscreen `1920x1080` Canvas2D compositor with obsidian `#0a0a0a` ground,
//!   aspect-preserving letterbox/pillarbox stage, clipped HUD telemetry strip, and
//!   mandatory lower-right PAIML brain-emblem watermark pill.
//! - Automatic `window.__paimlSim` deterministic 1080p frame-step synergy when
//!   available, falling back cleanly to universal 30 Hz `drawImage` on all canvases.

use std::cell::RefCell;
use std::rc::Rc;

use js_sys::{Function, Object, Reflect};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, Document, Element, HtmlCanvasElement, Path2d, Window};

use crate::cadence::{cap_reached, format_progress, push_u64, CaptureDuration, EXPORT_FPS};
use crate::encoder::{
    get_prop, probe_webcodecs_config, JsBlob, MediaRecorderSession, WebCodecsSession,
};
use crate::framing::{
    clip_hud_text, export_filename, fit_stage_rect, format_hud_line, FramingMode, ACCENT_HEX,
    BG_GROUND_HEX, BORDER_SUBTLE_HEX, EXPORT_HEIGHT, EXPORT_WIDTH, HUD_BG_HEX, HUD_STAGE_HEIGHT,
    HUD_STRIP_HEIGHT, TEXT_PRIMARY_HEX,
};
use crate::watermark::{
    hud_max_text_width, watermark_layout, BRAIN_EMBLEM_PATH, EMBLEM_GRAD_END, EMBLEM_GRAD_START,
    EMBLEM_GRAD_X1, EMBLEM_GRAD_X2, EMBLEM_GRAD_Y1, EMBLEM_GRAD_Y2, EMBLEM_MIN_X, EMBLEM_MIN_Y,
    PILL_BG_CSS, PILL_RADIUS, WATERMARK_WORDMARK,
};

/// Entry point invoked by the lazy `mp4_export_boot.js` listener on `[data-mp4-export-trigger]` click.
#[wasm_bindgen]
pub fn mp4_export_trigger(trigger: &Element) {
    let Ok(Some(bar)) = trigger.closest("[data-mp4-export-bar]") else {
        return;
    };
    match bar.get_attribute("data-mp4-state").as_deref() {
        Some("running") => {
            let _ = bar.set_attribute("data-mp4-state", "stopping");
            return;
        }
        Some("stopping") => return,
        _ => {}
    }
    let _ = bar.set_attribute("data-mp4-state", "running");
    if let Err(err) = start_export(trigger, &bar) {
        let _ = bar.remove_attribute("data-mp4-state");
        set_err_output(&bar, err);
        reset_button(trigger);
    }
}

fn set_output(bar: &Element, msg: &str) {
    if let Ok(Some(out)) = bar.query_selector("output[data-mp4-output]") {
        out.set_text_content(Some(msg));
    }
}

fn set_err_output(bar: &Element, err: &str) {
    let mut msg = String::from("Export failed: ");
    msg.push_str(err);
    set_output(bar, &msg);
}

fn reset_button(trigger: &Element) {
    let _ = Reflect::set(trigger, &JsValue::from_str("disabled"), &JsValue::FALSE);
    trigger.set_text_content(Some("Download MP4 (1080p)"));
}

struct SimBridgeGuard {
    bridge: JsValue,
    active: bool,
}

impl SimBridgeGuard {
    fn try_engage(window: &Window) -> Option<Self> {
        let bridge = Reflect::get(window, &JsValue::from_str("__paimlSim")).ok()?;
        if !bridge.is_object() {
            return None;
        }
        let has_all = ["setManualStep", "setSize", "step", "render"]
            .iter()
            .all(|k| Reflect::get(&bridge, &JsValue::from_str(k)).is_ok_and(|v| v.is_function()));
        if !has_all {
            return None;
        }
        call_method1(&bridge, "setManualStep", &JsValue::from_bool(true));
        call_method2(
            &bridge,
            "setSize",
            &JsValue::from_f64(f64::from(EXPORT_WIDTH)),
            &JsValue::from_f64(f64::from(EXPORT_HEIGHT)),
        );
        Some(Self {
            bridge,
            active: true,
        })
    }

    fn step_and_render(&self, dt_sec: f64) {
        if self.active {
            call_method1(&self.bridge, "step", &JsValue::from_f64(dt_sec));
            call_method0(&self.bridge, "render");
        }
    }
}

impl Drop for SimBridgeGuard {
    fn drop(&mut self) {
        if self.active {
            call_method2(
                &self.bridge,
                "setSize",
                &JsValue::from_f64(0.0),
                &JsValue::from_f64(0.0),
            );
            call_method1(&self.bridge, "setManualStep", &JsValue::from_bool(false));
            self.active = false;
        }
    }
}

fn call_method0(obj: &JsValue, name: &str) {
    if let Ok(f) = Reflect::get(obj, &JsValue::from_str(name)) {
        if let Some(func) = f.dyn_ref::<Function>() {
            let _ = func.call0(obj);
        }
    }
}

fn call_method1(obj: &JsValue, name: &str, a0: &JsValue) {
    if let Ok(f) = Reflect::get(obj, &JsValue::from_str(name)) {
        if let Some(func) = f.dyn_ref::<Function>() {
            let _ = func.call1(obj, a0);
        }
    }
}

fn call_method2(obj: &JsValue, name: &str, a0: &JsValue, a1: &JsValue) {
    if let Ok(f) = Reflect::get(obj, &JsValue::from_str(name)) {
        if let Some(func) = f.dyn_ref::<Function>() {
            let _ = func.call2(obj, a0, a1);
        }
    }
}

fn read_select_value(bar: &Element, selector: &str) -> String {
    bar.query_selector(selector)
        .ok()
        .flatten()
        .and_then(|e| Reflect::get(&e, &JsValue::from_str("value")).ok())
        .and_then(|v| v.as_string())
        .unwrap_or_default()
}

fn collect_telemetry(doc: &Document, selectors_csv: &str) -> Vec<String> {
    let mut out = Vec::new();
    for sel in selectors_csv
        .split(',')
        .map(str::trim_ascii)
        .filter(|s| !s.is_empty())
    {
        if let Ok(Some(node)) = doc.query_selector(sel) {
            if let Some(txt) = node.text_content() {
                let trimmed = txt.trim_ascii();
                if !trimmed.is_empty() {
                    out.push(trimmed.to_string());
                }
            }
        }
    }
    out
}

enum ActiveBackend {
    WebCodecs(WebCodecsSession),
    Recorder(MediaRecorderSession),
}

struct ExportJob {
    window: Window,
    doc: Document,
    trigger: Element,
    bar: Element,
    src: HtmlCanvasElement,
    offscreen: HtmlCanvasElement,
    ctx: CanvasRenderingContext2d,
    emblem: Path2d,
    title: String,
    slug: String,
    hud_selectors: String,
    duration: CaptureDuration,
    framing: FramingMode,
    sim_bridge: Option<SimBridgeGuard>,
    backend: Option<ActiveBackend>,
    frame_idx: u32,
    next_tick_ms: f64,
}

fn start_export(trigger: &Element, bar: &Element) -> Result<(), &'static str> {
    let window = web_sys::window().ok_or("no window")?;
    let doc = window.document().ok_or("no document")?;

    let canvas_sel = bar
        .get_attribute("data-mp4-canvas")
        .unwrap_or_else(|| "canvas".to_string());
    let src = doc
        .query_selector(&canvas_sel)
        .ok()
        .flatten()
        .and_then(|e| e.dyn_into::<HtmlCanvasElement>().ok())
        .ok_or("source canvas not found")?;

    let hud_selectors = bar
        .get_attribute("data-mp4-hud-selectors")
        .unwrap_or_default();
    let title = bar
        .get_attribute("data-mp4-title")
        .unwrap_or_else(|| "interactive.paiml.com".to_string());
    let slug = bar
        .get_attribute("data-mp4-slug")
        .unwrap_or_else(|| "interactive-paiml".to_string());
    let duration = CaptureDuration::from_value(&read_select_value(bar, "[data-mp4-duration]"));
    let framing = FramingMode::from_value(&read_select_value(bar, "[data-mp4-framing]"));

    if duration.is_manual() {
        trigger.set_text_content(Some("Stop & Save MP4"));
    } else {
        let _ = Reflect::set(trigger, &JsValue::from_str("disabled"), &JsValue::TRUE);
        trigger.set_text_content(Some("Encoding 1080p..."));
    }

    let offscreen: HtmlCanvasElement = doc
        .create_element("canvas")
        .map_err(|_| "create canvas failed")?
        .dyn_into()
        .map_err(|_| "not canvas")?;
    offscreen.set_width(EXPORT_WIDTH);
    offscreen.set_height(EXPORT_HEIGHT);
    let ctx: CanvasRenderingContext2d = offscreen
        .get_context("2d")
        .map_err(|_| "getContext 2d failed")?
        .ok_or("2d unavailable")?
        .dyn_into()
        .map_err(|_| "not 2d ctx")?;
    let emblem =
        Path2d::new_with_path_string(BRAIN_EMBLEM_PATH).map_err(|_| "Path2d parse failed")?;

    let sim_bridge = SimBridgeGuard::try_engage(&window);
    let start_ms = now_ms(&window);
    let job = Rc::new(RefCell::new(ExportJob {
        window,
        doc,
        trigger: trigger.clone(),
        bar: bar.clone(),
        src,
        offscreen,
        ctx,
        emblem,
        title,
        slug,
        hud_selectors,
        duration,
        framing,
        sim_bridge,
        backend: None,
        frame_idx: 0,
        next_tick_ms: start_ms,
    }));

    probe_webcodecs_config(move |maybe_cfg: Option<Object>| {
        let init_res = if let Ok(mut j) = job.try_borrow_mut() {
            if let Some(cfg) = maybe_cfg {
                j.backend = Some(ActiveBackend::WebCodecs(WebCodecsSession::new(&cfg)));
                Ok(())
            } else {
                MediaRecorderSession::start_from_canvas(&j.offscreen).map(|rec| {
                    j.backend = Some(ActiveBackend::Recorder(rec));
                })
            }
        } else {
            Err("export busy")
        };
        if let Err(err) = init_res {
            fail_job(&job, err);
        } else {
            schedule_next_tick(&job, 0);
        }
    });
    Ok(())
}

fn schedule_next_tick(job: &Rc<RefCell<ExportJob>>, delay_ms: i32) {
    let win = job.try_borrow().ok().map(|j| j.window.clone());
    let Some(win) = win else {
        return;
    };
    let j_cb = Rc::clone(job);
    let cb = Closure::<dyn FnMut(JsValue)>::new(move |_ts: JsValue| tick_job(&j_cb));
    if delay_ms <= 2 {
        let _ = win.request_animation_frame(cb.as_ref().unchecked_ref());
    } else {
        let _ = win.set_timeout_with_callback_and_timeout_and_arguments_0(
            cb.as_ref().unchecked_ref(),
            delay_ms,
        );
    }
    cb.forget();
}

fn job_payload_bytes(j: &ExportJob) -> usize {
    match j.backend.as_ref() {
        Some(ActiveBackend::WebCodecs(wc)) => wc.payload_bytes(),
        Some(ActiveBackend::Recorder(rec)) => rec.payload_bytes(),
        None => 0,
    }
}

fn job_should_finish(j: &ExportJob) -> bool {
    let stop_req = j.bar.get_attribute("data-mp4-state").as_deref() == Some("stopping");
    cap_reached(j.duration, j.frame_idx, job_payload_bytes(j))
        || (j.duration.is_manual() && stop_req && j.frame_idx > 0)
}

fn wait_for_dequeue_if_full(job: &Rc<RefCell<ExportJob>>, j: &ExportJob) -> bool {
    let Some(ActiveBackend::WebCodecs(ref wc)) = j.backend else {
        return false;
    };
    if !wc.queue_full() {
        return false;
    }
    let j_res = Rc::clone(job);
    wc.on_dequeue_once(move |_ev: JsValue| {
        if let Ok(inner) = j_res.try_borrow() {
            if let Some(ActiveBackend::WebCodecs(ref w)) = inner.backend {
                w.clear_dequeue();
            }
        }
        schedule_next_tick(&j_res, 0);
    });
    true
}

fn step_and_encode_frame(j: &mut ExportJob) -> Result<i32, &'static str> {
    if let Some(ref bridge) = j.sim_bridge {
        bridge.step_and_render(1.0 / f64::from(EXPORT_FPS));
    }
    compose_frame(
        &j.ctx,
        &j.src,
        &j.doc,
        &j.title,
        &j.hud_selectors,
        j.framing,
        &j.emblem,
    );
    let is_wc = matches!(j.backend, Some(ActiveBackend::WebCodecs(_)));
    if let Some(ActiveBackend::WebCodecs(ref wc)) = j.backend {
        wc.encode_canvas(&j.offscreen, j.frame_idx)?;
    }
    j.frame_idx += 1;
    if j.frame_idx == 1 || j.frame_idx.is_multiple_of(5) {
        let tag = if is_wc { "1080p MP4" } else { "1080p Video" };
        set_output(&j.bar, &format_progress(j.duration, j.frame_idx, tag));
    }
    if j.sim_bridge.is_some() && is_wc {
        return Ok(0);
    }
    j.next_tick_ms += 1000.0 / f64::from(EXPORT_FPS);
    Ok((j.next_tick_ms - now_ms(&j.window)).round().max(0.0) as i32)
}

enum TickAction {
    WaitDequeue,
    Finish,
    Fail(&'static str),
    Next(i32),
}

fn compute_tick_action(job: &Rc<RefCell<ExportJob>>, j: &mut ExportJob) -> TickAction {
    if job_should_finish(j) {
        return TickAction::Finish;
    }
    if wait_for_dequeue_if_full(job, j) {
        return TickAction::WaitDequeue;
    }
    match step_and_encode_frame(j) {
        Ok(delay) => TickAction::Next(delay),
        Err(e) => TickAction::Fail(e),
    }
}

fn tick_job(job: &Rc<RefCell<ExportJob>>) {
    let Ok(mut j) = job.try_borrow_mut() else {
        return;
    };
    let action = compute_tick_action(job, &mut j);
    drop(j);
    match action {
        TickAction::WaitDequeue => {}
        TickAction::Fail(e) => fail_job(job, e),
        TickAction::Finish => finish_job(job),
        TickAction::Next(delay) => schedule_next_tick(job, delay),
    }
}

fn deliver_download_result(j: &ExportJob, res: Result<(JsBlob, &'static str), &'static str>) {
    let _ = j.bar.remove_attribute("data-mp4-state");
    match res {
        Ok((blob, ext)) => {
            let filename = export_filename(&j.slug, ext);
            let kb = (blob.size() / 1024.0).round() as u64;
            if let Err(e) = trigger_download(&j.doc, &blob, &filename) {
                set_err_output(&j.bar, e);
            } else {
                let mut msg = String::from("Saved ");
                msg.push_str(&filename);
                msg.push_str(" (");
                push_u64(&mut msg, kb);
                msg.push_str(" KB)");
                set_output(&j.bar, &msg);
            }
        }
        Err(e) => set_err_output(&j.bar, e),
    }
    reset_button(&j.trigger);
}

fn finish_job(job: &Rc<RefCell<ExportJob>>) {
    let backend = job.try_borrow_mut().ok().and_then(|mut j| {
        j.sim_bridge = None;
        set_output(&j.bar, "Finalizing fast-start MP4...");
        j.backend.take()
    });
    let j_done = Rc::clone(job);
    let on_done = move |res: Result<(JsBlob, &'static str), &'static str>| {
        if let Ok(j) = j_done.try_borrow() {
            deliver_download_result(&j, res);
        }
    };
    match backend {
        Some(ActiveBackend::WebCodecs(wc)) => wc.finish(on_done),
        Some(ActiveBackend::Recorder(rec)) => rec.finish(on_done),
        None => fail_job(job, "encoder backend missing"),
    }
}

fn fail_job(job: &Rc<RefCell<ExportJob>>, err: &'static str) {
    if let Ok(mut j) = job.try_borrow_mut() {
        j.sim_bridge = None;
        j.backend = None;
        let _ = j.bar.remove_attribute("data-mp4-state");
        set_err_output(&j.bar, err);
        reset_button(&j.trigger);
    }
}

fn compose_frame(
    ctx: &CanvasRenderingContext2d,
    src: &HtmlCanvasElement,
    doc: &Document,
    title: &str,
    hud_selectors: &str,
    framing: FramingMode,
    emblem: &Path2d,
) {
    let wf = f64::from(EXPORT_WIDTH);
    let hf = f64::from(EXPORT_HEIGHT);
    ctx.set_fill_style_str(BG_GROUND_HEX);
    ctx.fill_rect(0.0, 0.0, wf, hf);

    let dst = fit_stage_rect(src.width(), src.height(), framing);
    let _ = ctx.draw_image_with_html_canvas_element_and_dw_and_dh(src, dst.x, dst.y, dst.w, dst.h);

    ctx.set_font("700 18px \"JetBrains Mono\", ui-monospace, monospace");
    let wordmark_w = measure_text_width(ctx, WATERMARK_WORDMARK, 210.0);
    let wm = watermark_layout(EXPORT_WIDTH, EXPORT_HEIGHT, wordmark_w);

    if framing == FramingMode::HudWatermark {
        let strip_y = f64::from(HUD_STAGE_HEIGHT);
        ctx.set_fill_style_str(HUD_BG_HEX);
        ctx.fill_rect(0.0, strip_y, wf, f64::from(HUD_STRIP_HEIGHT));
        ctx.set_fill_style_str(BORDER_SUBTLE_HEX);
        ctx.fill_rect(0.0, strip_y, wf, 1.0);

        let telemetry = collect_telemetry(doc, hud_selectors);
        let raw_line = format_hud_line(title, &telemetry);
        ctx.set_font("600 20px \"JetBrains Mono\", ui-monospace, monospace");
        let max_w = hud_max_text_width(EXPORT_WIDTH, wm.pill_w);
        let clipped = clip_hud_text(&raw_line, max_w, |cand| measure_text_width(ctx, cand, 0.0));
        ctx.set_fill_style_str(TEXT_PRIMARY_HEX);
        ctx.set_text_baseline("middle");
        let _ = ctx.fill_text(&clipped, 28.0, strip_y + f64::from(HUD_STRIP_HEIGHT) * 0.5);
    }

    draw_watermark_pill(ctx, &wm, emblem);
}

fn measure_text_width(ctx: &CanvasRenderingContext2d, text: &str, fallback: f64) -> f64 {
    let Ok(f) = get_prop(ctx, "measureText").dyn_into::<Function>() else {
        return fallback;
    };
    f.call1(ctx, &JsValue::from_str(text))
        .ok()
        .and_then(|m| get_prop(&m, "width").as_f64())
        .unwrap_or(fallback)
}

fn draw_watermark_pill(
    ctx: &CanvasRenderingContext2d,
    wm: &crate::watermark::WatermarkLayout,
    emblem: &Path2d,
) {
    ctx.save();
    draw_rounded_rect(ctx, wm.pill_x, wm.pill_y, wm.pill_w, wm.pill_h, PILL_RADIUS);
    ctx.set_fill_style_str(PILL_BG_CSS);
    ctx.fill();
    ctx.set_stroke_style_str(BORDER_SUBTLE_HEX);
    ctx.set_line_width(1.0);
    ctx.stroke();

    ctx.save();
    let _ = ctx.translate(wm.icon_x, wm.icon_y);
    let _ = ctx.scale(wm.icon_scale, wm.icon_scale);
    let _ = ctx.translate(-EMBLEM_MIN_X, -EMBLEM_MIN_Y);
    if let Ok(grad_fn) = get_prop(ctx, "createLinearGradient").dyn_into::<Function>() {
        let args = js_sys::Array::of4(
            &JsValue::from_f64(EMBLEM_GRAD_X1),
            &JsValue::from_f64(EMBLEM_GRAD_Y1),
            &JsValue::from_f64(EMBLEM_GRAD_X2),
            &JsValue::from_f64(EMBLEM_GRAD_Y2),
        );
        if let Ok(grad) = Reflect::apply(&grad_fn, ctx, &args) {
            call_method2(
                &grad,
                "addColorStop",
                &JsValue::from_f64(0.0),
                &JsValue::from_str(EMBLEM_GRAD_START),
            );
            call_method2(
                &grad,
                "addColorStop",
                &JsValue::from_f64(1.0),
                &JsValue::from_str(EMBLEM_GRAD_END),
            );
            let _ = Reflect::set(ctx, &JsValue::from_str("fillStyle"), &grad);
        }
    }
    ctx.fill_with_path_2d_and_winding(emblem, web_sys::CanvasWindingRule::Evenodd);
    ctx.restore();

    ctx.set_font("700 18px \"JetBrains Mono\", ui-monospace, monospace");
    ctx.set_fill_style_str(ACCENT_HEX);
    ctx.set_text_baseline("middle");
    let _ = ctx.fill_text(WATERMARK_WORDMARK, wm.text_x, wm.text_y);
    ctx.restore();
}

fn draw_rounded_rect(ctx: &CanvasRenderingContext2d, rx: f64, ry: f64, rw: f64, rh: f64, rad: f64) {
    ctx.begin_path();
    ctx.move_to(rx + rad, ry);
    ctx.line_to(rx + rw - rad, ry);
    ctx.quadratic_curve_to(rx + rw, ry, rx + rw, ry + rad);
    ctx.line_to(rx + rw, ry + rh - rad);
    ctx.quadratic_curve_to(rx + rw, ry + rh, rx + rw - rad, ry + rh);
    ctx.line_to(rx + rad, ry + rh);
    ctx.quadratic_curve_to(rx, ry + rh, rx, ry + rh - rad);
    ctx.line_to(rx, ry + rad);
    ctx.quadratic_curve_to(rx, ry, rx + rad, ry);
    ctx.close_path();
}

fn trigger_download(doc: &Document, blob: &JsBlob, filename: &str) -> Result<(), &'static str> {
    let url_cls = get_prop(&js_sys::global(), "URL");
    let create_fn = get_prop(&url_cls, "createObjectURL")
        .dyn_into::<Function>()
        .map_err(|_| "URL.createObjectURL missing")?;
    let url = create_fn
        .call1(&url_cls, blob)
        .ok()
        .and_then(|v| v.as_string())
        .ok_or("createObjectURL failed")?;
    let a = doc.create_element("a").map_err(|_| "create <a> failed")?;
    let _ = a.set_attribute("href", &url);
    let _ = a.set_attribute("download", filename);
    let _ = a.set_attribute("hidden", "");
    if let Some(body) = doc.body() {
        let _ = body.append_child(&a);
        call_method0(&a, "click");
        let _ = body.remove_child(&a);
    }
    call_method1(&url_cls, "revokeObjectURL", &JsValue::from_str(&url));
    Ok(())
}

fn now_ms(window: &Window) -> f64 {
    let perf = get_prop(window, "performance");
    get_prop(&perf, "now")
        .dyn_into::<Function>()
        .ok()
        .and_then(|f| f.call0(&perf).ok())
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0)
}
