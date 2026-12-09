//! WebCodecs H.264 and `MediaRecorder` fallback bindings (`wasm32` only).
//!
//! Supports multi-tier NASA-ERS-EXPORT-001 negotiation (`4K60 -> 1440p60 -> 1080p60 -> 1080p30`)
//! with zero `unsafe`.

use std::cell::RefCell;
use std::rc::Rc;

use js_sys::{Array, Function, Object, Promise, Reflect, Uint8Array};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::HtmlCanvasElement;

use crate::cadence::{
    frame_duration_us_for, frame_timestamp_us_for, is_keyframe_index_for, needs_backpressure,
    pick_recorder_fallback, ExportTier,
};
use crate::muxer::Mp4Muxer;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_name = VideoEncoder)]
    type JsVideoEncoder;

    #[wasm_bindgen(constructor, js_class = VideoEncoder)]
    fn new_with_init(init: &Object) -> JsVideoEncoder;

    #[wasm_bindgen(static_method_of = JsVideoEncoder, js_class = VideoEncoder, js_name = isConfigSupported)]
    fn is_config_supported(config: &Object) -> Promise;

    #[wasm_bindgen(method)]
    fn configure(this: &JsVideoEncoder, config: &Object);

    #[wasm_bindgen(method)]
    fn encode(this: &JsVideoEncoder, frame: &JsVideoFrame, options: &Object);

    #[wasm_bindgen(method)]
    fn flush(this: &JsVideoEncoder) -> Promise;

    #[wasm_bindgen(method)]
    fn close(this: &JsVideoEncoder);

    #[wasm_bindgen(method, getter, js_name = encodeQueueSize)]
    fn encode_queue_size(this: &JsVideoEncoder) -> u32;

    #[wasm_bindgen(method, setter, js_name = ondequeue)]
    fn set_ondequeue(this: &JsVideoEncoder, cb: Option<&Function>);

    #[wasm_bindgen(js_name = VideoFrame)]
    pub type JsVideoFrame;

    #[wasm_bindgen(constructor, js_class = VideoFrame)]
    fn new_from_canvas(canvas: &HtmlCanvasElement, init: &Object) -> JsVideoFrame;

    #[wasm_bindgen(method)]
    pub fn close(this: &JsVideoFrame);

    #[wasm_bindgen(js_name = MediaRecorder)]
    type JsMediaRecorder;

    #[wasm_bindgen(constructor, js_class = MediaRecorder)]
    fn new_recorder(stream: &JsValue, options: &Object) -> JsMediaRecorder;

    #[wasm_bindgen(static_method_of = JsMediaRecorder, js_class = MediaRecorder, js_name = isTypeSupported)]
    fn is_type_supported(mime: &str) -> bool;

    #[wasm_bindgen(method)]
    fn start(this: &JsMediaRecorder, timeslice_ms: u32);

    #[wasm_bindgen(method)]
    fn stop(this: &JsMediaRecorder);

    #[wasm_bindgen(js_name = Blob)]
    pub type JsBlob;

    #[wasm_bindgen(constructor, js_class = Blob)]
    fn new_blob(parts: &Array, opts: &Object) -> JsBlob;

    #[wasm_bindgen(method, getter)]
    pub fn size(this: &JsBlob) -> f64;
}

pub fn set_prop(obj: &JsValue, key: &str, val: &JsValue) {
    let _ = Reflect::set(obj, &JsValue::from_str(key), val);
}

pub fn set_str(obj: &JsValue, key: &str, val: &str) {
    set_prop(obj, key, &JsValue::from_str(val));
}

pub fn set_f64(obj: &JsValue, key: &str, val: f64) {
    set_prop(obj, key, &JsValue::from_f64(val));
}

pub fn get_prop(obj: &JsValue, key: &str) -> JsValue {
    Reflect::get(obj, &JsValue::from_str(key)).unwrap_or(JsValue::UNDEFINED)
}

pub fn has_global(name: &str) -> bool {
    let v = get_prop(&js_sys::global(), name);
    !v.is_undefined() && !v.is_null()
}

/// Construct a zero-copy GPU `VideoFrame` at exact drift-free timestamp for `fps`.
pub fn new_video_frame(canvas: &HtmlCanvasElement, frame_idx: u32, fps: u32) -> JsVideoFrame {
    let init = Object::new();
    set_f64(
        &init,
        "timestamp",
        frame_timestamp_us_for(frame_idx, fps) as f64,
    );
    set_f64(
        &init,
        "duration",
        frame_duration_us_for(frame_idx, fps) as f64,
    );
    JsVideoFrame::new_from_canvas(canvas, &init)
}

fn build_encoder_config(tier: ExportTier, codec: &str) -> Object {
    let (w, h) = tier.dims();
    let cfg = Object::new();
    set_str(&cfg, "codec", codec);
    set_f64(&cfg, "width", f64::from(w));
    set_f64(&cfg, "height", f64::from(h));
    set_f64(&cfg, "bitrate", f64::from(tier.bitrate_bps()));
    set_f64(&cfg, "framerate", f64::from(tier.fps()));
    set_str(&cfg, "latencyMode", "realtime");
    let avc = Object::new();
    set_str(&avc, "format", "avc");
    set_prop(&cfg, "avc", &avc);
    cfg
}

type ProbeCb = Box<dyn FnOnce(Option<(ExportTier, Object)>)>;
type FinishCb = Box<dyn FnOnce(Result<(JsBlob, &'static str), &'static str>)>;

/// Probe WebCodecs H.264 starting from `requested` and walking down the fallback ladder
/// (`4k60 -> 1440p60 -> 1080p60 -> 1080p30`), returning `(negotiated_tier, config)`.
pub fn probe_webcodecs_tier<F: FnOnce(Option<(ExportTier, Object)>) + 'static>(
    requested: ExportTier,
    on_done: F,
) {
    probe_webcodecs_tier_dyn(requested, Box::new(on_done));
}

fn probe_webcodecs_tier_dyn(requested: ExportTier, on_done: ProbeCb) {
    if !has_global("VideoEncoder") || !has_global("VideoFrame") {
        on_done(None);
        return;
    }
    let cb = Rc::new(RefCell::new(Some(on_done)));
    probe_tier_at(requested, 0, &cb);
}

fn probe_tier_at(tier: ExportTier, idx: usize, on_done: &Rc<RefCell<Option<ProbeCb>>>) {
    let probes = tier.codec_probes();
    let Some(&codec) = probes.get(idx) else {
        if let Some(next_tier) = tier.fallback() {
            probe_tier_at(next_tier, 0, on_done);
        } else if let Ok(mut slot) = on_done.try_borrow_mut() {
            if let Some(cb) = slot.take() {
                cb(None);
            }
        }
        return;
    };
    let cfg = build_encoder_config(tier, codec);
    let cfg_ok = cfg.clone();
    let d_ok = Rc::clone(on_done);
    let on_res = Closure::<dyn FnMut(JsValue)>::new(move |res: JsValue| {
        if get_prop(&res, "supported").as_bool().unwrap_or(false) {
            if let Ok(mut slot) = d_ok.try_borrow_mut() {
                if let Some(cb) = slot.take() {
                    cb(Some((tier, cfg_ok.clone())));
                }
            }
        } else {
            probe_tier_at(tier, idx + 1, &d_ok);
        }
    });
    let d_err = Rc::clone(on_done);
    let on_rej = Closure::<dyn FnMut(JsValue)>::new(move |_err: JsValue| {
        probe_tier_at(tier, idx + 1, &d_err);
    });
    let _ = JsVideoEncoder::is_config_supported(&cfg).then2(&on_res, &on_rej);
    on_res.forget();
    on_rej.forget();
}

/// Active WebCodecs H.264 encoder session backed by our pure-Rust ISO-BMFF `Mp4Muxer`.
pub struct WebCodecsSession {
    tier: ExportTier,
    encoder: JsVideoEncoder,
    muxer: Rc<RefCell<Mp4Muxer>>,
    error_flag: Rc<RefCell<Option<&'static str>>>,
    _on_output: Closure<dyn FnMut(JsValue, JsValue)>,
    _on_error: Closure<dyn FnMut(JsValue)>,
    on_dequeue: Option<Closure<dyn FnMut(JsValue)>>,
}

impl WebCodecsSession {
    /// Configure and open a new WebCodecs H.264 encoder session matched to `tier`.
    pub fn new<E: Fn() + 'static>(tier: ExportTier, config: &Object, on_fatal: E) -> Self {
        Self::new_dyn(tier, config, Box::new(on_fatal))
    }

    fn new_dyn(tier: ExportTier, config: &Object, on_fatal: Box<dyn Fn()>) -> Self {
        let (w, h) = tier.dims();
        let ticks = tier.ticks_90k();
        let muxer = Rc::new(RefCell::new(Mp4Muxer::new(w as u16, h as u16)));
        let error_flag: Rc<RefCell<Option<&'static str>>> = Rc::new(RefCell::new(None));

        let m_out = Rc::clone(&muxer);
        let on_output = Closure::new(move |chunk: JsValue, meta: JsValue| {
            let Ok(mut mx) = m_out.try_borrow_mut() else {
                return;
            };
            if !mx.has_avcc_config() && !meta.is_undefined() && !meta.is_null() {
                let desc = get_prop(&get_prop(&meta, "decoderConfig"), "description");
                if let Some(bytes) = extract_buffer_bytes(&desc) {
                    mx.set_avcc_config(bytes);
                }
            }
            let byte_len = get_prop(&chunk, "byteLength").as_f64().unwrap_or(0.0) as u32;
            if byte_len == 0 {
                return;
            }
            let buf = Uint8Array::new_with_length(byte_len);
            if let Some(f) = get_prop(&chunk, "copyTo").dyn_ref::<Function>() {
                let _ = f.call1(&chunk, &buf);
            }
            let is_key = get_prop(&chunk, "type")
                .as_string()
                .is_some_and(|t| t == "key");
            mx.push_sample(buf.to_vec(), ticks, is_key);
        });

        let err_ref = Rc::clone(&error_flag);
        let on_error = Closure::new(move |_e: JsValue| {
            if let Ok(mut slot) = err_ref.try_borrow_mut() {
                *slot = Some("VideoEncoder error");
            }
            on_fatal();
        });

        let init = Object::new();
        set_prop(&init, "output", on_output.as_ref());
        set_prop(&init, "error", on_error.as_ref());
        let encoder = JsVideoEncoder::new_with_init(&init);
        encoder.configure(config);

        Self {
            tier,
            encoder,
            muxer,
            error_flag,
            _on_output: on_output,
            _on_error: on_error,
            on_dequeue: None,
        }
    }

    #[must_use]
    pub fn payload_bytes(&self) -> usize {
        self.muxer.try_borrow().map_or(0, |m| m.payload_bytes())
    }

    #[must_use]
    pub fn queue_size(&self) -> u32 {
        self.encoder.encode_queue_size()
    }

    #[must_use]
    pub fn queue_full(&self) -> bool {
        needs_backpressure(self.queue_size())
    }

    pub fn listen_dequeue<F: FnMut(JsValue) + 'static>(&mut self, cb: F) {
        self.listen_dequeue_dyn(Box::new(cb));
    }

    fn listen_dequeue_dyn(&mut self, cb: Box<dyn FnMut(JsValue)>) {
        let closure = Closure::<dyn FnMut(JsValue)>::new(cb);
        self.encoder
            .set_ondequeue(Some(closure.as_ref().unchecked_ref()));
        self.on_dequeue = Some(closure);
    }

    pub fn encode_frame(&self, frame: &JsVideoFrame, frame_idx: u32) -> Result<(), &'static str> {
        if let Ok(slot) = self.error_flag.try_borrow() {
            if let Some(err) = *slot {
                frame.close();
                return Err(err);
            }
        }
        let opts = Object::new();
        set_prop(
            &opts,
            "keyFrame",
            &JsValue::from_bool(is_keyframe_index_for(frame_idx, self.tier)),
        );
        self.encoder.encode(frame, &opts);
        frame.close();
        Ok(())
    }

    pub fn encode_canvas(
        &self,
        canvas: &HtmlCanvasElement,
        frame_idx: u32,
    ) -> Result<(), &'static str> {
        let frame = new_video_frame(canvas, frame_idx, self.tier.fps());
        self.encode_frame(&frame, frame_idx)
    }

    pub fn abort(mut self) {
        self.encoder.set_ondequeue(None);
        self.on_dequeue = None;
        self.encoder.close();
    }

    pub fn finish<F: FnOnce(Result<(JsBlob, &'static str), &'static str>) + 'static>(
        self,
        on_done: F,
    ) {
        self.finish_dyn(Box::new(on_done));
    }

    fn finish_dyn(self, on_done: FinishCb) {
        let done = Rc::new(RefCell::new(Some(on_done)));
        let muxer = Rc::clone(&self.muxer);
        let error_flag = Rc::clone(&self.error_flag);
        let flush_promise = self.encoder.flush();
        let session = Rc::new(RefCell::new(Some(self)));

        let ok_cb = make_flush_ok_cb(Rc::clone(&session), Rc::clone(&done), muxer, error_flag);
        let err_cb = make_flush_err_cb(session, done);
        let _ = flush_promise.then2(&ok_cb, &err_cb);
        ok_cb.forget();
        err_cb.forget();
    }
}

fn close_session(slot: &Rc<RefCell<Option<WebCodecsSession>>>) {
    if let Ok(mut s_slot) = slot.try_borrow_mut() {
        if let Some(mut s) = s_slot.take() {
            s.encoder.set_ondequeue(None);
            s.on_dequeue = None;
            s.encoder.close();
        }
    }
}

fn deliver_once(
    done: &Rc<RefCell<Option<FinishCb>>>,
    res: Result<(JsBlob, &'static str), &'static str>,
) {
    if let Ok(mut slot) = done.try_borrow_mut() {
        if let Some(cb) = slot.take() {
            cb(res);
        }
    }
}

fn make_flush_ok_cb(
    session: Rc<RefCell<Option<WebCodecsSession>>>,
    done: Rc<RefCell<Option<FinishCb>>>,
    muxer: Rc<RefCell<Mp4Muxer>>,
    error_flag: Rc<RefCell<Option<&'static str>>>,
) -> Closure<dyn FnMut(JsValue)> {
    Closure::new(move |_v: JsValue| {
        close_session(&session);
        let err_opt = error_flag.try_borrow().ok().and_then(|e| *e);
        let res = err_opt.map_or_else(
            || {
                muxer
                    .try_borrow()
                    .map_err(|_| "muxer busy")
                    .and_then(|m| m.finalize())
                    .map(|bytes| (bytes_to_blob(&bytes, "video/mp4"), "mp4"))
            },
            Err,
        );
        deliver_once(&done, res);
    })
}

fn make_flush_err_cb(
    session: Rc<RefCell<Option<WebCodecsSession>>>,
    done: Rc<RefCell<Option<FinishCb>>>,
) -> Closure<dyn FnMut(JsValue)> {
    Closure::new(move |_e: JsValue| {
        close_session(&session);
        deliver_once(&done, Err("VideoEncoder flush failed"));
    })
}

fn extract_buffer_bytes(val: &JsValue) -> Option<Vec<u8>> {
    if let Some(u8a) = val.dyn_ref::<Uint8Array>() {
        return Some(u8a.to_vec());
    }
    if val.is_instance_of::<js_sys::ArrayBuffer>() {
        return Some(Uint8Array::new(val).to_vec());
    }
    let buf = get_prop(val, "buffer");
    if !buf.is_undefined() && !buf.is_null() {
        let off = get_prop(val, "byteOffset").as_f64().unwrap_or(0.0) as u32;
        let len = get_prop(val, "byteLength").as_f64().unwrap_or(0.0) as u32;
        if len > 0 {
            return Some(Uint8Array::new_with_byte_offset_and_length(&buf, off, len).to_vec());
        }
    }
    None
}

fn bytes_to_blob(bytes: &[u8], mime: &str) -> JsBlob {
    let arr = Uint8Array::from(bytes);
    let parts = Array::new();
    parts.push(&arr);
    let bag = Object::new();
    set_str(&bag, "type", mime);
    JsBlob::new_blob(&parts, &bag)
}

/// Fallback `MediaRecorder` session locked to safe `1080p30` @ 6 Mbps when WebCodecs is unavailable.
pub struct MediaRecorderSession {
    recorder: JsMediaRecorder,
    chunks: Rc<RefCell<Array>>,
    bytes: Rc<RefCell<usize>>,
    ext: &'static str,
    mime: &'static str,
    _on_data: Closure<dyn FnMut(JsValue)>,
}

impl MediaRecorderSession {
    /// Start a fallback `MediaRecorder` capturing `canvas.captureStream(30)` at 6 Mbps.
    pub fn start_from_canvas(canvas: &HtmlCanvasElement) -> Result<Self, &'static str> {
        if !has_global("MediaRecorder") {
            return Err("No WebCodecs or MediaRecorder");
        }
        let fmt = pick_recorder_fallback(JsMediaRecorder::is_type_supported)
            .ok_or("No supported MP4/WebM codec")?;
        let cap_fn = get_prop(canvas, "captureStream")
            .dyn_into::<Function>()
            .map_err(|_| "captureStream unavailable")?;
        let stream = cap_fn
            .call1(
                canvas,
                &JsValue::from_f64(f64::from(ExportTier::Hd1080p30.fps())),
            )
            .map_err(|_| "captureStream failed")?;

        let opts = Object::new();
        set_str(&opts, "mimeType", fmt.codec_mime);
        set_f64(
            &opts,
            "videoBitsPerSecond",
            f64::from(ExportTier::Hd1080p30.bitrate_bps()),
        );
        let recorder = JsMediaRecorder::new_recorder(&stream, &opts);

        let chunks = Rc::new(RefCell::new(Array::new()));
        let bytes = Rc::new(RefCell::new(0usize));
        let ch_ref = Rc::clone(&chunks);
        let b_ref = Rc::clone(&bytes);
        let on_data = Closure::new(move |ev: JsValue| {
            let data = get_prop(&ev, "data");
            let sz = get_prop(&data, "size").as_f64().unwrap_or(0.0) as usize;
            if sz > 0 {
                if let Ok(arr) = ch_ref.try_borrow() {
                    arr.push(&data);
                }
                if let Ok(mut total) = b_ref.try_borrow_mut() {
                    *total = total.saturating_add(sz);
                }
            }
        });
        set_prop(&recorder, "ondataavailable", on_data.as_ref());
        recorder.start(500);

        Ok(Self {
            recorder,
            chunks,
            bytes,
            ext: fmt.extension,
            mime: fmt.blob_mime,
            _on_data: on_data,
        })
    }

    #[must_use]
    pub fn payload_bytes(&self) -> usize {
        self.bytes.try_borrow().map_or(0, |b| *b)
    }

    pub fn abort(self) {
        set_prop(&self.recorder, "onstop", &JsValue::NULL);
        set_prop(&self.recorder, "ondataavailable", &JsValue::NULL);
        self.recorder.stop();
    }

    pub fn finish<F: FnOnce(Result<(JsBlob, &'static str), &'static str>) + 'static>(
        self,
        on_done: F,
    ) {
        self.finish_dyn(Box::new(on_done));
    }

    fn finish_dyn(self, on_done: FinishCb) {
        let done = Rc::new(RefCell::new(Some(on_done)));
        let chunks = Rc::clone(&self.chunks);
        let ext = self.ext;
        let mime = self.mime;
        let rec_hold = Rc::new(RefCell::new(Some(self)));
        let rec_cb = Rc::clone(&rec_hold);
        let cb = Closure::<dyn FnMut(JsValue)>::new(move |_ev: JsValue| {
            let bag = Object::new();
            set_str(&bag, "type", mime);
            let res = chunks
                .try_borrow()
                .map_err(|_| "chunks busy")
                .map(|ch| (JsBlob::new_blob(&ch, &bag), ext));
            if let Ok(mut r) = rec_cb.try_borrow_mut() {
                let _ = r.take();
            }
            deliver_once(&done, res);
        });
        if let Ok(r) = rec_hold.try_borrow() {
            if let Some(ref s) = *r {
                set_prop(&s.recorder, "onstop", cb.as_ref());
                s.recorder.stop();
            }
        }
        cb.forget();
    }
}
