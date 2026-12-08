//! Browser DOM export controller (`wasm32` only):
//! - Zero `wasm-bindgen-futures`, zero `thread_local!`, zero `Closure::once`
//!   so `mp4_export_web_bg.wasm.gz` stays under the `34,816 B` site gate.
//! - Offscreen `1920x1080` Canvas2D compositor with obsidian `#0a0a0a` ground,
//!   aspect-preserving letterbox/pillarbox stage, clipped HUD telemetry strip, and
//!   mandatory lower-right PAIML brain-emblem watermark pill.
//! - Automatic `window.__paimlSim` deterministic 1080p frame-step synergy when
//!   available, falling back cleanly to universal 30 Hz `drawImage` on all canvases.

use std::cell::RefCell;
use std::rc::Rc;

use js_sys::{Array, Function, Object, Reflect};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, Document, Element, HtmlCanvasElement, Path2d, Window};

use crate::cadence::{
    cap_reached, format_progress_telemetry, progress_percent, push_u64, BackpressureGate,
    CaptureDuration, EXPORT_FPS, MAX_IN_FLIGHT,
};
use crate::encoder::{
    get_prop, has_global, new_video_frame, probe_webcodecs_config, set_prop, JsBlob,
    MediaRecorderSession, WebCodecsSession,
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

/// Entry point invoked by the lazy `mp4_export_boot.js` listener on
/// `[data-mp4-export-trigger]` or `[data-mp4-cancel]` click.
#[wasm_bindgen]
pub fn mp4_export_trigger(clicked: &Element, worker_url: Option<String>) {
    let Ok(Some(bar)) = clicked.closest("[data-mp4-export-bar]") else {
        return;
    };
    // Cancel is the running job's own `onclick`, wired in `start_export`.
    if clicked.has_attribute("data-mp4-cancel") {
        return;
    }
    match bar.get_attribute("data-mp4-state").as_deref() {
        Some("running") => {
            let _ = bar.set_attribute("data-mp4-state", "stopping");
            return;
        }
        Some("stopping") => return,
        _ => {}
    }
    let _ = bar.set_attribute("data-mp4-state", "running");
    if let Err(err) = start_export(clicked, &bar, worker_url) {
        let _ = bar.remove_attribute("data-mp4-state");
        hide_progress_ui(&bar);
        set_err_output(&bar, err);
        reset_button(clicked);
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

fn update_progress_bar(bar: &Element, pct: Option<u32>) {
    if let Ok(Some(prog)) = bar.query_selector("progress[data-mp4-progress]") {
        let _ = prog.remove_attribute("hidden");
        match pct {
            Some(p) => {
                let mut s = String::with_capacity(4);
                push_u64(&mut s, u64::from(p.min(100)));
                let _ = prog.set_attribute("value", &s);
            }
            None => {
                let _ = prog.remove_attribute("value");
            }
        }
    }
}

fn show_cancel_button(bar: &Element) {
    if let Ok(Some(btn)) = bar.query_selector("[data-mp4-cancel]") {
        let _ = btn.remove_attribute("hidden");
    }
}

fn set_cancel_handler(bar: &Element, handler: &JsValue) {
    if let Ok(Some(btn)) = bar.query_selector("[data-mp4-cancel]") {
        let _ = Reflect::set(&btn, &JsValue::from_str("onclick"), handler);
    }
}

fn hide_progress_ui(bar: &Element) {
    if let Ok(Some(prog)) = bar.query_selector("progress[data-mp4-progress]") {
        let _ = prog.set_attribute("hidden", "");
        let _ = prog.set_attribute("value", "0");
    }
    if let Ok(Some(btn)) = bar.query_selector("[data-mp4-cancel]") {
        let _ = btn.set_attribute("hidden", "");
    }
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

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_name = Worker)]
    type JsWorker;

    #[wasm_bindgen(catch, constructor, js_class = Worker)]
    fn new_worker(url: &str, opts: &Object) -> Result<JsWorker, JsValue>;

    #[wasm_bindgen(method, js_name = postMessage)]
    fn post_message(this: &JsWorker, msg: &JsValue);

    #[wasm_bindgen(method, js_name = postMessage)]
    fn post_message_transfer(this: &JsWorker, msg: &JsValue, transfer: &Array);

    #[wasm_bindgen(method)]
    fn terminate(this: &JsWorker);
}

struct WorkerSession {
    worker: JsWorker,
    in_flight: u32,
    payload_bytes: usize,
    waiting_resume: bool,
    finishing: bool,
    _on_msg: Closure<dyn FnMut(JsValue)>,
    _on_err: Closure<dyn FnMut(JsValue)>,
}

impl WorkerSession {
    fn send_cmd(&self, cmd: &str) {
        let obj = Object::new();
        set_prop(&obj, "cmd", &JsValue::from_str(cmd));
        self.worker.post_message(&obj);
    }

    fn send_canvas_frame(&mut self, canvas: &HtmlCanvasElement, frame_idx: u32) {
        let frame = new_video_frame(canvas, frame_idx);
        let msg = Object::new();
        set_prop(&msg, "cmd", &JsValue::from_str("frame"));
        set_prop(&msg, "frame", frame.as_ref());
        set_prop(&msg, "idx", &JsValue::from_f64(f64::from(frame_idx)));
        let transfer = Array::of1(frame.as_ref());
        self.worker.post_message_transfer(&msg, &transfer);
        self.in_flight = self.in_flight.saturating_add(1);
    }
}

enum ActiveBackend {
    Worker(WorkerSession),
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
    start_ms: f64,
    next_tick_ms: f64,
    /// Next tick held while the main-thread encoder queue is full.
    gate: BackpressureGate,
    /// Set by `end_job`; every late callback must then do nothing.
    over: bool,
    on_cancel: Option<Closure<dyn FnMut(JsValue)>>,
}

fn start_export(
    trigger: &Element,
    bar: &Element,
    worker_url: Option<String>,
) -> Result<(), &'static str> {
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
    update_progress_bar(bar, progress_percent(duration, 0));
    show_cancel_button(bar);
    set_output(bar, "Initializing 1080p encoder...");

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
        start_ms,
        next_tick_ms: start_ms,
        gate: BackpressureGate::default(),
        over: false,
        on_cancel: None,
    }));

    // Cancel acts at once: a stalled worker or encoder may never call back.
    let j_cancel = Rc::clone(&job);
    let on_cancel = Closure::<dyn FnMut(JsValue)>::new(move |_ev: JsValue| cancel_job(&j_cancel));
    set_cancel_handler(bar, on_cancel.as_ref());
    if let Ok(mut j) = job.try_borrow_mut() {
        j.on_cancel = Some(on_cancel);
    }

    if let Some(url) = worker_url.filter(|u| !u.is_empty()) {
        if has_global("Worker") && has_global("VideoFrame") {
            start_worker_backend(job, &url);
            return Ok(());
        }
    }
    start_main_thread_backend(job);
    Ok(())
}

fn is_over(job: &Rc<RefCell<ExportJob>>) -> bool {
    job.try_borrow().is_ok_and(|j| j.over)
}

fn new_main_thread_session(job: &Rc<RefCell<ExportJob>>, cfg: &Object) -> WebCodecsSession {
    let j_err = Rc::clone(job);
    let mut wc = WebCodecsSession::new(cfg, move || fail_job(&j_err, "VideoEncoder error"));
    let j_res = Rc::clone(job);
    wc.listen_dequeue(move |_ev: JsValue| on_main_dequeue(&j_res));
    wc
}

fn on_main_dequeue(job: &Rc<RefCell<ExportJob>>) {
    let resume = job.try_borrow_mut().is_ok_and(|mut j| {
        let j = &mut *j;
        match j.backend {
            Some(ActiveBackend::WebCodecs(ref wc)) => j.gate.release(wc.queue_size()) > 0,
            _ => false,
        }
    });
    if resume {
        schedule_next_tick(job, 0);
    }
}

fn start_main_thread_backend(job: Rc<RefCell<ExportJob>>) {
    probe_webcodecs_config(move |maybe_cfg: Option<Object>| {
        if is_over(&job) {
            return;
        }
        let session = maybe_cfg.map(|cfg| new_main_thread_session(&job, &cfg));
        let init_res = if let Ok(mut j) = job.try_borrow_mut() {
            if let Some(wc) = session {
                j.backend = Some(ActiveBackend::WebCodecs(wc));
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
}

fn start_worker_backend(job: Rc<RefCell<ExportJob>>, worker_url: &str) {
    let opts = Object::new();
    set_prop(&opts, "type", &JsValue::from_str("module"));
    let Ok(worker) = JsWorker::new_worker(worker_url, &opts) else {
        start_main_thread_backend(job);
        return;
    };

    let j_msg = Rc::clone(&job);
    let on_msg =
        Closure::new(move |ev: JsValue| handle_worker_event(&j_msg, &get_prop(&ev, "data")));
    let j_err = Rc::clone(&job);
    let on_err = Closure::new(move |_ev: JsValue| {
        let should_fallback = j_err.try_borrow_mut().is_ok_and(|mut j| {
            let not_started = j.frame_idx == 0;
            if let Some(ActiveBackend::Worker(ws)) = j.backend.take() {
                ws.worker.terminate();
            }
            not_started
        });
        if should_fallback {
            start_main_thread_backend(Rc::clone(&j_err));
        } else {
            fail_job(&j_err, "worker encoder error");
        }
    });

    let _ = Reflect::set(&worker, &JsValue::from_str("onmessage"), on_msg.as_ref());
    let _ = Reflect::set(&worker, &JsValue::from_str("onerror"), on_err.as_ref());
    let session = WorkerSession {
        worker,
        in_flight: 0,
        payload_bytes: 0,
        waiting_resume: false,
        finishing: false,
        _on_msg: on_msg,
        _on_err: on_err,
    };
    session.send_cmd("init");
    if let Ok(mut j) = job.try_borrow_mut() {
        j.backend = Some(ActiveBackend::Worker(session));
    }
}

fn terminate_worker_backend(job: &Rc<RefCell<ExportJob>>) {
    if let Ok(mut j) = job.try_borrow_mut() {
        if let Some(ActiveBackend::Worker(ws)) = j.backend.take() {
            ws.worker.terminate();
        }
    }
}

fn on_worker_ready(job: &Rc<RefCell<ExportJob>>, ok: bool) {
    if ok {
        schedule_next_tick(job, 0);
    } else {
        terminate_worker_backend(job);
        start_main_thread_backend(Rc::clone(job));
    }
}

fn on_worker_ack(job: &Rc<RefCell<ExportJob>>, bytes: usize) {
    let resume = job.try_borrow_mut().is_ok_and(|mut j| {
        let Some(ActiveBackend::Worker(ref mut ws)) = j.backend else {
            return false;
        };
        ws.in_flight = ws.in_flight.saturating_sub(1);
        ws.payload_bytes = bytes;
        let ready = ws.waiting_resume && ws.in_flight < MAX_IN_FLIGHT && !ws.finishing;
        if ready {
            ws.waiting_resume = false;
        }
        ready
    });
    if resume {
        schedule_next_tick(job, 0);
    }
}

fn on_worker_done(job: &Rc<RefCell<ExportJob>>, data: &JsValue) {
    let blob: JsBlob = get_prop(data, "blob").unchecked_into();
    let ext_str = get_prop(data, "ext").as_string().unwrap_or_default();
    let ext: &'static str = if ext_str == "webm" { "webm" } else { "mp4" };
    if let Ok(mut j) = job.try_borrow_mut() {
        deliver_download_result(&mut j, Ok((blob, ext)));
    }
}

fn handle_worker_event(job: &Rc<RefCell<ExportJob>>, data: &JsValue) {
    match get_prop(data, "kind").as_string().as_deref() {
        Some("ready") => on_worker_ready(job, get_prop(data, "ok").as_bool().unwrap_or(false)),
        Some("ack") => on_worker_ack(
            job,
            get_prop(data, "bytes").as_f64().unwrap_or(0.0) as usize,
        ),
        Some("done") => on_worker_done(job, data),
        Some("err") => fail_job(job, "worker encoder failed"),
        _ => {}
    }
}

fn schedule_next_tick(job: &Rc<RefCell<ExportJob>>, delay_ms: i32) {
    let win = job.try_borrow().ok().map(|j| j.window.clone());
    let Some(win) = win else {
        return;
    };
    let j_cb = Rc::clone(job);
    let cb = Closure::<dyn FnMut(JsValue)>::new(move |_ts: JsValue| tick_job(&j_cb));
    if delay_ms < 0 {
        let _ = win
            .set_timeout_with_callback_and_timeout_and_arguments_0(cb.as_ref().unchecked_ref(), 0);
    } else if delay_ms <= 2 {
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
        Some(ActiveBackend::Worker(ws)) => ws.payload_bytes,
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

fn wait_for_backpressure(j: &mut ExportJob) -> bool {
    match j.backend.as_mut() {
        Some(ActiveBackend::Worker(ws)) => {
            if ws.in_flight >= MAX_IN_FLIGHT {
                ws.waiting_resume = true;
                return true;
            }
            false
        }
        Some(ActiveBackend::WebCodecs(wc)) => {
            if !wc.queue_full() {
                return false;
            }
            j.gate.hold();
            true
        }
        _ => false,
    }
}

/// Refresh the bar and telemetry on the first, every fifth and the last frame.
fn report_progress(j: &ExportJob, mode_tag: &str) {
    if j.frame_idx != 1 && !j.frame_idx.is_multiple_of(5) && !job_should_finish(j) {
        return;
    }
    update_progress_bar(&j.bar, progress_percent(j.duration, j.frame_idx));
    let elapsed = (now_ms(&j.window) - j.start_ms).max(0.0) as u64;
    let bytes = job_payload_bytes(j);
    set_output(
        &j.bar,
        &format_progress_telemetry(j.duration, j.frame_idx, elapsed, bytes, mode_tag),
    );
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
    let mode_tag = match j.backend.as_mut() {
        Some(ActiveBackend::Worker(ws)) => {
            ws.send_canvas_frame(&j.offscreen, j.frame_idx);
            "1080p MP4 (Worker)"
        }
        Some(ActiveBackend::WebCodecs(wc)) => {
            wc.encode_canvas(&j.offscreen, j.frame_idx)?;
            "1080p MP4"
        }
        Some(ActiveBackend::Recorder(_)) => "1080p Video",
        None => return Err("encoder backend missing"),
    };
    let fast_capable = matches!(
        j.backend,
        Some(ActiveBackend::Worker(_) | ActiveBackend::WebCodecs(_))
    );
    j.frame_idx += 1;
    report_progress(j, mode_tag);
    if j.sim_bridge.is_some() && fast_capable {
        return Ok(-1);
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

fn compute_tick_action(j: &mut ExportJob) -> TickAction {
    if job_should_finish(j) {
        return TickAction::Finish;
    }
    if wait_for_backpressure(j) {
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
    if j.over {
        return;
    }
    let action = compute_tick_action(&mut j);
    drop(j);
    match action {
        TickAction::WaitDequeue => {}
        TickAction::Fail(e) => fail_job(job, e),
        TickAction::Finish => finish_job(job),
        TickAction::Next(delay) => schedule_next_tick(job, delay),
    }
}

/// The one teardown for cancel, failure and success: release the encoder (a worker
/// is terminated) and reset the controls. `false` if the job had already ended, so a
/// late callback can neither download nor overwrite the status.
fn end_job(j: &mut ExportJob) -> bool {
    if std::mem::replace(&mut j.over, true) {
        return false;
    }
    j.sim_bridge = None;
    match j.backend.take() {
        Some(ActiveBackend::Worker(ws)) => ws.worker.terminate(),
        Some(ActiveBackend::WebCodecs(wc)) => wc.abort(),
        Some(ActiveBackend::Recorder(rec)) => rec.abort(),
        None => {}
    }
    let _ = j.bar.remove_attribute("data-mp4-state");
    hide_progress_ui(&j.bar);
    set_cancel_handler(&j.bar, &JsValue::NULL);
    j.on_cancel = None;
    reset_button(&j.trigger);
    true
}

fn cancel_job(job: &Rc<RefCell<ExportJob>>) {
    if let Ok(mut j) = job.try_borrow_mut() {
        if end_job(&mut j) {
            set_output(&j.bar, "Export cancelled");
        }
    }
}

fn deliver_download_result(j: &mut ExportJob, res: Result<(JsBlob, &'static str), &'static str>) {
    if !end_job(j) {
        return;
    }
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
}

/// Show the finalizing state and ask a worker to mux. `false` when the encoder
/// lives on this thread and the caller must finish it.
fn begin_finalize(j: &mut ExportJob) -> bool {
    j.sim_bridge = None;
    update_progress_bar(&j.bar, None);
    set_output(&j.bar, "Finalizing fast-start MP4...");
    let Some(ActiveBackend::Worker(ref mut ws)) = j.backend else {
        return false;
    };
    ws.finishing = true;
    ws.send_cmd("finish");
    true
}

fn finish_job(job: &Rc<RefCell<ExportJob>>) {
    if job
        .try_borrow_mut()
        .is_ok_and(|mut j| begin_finalize(&mut j))
    {
        return;
    }
    let backend = job.try_borrow_mut().ok().and_then(|mut j| j.backend.take());
    let j_done = Rc::clone(job);
    let on_done = move |res: Result<(JsBlob, &'static str), &'static str>| {
        if let Ok(mut j) = j_done.try_borrow_mut() {
            deliver_download_result(&mut j, res);
        }
    };
    match backend {
        Some(ActiveBackend::WebCodecs(wc)) => wc.finish(on_done),
        Some(ActiveBackend::Recorder(rec)) => rec.finish(on_done),
        Some(ActiveBackend::Worker(_)) | None => fail_job(job, "encoder backend missing"),
    }
}

fn fail_job(job: &Rc<RefCell<ExportJob>>, err: &'static str) {
    if let Ok(mut j) = job.try_borrow_mut() {
        if end_job(&mut j) {
            set_err_output(&j.bar, err);
        }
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
