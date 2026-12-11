//! Browser DOM export controller (`wasm32` only) for `VIDEO-EXPORT-002`.
//!
//! - Zero `wasm-bindgen-futures`, zero `thread_local!`, zero `format!` so
//!   `mp4_export_web_bg.wasm.gz` stays comfortably under the `34,816 B` site gate.
//! - Multi-tier negotiation (`720p30` default, `1440p60`/`4K60` opt-in, `1080p60`
//!   automatic fallback to `720p30`) synchronized cleanly between main thread and Dedicated Worker.
//! - Non-occluding perimeter bands (`T` optional top math/contract band and `B` bottom
//!   dynamic telemetry + deep-link page URL / code link pills) around aspect-preserving stage.

use std::cell::RefCell;
use std::rc::Rc;

use js_sys::{Array, Function, Object};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, Document, Element, HtmlCanvasElement, Path2d, Window};

use crate::cadence::{
    cap_reached_for, format_progress_telemetry_for, offered_tier, offered_tiers,
    progress_percent_for, push_u64, replace_guard, worker_retry_tier, BackpressureGate,
    CaptureDuration, ExportTier, MAX_IN_FLIGHT,
};
use crate::encoder::{
    get_prop, has_global, new_video_frame, probe_webcodecs_tier, set_f64, set_prop, set_str,
    JsBlob, MediaRecorderSession, WebCodecsSession,
};
use crate::framing::{
    burn_mask_for_preset, clip_hud_text, codec_size_ok, export_filename_for, fit_stage_rect_in,
    format_hud_line, frame_bands, sanitize_burn_text, shows_telemetry, src_scale_tag,
    telemetry_status, visible_top_items, BandGeometry, FramingMode, ACCENT_HEX, BG_GROUND_HEX,
    BORDER_SUBTLE_HEX, BURN_CODE, BURN_CONTROLS, BURN_DYNAMIC, BURN_URL, HUD_BG_HEX,
    TEXT_PRIMARY_HEX, TEXT_SECONDARY_HEX,
};
use crate::watermark::{
    hud_max_text_width_scaled, resolve_watermark_label, watermark_layout_scaled, WatermarkLayout,
    BRAIN_EMBLEM_PATH, EMBLEM_GRAD_END, EMBLEM_GRAD_START, EMBLEM_GRAD_X1, EMBLEM_GRAD_X2,
    EMBLEM_GRAD_Y1, EMBLEM_GRAD_Y2, EMBLEM_MIN_X, EMBLEM_MIN_Y, PILL_BG_CSS,
};

/// Entry point invoked by the lazy `mp4_export_boot.js` listeners: a click on
/// `[data-mp4-export-trigger]` or `[data-mp4-cancel]`, or a `change` of the Preset
/// (`[data-mp4-preset]`) or Quality (`[data-mp4-resolution]`) menu.
#[wasm_bindgen]
pub fn mp4_export_trigger(clicked: &Element, worker_url: Option<String>) {
    let Ok(Some(bar)) = clicked.closest("[data-mp4-export-bar]") else {
        return;
    };
    sync_offered_tiers(&bar);
    if handle_menu_or_cancel(clicked, &bar) || !claim_idle_bar(&bar) {
        return;
    }
    if let Err(err) = start_export(clicked, &bar, worker_url) {
        let _ = bar.remove_attribute("data-mp4-state");
        set_progress(&bar, false, None);
        set_err_output(&bar, err);
        reset_button(&bar, clicked);
    }
}

/// Preset and Quality changes, and the Cancel button (handled by the worker path); true when consumed.
fn handle_menu_or_cancel(clicked: &Element, bar: &Element) -> bool {
    if clicked.has_attribute("data-mp4-preset") {
        sync_preset(bar);
    } else if clicked.has_attribute("data-mp4-resolution") {
        relabel_idle_button(bar);
    } else {
        return clicked.has_attribute("data-mp4-cancel");
    }
    true
}

/// A click on a running bar asks it to stop; on an idle bar it marks it running.
/// True only when the caller should start an export.
fn claim_idle_bar(bar: &Element) -> bool {
    let next = match bar.get_attribute("data-mp4-state").as_deref() {
        Some("running") => "stopping",
        Some("stopping") => return false,
        _ => "running",
    };
    let _ = bar.set_attribute("data-mp4-state", next);
    next == "running"
}

fn qs(bar: &Element, sel: &str) -> Option<Element> {
    bar.query_selector(sel).ok().flatten()
}

fn set_output(bar: &Element, msg: &str) {
    if let Some(out) = qs(bar, "output[data-mp4-output]") {
        out.set_text_content(Some(msg));
    }
}

fn join2(a: &str, b: &str) -> String {
    let mut s = String::with_capacity(a.len() + b.len());
    s.push_str(a);
    s.push_str(b);
    s
}

fn set_err_output(bar: &Element, err: &str) {
    set_output(bar, &join2("Export failed: ", err));
}

fn set_progress_value(prog: &Element, pct: Option<u32>) {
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

fn set_progress(bar: &Element, visible: bool, pct: Option<u32>) {
    if let Some(prog) = qs(bar, "progress[data-mp4-progress]") {
        if visible {
            let _ = prog.remove_attribute("hidden");
            set_progress_value(&prog, pct);
        } else {
            let _ = prog.set_attribute("hidden", "");
            let _ = prog.set_attribute("value", "0");
        }
    }
    if let Some(btn) = qs(bar, "[data-mp4-cancel]") {
        let _ = if visible {
            btn.remove_attribute("hidden")
        } else {
            btn.set_attribute("hidden", "")
        };
    }
}

fn fill_rect_col(ctx: &CanvasRenderingContext2d, col: &str, x: f64, y: f64, w: f64, h: f64) {
    ctx.set_fill_style_str(col);
    ctx.fill_rect(x, y, w, h);
}

fn set_cancel_handler(bar: &Element, handler: &JsValue) {
    if let Some(btn) = qs(bar, "[data-mp4-cancel]") {
        set_prop(&btn, "onclick", handler);
    }
}

/// A Quality change relabels the idle button at once; a running export keeps its own label.
fn relabel_idle_button(bar: &Element) {
    if bar.has_attribute("data-mp4-state") {
        return;
    }
    if let Some(trigger) = qs(bar, "[data-mp4-export-trigger]") {
        reset_button(bar, &trigger);
    }
}

/// Restore the idle button, labelled with the tier currently selected in the Quality menu.
fn reset_button(bar: &Element, trigger: &Element) {
    let tier = selected_tier(bar);
    set_prop(trigger, "disabled", &JsValue::FALSE);
    trigger.set_text_content(Some(&tier.download_label()));
}

/// The Quality menu's tier, clamped to what the on-page source can fill (T4w, #352).
fn selected_tier(bar: &Element) -> ExportTier {
    let requested = ExportTier::from_value(&read_select_value(bar, "[data-mp4-resolution]"));
    offered_tier(source_height(bar), requested)
}

/// Height of the source canvas named by `data-mp4-canvas` (0 when the canvas is absent).
fn source_height(bar: &Element) -> u32 {
    let sel = attr_or(bar, "data-mp4-canvas", "canvas");
    bar.owner_document()
        .and_then(|doc| doc.query_selector(&sel).ok().flatten())
        .and_then(|e| e.dyn_into::<HtmlCanvasElement>().ok())
        .map_or(0, |c| c.height())
}

/// Enable each Quality option the source can fill and disable the rest (`offered_tiers`).
fn sync_offered_tiers(bar: &Element) {
    let src_h = source_height(bar);
    for (tier, offered) in offered_tiers(src_h) {
        set_option_offered(bar, tier, offered);
    }
}

/// Enable or disable the Quality `<option>` for `tier` to match `offered`.
fn set_option_offered(bar: &Element, tier: ExportTier, offered: bool) {
    let sel = join2("[data-mp4-resolution] option[value=\"", tier.tag());
    if let Some(opt) = qs(bar, &join2(&sel, "\"]")) {
        let _ = if offered {
            opt.remove_attribute("disabled")
        } else {
            opt.set_attribute("disabled", "")
        };
    }
}

struct SimBridgeGuard {
    bridge: JsValue,
    active: bool,
}

impl SimBridgeGuard {
    fn try_engage(window: &Window, w: u32, h: u32) -> Option<Self> {
        let bridge = get_prop(window, "__paimlSim");
        if !bridge.is_object() {
            return None;
        }
        let has_all = get_prop(&bridge, "setManualStep").is_function()
            && get_prop(&bridge, "setSize").is_function()
            && get_prop(&bridge, "step").is_function()
            && get_prop(&bridge, "render").is_function();
        if !has_all {
            return None;
        }
        call_method(
            &bridge,
            "setManualStep",
            &JsValue::TRUE,
            &JsValue::UNDEFINED,
        );
        call_method(
            &bridge,
            "setSize",
            &JsValue::from_f64(f64::from(w)),
            &JsValue::from_f64(f64::from(h)),
        );
        Some(Self {
            bridge,
            active: true,
        })
    }

    fn step_and_render(&self, dt_sec: f64) {
        if self.active {
            call_method(
                &self.bridge,
                "step",
                &JsValue::from_f64(dt_sec),
                &JsValue::UNDEFINED,
            );
            call_method(
                &self.bridge,
                "render",
                &JsValue::UNDEFINED,
                &JsValue::UNDEFINED,
            );
        }
    }
}

impl Drop for SimBridgeGuard {
    fn drop(&mut self) {
        if self.active {
            call_method(
                &self.bridge,
                "setSize",
                &JsValue::from_f64(0.0),
                &JsValue::from_f64(0.0),
            );
            call_method(
                &self.bridge,
                "setManualStep",
                &JsValue::FALSE,
                &JsValue::UNDEFINED,
            );
            self.active = false;
        }
    }
}

fn call_method(obj: &JsValue, name: &str, a0: &JsValue, a1: &JsValue) {
    if let Some(func) = get_prop(obj, name).dyn_ref::<Function>() {
        let _ = func.call2(obj, a0, a1);
    }
}

fn read_select_value(bar: &Element, selector: &str) -> String {
    qs(bar, selector)
        .and_then(|e| get_prop(&e, "value").as_string())
        .unwrap_or_default()
}

/// Check or uncheck the five burn-in boxes to match `mask` (the table is `BURN_CONTROLS`).
fn apply_burn_mask(bar: &Element, mask: u8) {
    for (sel, bit) in BURN_CONTROLS {
        if let Some(el) = qs(bar, sel) {
            set_prop(&el, "checked", &JsValue::from_bool((mask & bit) != 0));
        }
    }
}

/// Tick the boxes of the Preset menu's current choice (`burn_mask_for_preset`). Runs only on a
/// Preset `change`, so boxes edited by hand afterwards are kept and read at export start.
fn sync_preset(bar: &Element) {
    if let Some(mask) = burn_mask_for_preset(&read_select_value(bar, "[data-mp4-preset]")) {
        apply_burn_mask(bar, mask);
    }
}

/// The mask of the ticked burn-in boxes, read at export start. A bar with no boxes (never
/// generated by `mp4_export_bar`) yields mask 0: wordmark only, no overlays.
fn read_burn_mask(bar: &Element) -> u8 {
    let mut mask = 0u8;
    for (sel, bit) in BURN_CONTROLS {
        let checked =
            qs(bar, sel).is_some_and(|el| get_prop(&el, "checked").as_bool().unwrap_or(false));
        if checked {
            mask |= bit;
        }
    }
    mask
}

fn collect_telemetry(doc: &Document, selectors_csv: &str) -> Vec<String> {
    let mut out = Vec::new();
    for sel in selectors_csv.split(',') {
        let sel = sel.trim_ascii();
        if sel.is_empty() {
            continue;
        }
        if let Ok(Some(node)) = doc.query_selector(sel) {
            if let Some(txt) = node.text_content() {
                let clean = sanitize_burn_text(&txt, 80);
                if !clean.is_empty() {
                    out.push(clean);
                }
            }
        }
    }
    out
}

fn clip_ctx(ctx: &CanvasRenderingContext2d, text: &str, max_w: f64) -> String {
    clip_hud_text(text, max_w, |cand| measure_text_width(ctx, cand, 0.0))
}

/// Compact static `(pill_top_font, hud_font)` strings per tier (zero `format!`).
fn fonts_for_tier(tier: ExportTier) -> (&'static str, &'static str) {
    match tier {
        ExportTier::Uhd4k60 => (
            "700 34px \"JetBrains Mono\",monospace",
            "600 38px \"JetBrains Mono\",monospace",
        ),
        ExportTier::Qhd1440p60 => (
            "700 24px \"JetBrains Mono\",monospace",
            "600 26px \"JetBrains Mono\",monospace",
        ),
        ExportTier::Hd1080p60 | ExportTier::Hd720p30 => (
            "700 18px \"JetBrains Mono\",monospace",
            "600 20px \"JetBrains Mono\",monospace",
        ),
    }
}

fn attr(bar: &Element, k: &str) -> String {
    bar.get_attribute(k).unwrap_or_default()
}

fn read_sanitized_attr(bar: &Element, name: &str, max_len: usize) -> String {
    sanitize_burn_text(&attr(bar, name), max_len)
}

/// Pre-clipped static burn-in geometry cached once after tier negotiation (zero 60fps FFI thrash).
/// `raw` clipped to `cap` when `on`, else empty.
fn clip_if(ctx: &CanvasRenderingContext2d, on: bool, raw: &str, cap: f64) -> String {
    if on {
        clip_ctx(ctx, raw, cap)
    } else {
        String::new()
    }
}

/// The compact code-link pill text and its width (both empty/0 when off or blank).
fn code_pill(
    ctx: &CanvasRenderingContext2d,
    raw: &str,
    on: bool,
    w: u32,
    scale: f64,
) -> (String, f64) {
    if !on || raw.is_empty() {
        return (String::new(), 0.0);
    }
    let text = clip_ctx(ctx, raw, (f64::from(w) * 0.24).floor());
    if text.is_empty() {
        return (text, 0.0);
    }
    let pill_w = (measure_text_width(ctx, &text, 140.0 * scale) + (28.0 * scale).round()).ceil();
    (text, pill_w)
}

struct CachedBurnIns {
    bands: BandGeometry,
    wm: WatermarkLayout,
    url_text: String,
    code_text: String,
    code_pill_w: f64,
    math_text: String,
    math_w: f64,
    static_text: String,
    hud_max_w: f64,
    last_raw_hud: String,
    last_clipped_hud: String,
}

impl CachedBurnIns {
    fn build(
        ctx: &CanvasRenderingContext2d,
        bar: &Element,
        tier: ExportTier,
        burn_mask: u8,
    ) -> Self {
        let (w, h) = tier.dims();
        let (pill_font, _) = fonts_for_tier(tier);
        let page_url = bar.get_attribute("data-mp4-url");
        let math_raw = read_sanitized_attr(bar, "data-mp4-math", 96);
        let static_raw = read_sanitized_attr(bar, "data-mp4-static-contract", 96);
        let code_raw = read_sanitized_attr(bar, "data-mp4-code-link", 96);

        let (show_math, show_static) =
            visible_top_items(burn_mask, !math_raw.is_empty(), !static_raw.is_empty());
        let bands = frame_bands(h, show_math || show_static);

        // Pre-clip URL watermark pill (<= 42% of canvas width)
        ctx.set_font(pill_font);
        let raw_url = resolve_watermark_label(page_url.as_deref(), (burn_mask & BURN_URL) != 0);
        let max_url_w = watermark_layout_scaled(w, h, 0.0).max_text_w;
        let url_text = clip_ctx(ctx, &raw_url, max_url_w);
        let url_w = measure_text_width(ctx, &url_text, 180.0 * bands.scale);
        let wm = watermark_layout_scaled(w, h, url_w);

        // Optional compact code-link pill to the left of URL pill
        let (code_text, code_pill_w) =
            code_pill(ctx, &code_raw, (burn_mask & BURN_CODE) != 0, w, bands.scale);
        let gap = (14.0 * bands.scale).round();
        let pills_total = wm.pill_w
            + if code_pill_w > 0.0 {
                code_pill_w + gap
            } else {
                0.0
            };
        let hud_max_w = hud_max_text_width_scaled(w, h, pills_total);

        // Pre-clip top-band Math and Static Contract strings cleanly inside non-occluding top band
        let max_top_w = (f64::from(w) - bands.margin * 2.0).max(200.0);
        let cap = if show_math && show_static {
            (max_top_w - 32.0 * bands.scale) * 0.48
        } else {
            max_top_w
        };
        let math_text = clip_if(ctx, show_math, &math_raw, cap);
        let math_w = if math_text.is_empty() {
            0.0
        } else {
            measure_text_width(ctx, &math_text, 240.0 * bands.scale)
        };
        let static_text = clip_if(ctx, show_static, &static_raw, cap);

        Self {
            bands,
            wm,
            url_text,
            code_text,
            code_pill_w,
            math_text,
            math_w,
            static_text,
            hud_max_w,
            last_raw_hud: String::new(),
            last_clipped_hud: String::new(),
        }
    }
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
    fn send_init(&self, tier: ExportTier) {
        let obj = Object::new();
        set_str(&obj, "cmd", "init");
        set_str(&obj, "tier", tier.tag());
        self.worker.post_message(&obj);
    }

    fn send_cmd(&self, cmd: &str) {
        let obj = Object::new();
        set_str(&obj, "cmd", cmd);
        self.worker.post_message(&obj);
    }

    fn send_canvas_frame(&mut self, canvas: &HtmlCanvasElement, frame_idx: u32, fps: u32) {
        let frame = new_video_frame(canvas, frame_idx, fps);
        let msg = Object::new();
        set_str(&msg, "cmd", "frame");
        set_prop(&msg, "frame", frame.as_ref());
        set_f64(&msg, "idx", f64::from(frame_idx));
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
    burn_mask: u8,
    requested_tier: ExportTier,
    actual_tier: ExportTier,
    cached: Option<CachedBurnIns>,
    sim_bridge: Option<SimBridgeGuard>,
    backend: Option<ActiveBackend>,
    frame_idx: u32,
    start_ms: f64,
    next_tick_ms: f64,
    gate: BackpressureGate,
    over: bool,
    on_cancel: Option<Closure<dyn FnMut(JsValue)>>,
}

impl ExportJob {
    /// Lock canvas size, sim bridge resolution, and cached burn-in layout AFTER tier negotiation!
    fn lock_tier(&mut self, tier: ExportTier) {
        self.actual_tier = tier;
        let (w, h) = tier.dims();
        self.offscreen.set_width(w);
        self.offscreen.set_height(h);
        // Release the old guard BEFORE engaging the new one: its Drop would undo the new setSize.
        replace_guard(&mut self.sim_bridge, || {
            SimBridgeGuard::try_engage(&self.window, w, h)
        });
        self.cached = Some(CachedBurnIns::build(
            &self.ctx,
            &self.bar,
            tier,
            self.burn_mask,
        ));
        let now = now_ms(&self.window);
        self.start_ms = now;
        self.next_tick_ms = now;
        if tier != self.requested_tier {
            set_output(&self.bar, &join2("Fallback: ", tier.tag()));
        }
    }
}

/// `data-mp4-*` attribute `key`, or `default` when absent or empty.
fn attr_or(bar: &Element, key: &str, default: &str) -> String {
    let s = attr(bar, key);
    if s.is_empty() {
        default.to_string()
    } else {
        s
    }
}

/// The idle-to-running look: button label, progress bar and status line.
fn announce_start(trigger: &Element, bar: &Element, duration: CaptureDuration, tier: ExportTier) {
    if duration.is_manual() {
        trigger.set_text_content(Some("Stop & Save MP4"));
    } else {
        set_prop(trigger, "disabled", &JsValue::TRUE);
        trigger.set_text_content(Some(&join2("Encoding ", tier.tag())));
    }
    set_progress(bar, true, progress_percent_for(duration, tier.fps(), 0));
    set_output(bar, &join2("Initializing ", tier.tag()));
}

/// A detached canvas and its 2d context for compositing frames.
fn new_offscreen(
    doc: &Document,
) -> Result<(HtmlCanvasElement, CanvasRenderingContext2d), &'static str> {
    let offscreen: HtmlCanvasElement = doc
        .create_element("canvas")
        .map_err(|_| "canvas failed")?
        .dyn_into()
        .map_err(|_| "not canvas")?;
    let ctx: CanvasRenderingContext2d = offscreen
        .get_context("2d")
        .map_err(|_| "2d ctx failed")?
        .ok_or("no 2d ctx")?
        .dyn_into()
        .map_err(|_| "not 2d ctx")?;
    Ok((offscreen, ctx))
}

fn start_export(
    trigger: &Element,
    bar: &Element,
    worker_url: Option<String>,
) -> Result<(), &'static str> {
    let window = web_sys::window().ok_or("no window")?;
    let doc = window.document().ok_or("no document")?;

    let canvas_sel = attr_or(bar, "data-mp4-canvas", "canvas");
    let src = doc
        .query_selector(&canvas_sel)
        .ok()
        .flatten()
        .and_then(|e| e.dyn_into::<HtmlCanvasElement>().ok())
        .ok_or("canvas not found")?;

    let hud_selectors = attr(bar, "data-mp4-hud-selectors");
    let raw_title = attr(bar, "data-mp4-title");
    let title = sanitize_burn_text(
        if raw_title.is_empty() {
            "interactive.paiml.com"
        } else {
            &raw_title
        },
        80,
    );
    let slug = attr_or(bar, "data-mp4-slug", "interactive-paiml");

    let duration = CaptureDuration::from_value(&read_select_value(bar, "[data-mp4-duration]"));
    let framing = FramingMode::from_value(&read_select_value(bar, "[data-mp4-framing]"));
    let requested_tier = selected_tier(bar);
    let burn_mask = read_burn_mask(bar);

    announce_start(trigger, bar, duration, requested_tier);

    let (offscreen, ctx) = new_offscreen(&doc)?;
    let emblem = Path2d::new_with_path_string(BRAIN_EMBLEM_PATH).map_err(|_| "Path2d failed")?;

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
        burn_mask,
        requested_tier,
        actual_tier: requested_tier,
        cached: None,
        sim_bridge: None,
        backend: None,
        frame_idx: 0,
        start_ms,
        next_tick_ms: start_ms,
        gate: BackpressureGate::default(),
        over: false,
        on_cancel: None,
    }));

    let j_cancel = Rc::clone(&job);
    let on_cancel = Closure::<dyn FnMut(JsValue)>::new(move |_ev: JsValue| cancel_job(&j_cancel));
    set_cancel_handler(bar, on_cancel.as_ref());
    if let Ok(mut j) = job.try_borrow_mut() {
        j.on_cancel = Some(on_cancel);
    }

    if let Some(url) = worker_url.filter(|u| !u.is_empty()) {
        if has_global("Worker") && has_global("VideoFrame") {
            start_worker_backend(job, &url, requested_tier);
            return Ok(());
        }
    }
    start_main_thread_backend(job, requested_tier);
    Ok(())
}

fn is_over(job: &Rc<RefCell<ExportJob>>) -> bool {
    job.try_borrow().is_ok_and(|j| j.over)
}

fn new_main_thread_session(
    job: &Rc<RefCell<ExportJob>>,
    tier: ExportTier,
    cfg: &Object,
) -> WebCodecsSession {
    let j_err = Rc::clone(job);
    let mut wc = WebCodecsSession::new(tier, cfg, move || fail_job(&j_err, "VideoEncoder error"));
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

fn start_main_thread_backend(job: Rc<RefCell<ExportJob>>, requested: ExportTier) {
    probe_webcodecs_tier(requested, move |maybe_res| {
        if is_over(&job) {
            return;
        }
        let init_res = if let Ok(mut j) = job.try_borrow_mut() {
            if let Some((actual_tier, cfg)) = maybe_res {
                j.lock_tier(actual_tier);
                let wc = new_main_thread_session(&job, actual_tier, &cfg);
                j.backend = Some(ActiveBackend::WebCodecs(wc));
                Ok(())
            } else {
                // Safe MediaRecorder fallback locked to 720p30 @ 4 Mbps
                j.lock_tier(ExportTier::Hd720p30);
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

fn start_worker_backend(job: Rc<RefCell<ExportJob>>, worker_url: &str, requested: ExportTier) {
    let opts = Object::new();
    set_str(&opts, "type", "module");
    let Ok(worker) = JsWorker::new_worker(worker_url, &opts) else {
        start_main_thread_backend(job, requested);
        return;
    };

    let j_msg = Rc::clone(&job);
    let on_msg =
        Closure::new(move |ev: JsValue| handle_worker_event(&j_msg, &get_prop(&ev, "data")));
    let j_err = Rc::clone(&job);
    let on_err = Closure::new(move |_ev: JsValue| {
        retry_or_fail_worker(&j_err, false, "worker error");
    });

    set_prop(&worker, "onmessage", on_msg.as_ref());
    set_prop(&worker, "onerror", on_err.as_ref());
    let session = WorkerSession {
        worker,
        in_flight: 0,
        payload_bytes: 0,
        waiting_resume: false,
        finishing: false,
        _on_msg: on_msg,
        _on_err: on_err,
    };
    session.send_init(requested);
    if let Ok(mut j) = job.try_borrow_mut() {
        j.backend = Some(ActiveBackend::Worker(session));
    }
}

fn on_worker_ready(job: &Rc<RefCell<ExportJob>>, ok: bool, tier_str: Option<&str>) {
    if ok {
        let actual = tier_str.map_or(ExportTier::Qhd1440p60, ExportTier::from_value);
        if let Ok(mut j) = job.try_borrow_mut() {
            j.lock_tier(actual);
        }
        schedule_next_tick(job, 0);
    } else {
        retry_or_fail_worker(job, false, "worker failed");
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

fn retry_or_fail_worker(job: &Rc<RefCell<ExportJob>>, step_down: bool, err: &'static str) {
    let retry_tier = job.try_borrow_mut().ok().and_then(|mut j| {
        if let Some(ActiveBackend::Worker(ws)) = j.backend.take() {
            ws.worker.terminate();
        }
        let tier = worker_retry_tier(step_down, j.frame_idx, j.requested_tier, j.actual_tier);
        if step_down && tier.is_some() {
            j.frame_idx = 0;
        }
        tier
    });
    if let Some(t) = retry_tier {
        start_main_thread_backend(Rc::clone(job), t);
    } else {
        fail_job(job, err);
    }
}

fn handle_worker_event(job: &Rc<RefCell<ExportJob>>, data: &JsValue) {
    match get_prop(data, "kind").as_string().as_deref() {
        Some("ready") => {
            let tier_s = get_prop(data, "tier").as_string();
            on_worker_ready(
                job,
                get_prop(data, "ok").as_bool().unwrap_or(false),
                tier_s.as_deref(),
            );
        }
        Some("ack") => on_worker_ack(
            job,
            get_prop(data, "bytes").as_f64().unwrap_or(0.0) as usize,
        ),
        Some("done") => on_worker_done(job, data),
        Some("err") => retry_or_fail_worker(job, true, "worker failed"),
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
    if (0..=2).contains(&delay_ms) {
        let _ = win.request_animation_frame(cb.as_ref().unchecked_ref());
    } else {
        let _ = win.set_timeout_with_callback_and_timeout_and_arguments_0(
            cb.as_ref().unchecked_ref(),
            delay_ms.max(0),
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
    cap_reached_for(
        j.duration,
        j.actual_tier.fps(),
        j.frame_idx,
        job_payload_bytes(j),
    ) || (j.duration.is_manual() && stop_req && j.frame_idx > 0)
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

fn report_progress(j: &ExportJob, backend_tag: &str) {
    let fps = j.actual_tier.fps();
    if j.frame_idx != 1 && !j.frame_idx.is_multiple_of(5) && !job_should_finish(j) {
        return;
    }
    set_progress(
        &j.bar,
        true,
        progress_percent_for(j.duration, fps, j.frame_idx),
    );
    let elapsed = (now_ms(&j.window) - j.start_ms).max(0.0) as u64;
    let bytes = job_payload_bytes(j);
    let scale = src_scale_tag(
        j.src.width(),
        j.src.height(),
        j.actual_tier.dims().0,
        j.cached.as_ref().map(|c| c.bands),
    );
    let mode_tag = join2(&join2(j.actual_tier.tag(), backend_tag), &scale);
    set_output(
        &j.bar,
        &format_progress_telemetry_for(
            j.duration,
            fps,
            j.frame_idx,
            elapsed,
            bytes,
            &mode_tag,
            j.actual_tier.manual_limit_secs(),
        ),
    );
}

/// Codec-size guard (PORT-WGL2 R-13): the drawn offscreen buffer must equal the locked tier size.
fn check_codec_size(j: &ExportJob) -> Result<(), &'static str> {
    let (tier_w, tier_h) = j.actual_tier.dims();
    if codec_size_ok(j.offscreen.width(), j.offscreen.height(), tier_w, tier_h) {
        Ok(())
    } else {
        Err("export frame size is not the codec size")
    }
}

fn step_and_encode_frame(j: &mut ExportJob) -> Result<i32, &'static str> {
    let fps = j.actual_tier.fps();
    if let Some(ref bridge) = j.sim_bridge {
        bridge.step_and_render(1.0 / f64::from(fps));
    }
    compose_frame(j);
    check_codec_size(j)?;
    let backend_tag = match j.backend.as_mut() {
        Some(ActiveBackend::Worker(ws)) => {
            ws.send_canvas_frame(&j.offscreen, j.frame_idx, fps);
            " MP4 (Worker)"
        }
        Some(ActiveBackend::WebCodecs(wc)) => {
            wc.encode_canvas(&j.offscreen, j.frame_idx)?;
            " MP4"
        }
        Some(ActiveBackend::Recorder(_)) => " Video",
        None => return Err("no backend"),
    };
    let fast_capable = matches!(
        j.backend,
        Some(ActiveBackend::Worker(_) | ActiveBackend::WebCodecs(_))
    );
    j.frame_idx += 1;
    report_progress(j, backend_tag);
    if j.sim_bridge.is_some() && fast_capable {
        return Ok(-1);
    }
    j.next_tick_ms += 1000.0 / f64::from(fps);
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
    set_progress(&j.bar, false, None);
    set_cancel_handler(&j.bar, &JsValue::NULL);
    j.on_cancel = None;
    reset_button(&j.bar, &j.trigger);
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
            let filename = export_filename_for(&j.slug, j.actual_tier.tag(), ext);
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

fn begin_finalize(j: &mut ExportJob) -> bool {
    j.sim_bridge = None;
    set_progress(&j.bar, true, None);
    set_output(&j.bar, "Finalizing MP4...");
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
        Some(ActiveBackend::Worker(_)) | None => fail_job(job, "no backend"),
    }
}

fn fail_job(job: &Rc<RefCell<ExportJob>>, err: &'static str) {
    if let Ok(mut j) = job.try_borrow_mut() {
        if end_job(&mut j) {
            set_err_output(&j.bar, err);
        }
    }
}

/// Optional top perimeter band: Math and Static Contract, zero stage overlap.
fn draw_top_band(ctx: &CanvasRenderingContext2d, cached: &CachedBurnIns, font: &str, wf: f64) {
    let bands = cached.bands;
    if bands.top_h == 0 {
        return;
    }
    let th = f64::from(bands.top_h);
    fill_rect_col(ctx, HUD_BG_HEX, 0.0, 0.0, wf, th);
    fill_rect_col(ctx, BORDER_SUBTLE_HEX, 0.0, th - 1.0, wf, 1.0);
    ctx.set_font(font);
    let cy = th * 0.5;
    let mut x = bands.margin;
    if !cached.math_text.is_empty() {
        ctx.set_fill_style_str(TEXT_PRIMARY_HEX);
        let _ = ctx.fill_text(&cached.math_text, x, cy);
        if !cached.static_text.is_empty() {
            let pad = (20.0 * bands.scale).round();
            x += cached.math_w + pad;
            fill_rect_col(ctx, BORDER_SUBTLE_HEX, x, th * 0.22, 1.0, th * 0.56);
            x += pad;
        }
    }
    if !cached.static_text.is_empty() {
        ctx.set_fill_style_str(ACCENT_HEX);
        let _ = ctx.fill_text(&cached.static_text, x, cy);
    }
}

/// Triple-encoded WCAG >= 7:1 status cue (badge, label, colour); returns how far the HUD text shifts right.
fn draw_status_badge(
    ctx: &CanvasRenderingContext2d,
    telemetry: &[String],
    font: &str,
    bands: &BandGeometry,
    strip_y: f64,
    bh: f64,
) -> f64 {
    let (status_label, status_hex) = telemetry_status(telemetry);
    let bh_badge = (32.0 * bands.scale).round();
    let bw_badge = (94.0 * bands.scale).round();
    fill_pill(
        ctx,
        bands.margin,
        strip_y + (bh - bh_badge) * 0.5,
        bw_badge,
        bh_badge,
        (6.0 * bands.scale).round(),
        status_hex,
        1.2 * bands.scale,
    );
    ctx.set_font(font);
    ctx.set_fill_style_str(status_hex);
    let _ = ctx.fill_text(
        status_label,
        bands.margin + (10.0 * bands.scale).round(),
        strip_y + bh * 0.5 + bands.scale,
    );
    bw_badge + (14.0 * bands.scale).round()
}

/// Optional Code/Example Link pill, left of the URL pill.
fn draw_code_pill(ctx: &CanvasRenderingContext2d, cached: &CachedBurnIns, font: &str) {
    if cached.code_text.is_empty() {
        return;
    }
    let scale = cached.bands.scale;
    let cx = cached.wm.pill_x - cached.code_pill_w - (14.0 * scale).round();
    fill_pill(
        ctx,
        cx,
        cached.wm.pill_y,
        cached.code_pill_w,
        cached.wm.pill_h,
        cached.wm.pill_radius,
        BORDER_SUBTLE_HEX,
        1.0,
    );
    ctx.set_font(font);
    ctx.set_fill_style_str(TEXT_SECONDARY_HEX);
    let _ = ctx.fill_text(
        &cached.code_text,
        cx + (14.0 * scale).round(),
        cached.wm.pill_y + cached.wm.pill_h * 0.5 + scale,
    );
}

fn compose_frame(j: &mut ExportJob) {
    let (w, h) = j.actual_tier.dims();
    let wf = f64::from(w);
    let hf = f64::from(h);
    let (pill_font, hud_font) = fonts_for_tier(j.actual_tier);
    let Some(ref mut cached) = j.cached else {
        return;
    };
    let bands = cached.bands;

    // 1. Obsidian ground + aspect-preserving stage strictly inside non-occluding perimeter bands
    fill_rect_col(&j.ctx, BG_GROUND_HEX, 0.0, 0.0, wf, hf);
    let dst = fit_stage_rect_in(
        j.src.width(),
        j.src.height(),
        w,
        bands.stage_h,
        bands.stage_y,
    );
    let _ = j
        .ctx
        .draw_image_with_html_canvas_element_and_dw_and_dh(&j.src, dst.x, dst.y, dst.w, dst.h);

    // 2. Optional top perimeter band (Math + Static Contract — zero stage overlap!)
    j.ctx.set_text_baseline("middle");
    draw_top_band(&j.ctx, cached, pill_font, wf);

    // 3. Bottom perimeter band (Dynamic Live Contract telemetry + Code pill + URL watermark pill)
    if bands.bottom_h > 0 {
        let bh = f64::from(bands.bottom_h);
        let strip_y = hf - bh;
        fill_rect_col(&j.ctx, HUD_BG_HEX, 0.0, strip_y, wf, bh);
        fill_rect_col(&j.ctx, BORDER_SUBTLE_HEX, 0.0, strip_y, wf, 1.0);

        if shows_telemetry(j.framing, j.burn_mask) {
            let telemetry = collect_telemetry(&j.doc, &j.hud_selectors);
            let raw_line = format_hud_line(&j.title, &telemetry);
            let mut text_x = bands.margin;
            let mut avail_w = cached.hud_max_w;
            // Triple-encoded WCAG >= 7:1 status cue when Dynamic Live Contract is enabled!
            if (j.burn_mask & BURN_DYNAMIC) != 0 {
                let step = draw_status_badge(&j.ctx, &telemetry, pill_font, &bands, strip_y, bh);
                text_x += step;
                avail_w = (avail_w - step).max(0.0);
            }
            j.ctx.set_font(hud_font);
            if raw_line != cached.last_raw_hud {
                cached.last_clipped_hud = clip_ctx(&j.ctx, &raw_line, avail_w);
                cached.last_raw_hud = raw_line;
            }
            j.ctx.set_fill_style_str(TEXT_PRIMARY_HEX);
            let _ = j
                .ctx
                .fill_text(&cached.last_clipped_hud, text_x, strip_y + bh * 0.5);
        }
    }

    // 4. Optional Code/Example Link pill (left of URL pill) + Mandatory PAIML Emblem URL pill
    draw_code_pill(&j.ctx, cached, pill_font);
    draw_watermark_pill(&j.ctx, &cached.wm, &j.emblem, pill_font, &cached.url_text);
}

#[allow(clippy::too_many_arguments)]
fn fill_pill(
    ctx: &CanvasRenderingContext2d,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    rad: f64,
    border: &str,
    line_w: f64,
) {
    draw_rounded_rect(ctx, x, y, w, h, rad);
    ctx.set_fill_style_str(PILL_BG_CSS);
    ctx.fill();
    ctx.set_stroke_style_str(border);
    ctx.set_line_width(line_w);
    ctx.stroke();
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
    wm: &WatermarkLayout,
    emblem: &Path2d,
    font: &str,
    label: &str,
) {
    fill_pill(
        ctx,
        wm.pill_x,
        wm.pill_y,
        wm.pill_w,
        wm.pill_h,
        wm.pill_radius,
        BORDER_SUBTLE_HEX,
        1.0,
    );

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
        if let Ok(grad) = grad_fn.apply(ctx, &args) {
            call_method(
                &grad,
                "addColorStop",
                &JsValue::from_f64(0.0),
                &JsValue::from_str(EMBLEM_GRAD_START),
            );
            call_method(
                &grad,
                "addColorStop",
                &JsValue::from_f64(1.0),
                &JsValue::from_str(EMBLEM_GRAD_END),
            );
            set_prop(ctx, "fillStyle", &grad);
        }
    }
    ctx.fill_with_path_2d_and_winding(emblem, web_sys::CanvasWindingRule::Evenodd);
    ctx.restore();

    ctx.set_font(font);
    ctx.set_fill_style_str(ACCENT_HEX);
    let _ = ctx.fill_text(label, wm.text_x, wm.text_y);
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
        .map_err(|_| "no createObjectURL")?;
    let url = create_fn
        .call1(&url_cls, blob)
        .ok()
        .and_then(|v| v.as_string())
        .ok_or("blob URL failed")?;
    let a = doc.create_element("a").map_err(|_| "no <a>")?;
    let _ = a.set_attribute("href", &url);
    let _ = a.set_attribute("download", filename);
    let _ = a.set_attribute("hidden", "");
    if let Some(body) = doc.body() {
        let _ = body.append_child(&a);
        call_method(&a, "click", &JsValue::UNDEFINED, &JsValue::UNDEFINED);
        let _ = body.remove_child(&a);
    }
    call_method(
        &url_cls,
        "revokeObjectURL",
        &JsValue::from_str(&url),
        &JsValue::UNDEFINED,
    );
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
