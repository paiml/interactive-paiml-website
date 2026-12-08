//! WebCodecs H.264 (`VideoEncoder` + `VideoFrame`) and `MediaRecorder` fallback
//! bindings strictly under `wasm32`, using minimal `#[wasm_bindgen] extern "C"` FFI
//! and `js_sys::Reflect` — zero `web_sys_unstable_apis`, zero `Closure::once`, zero `unsafe`.

use std::cell::RefCell;
use std::rc::Rc;

use js_sys::{Array, Function, Object, Promise, Reflect, Uint8Array};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::HtmlCanvasElement;

use crate::cadence::{
    is_keyframe_index, needs_backpressure, pick_recorder_fallback, AVC_CODEC_PROBES,
    EXPORT_BITRATE_BPS, EXPORT_FPS, FRAME_DURATION_TICKS_90K, FRAME_DURATION_US,
};
use crate::framing::{EXPORT_HEIGHT, EXPORT_WIDTH};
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

    #[wasm_bindgen(method, catch)]
    fn encode(this: &JsVideoEncoder, frame: &JsVideoFrame, options: &Object)
        -> Result<(), JsValue>;

    #[wasm_bindgen(method)]
    fn flush(this: &JsVideoEncoder) -> Promise;

    /// Throws `InvalidStateError` if an encoder error already closed it.
    #[wasm_bindgen(method, catch)]
    fn close(this: &JsVideoEncoder) -> Result<(), JsValue>;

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

pub fn set_prop(obj: &Object, key: &str, val: &JsValue) {
    let _ = Reflect::set(obj, &JsValue::from_str(key), val);
}

pub fn get_prop(obj: &JsValue, key: &str) -> JsValue {
    Reflect::get(obj, &JsValue::from_str(key)).unwrap_or(JsValue::UNDEFINED)
}

pub fn has_global(name: &str) -> bool {
    let v = get_prop(&js_sys::global(), name);
    !v.is_undefined() && !v.is_null()
}

/// Construct a zero-copy GPU `VideoFrame` from a `1920x1080` canvas at `frame_idx`.
pub fn new_video_frame(canvas: &HtmlCanvasElement, frame_idx: u32) -> JsVideoFrame {
    let init = Object::new();
    set_prop(
        &init,
        "timestamp",
        &JsValue::from_f64(f64::from(frame_idx) * (FRAME_DURATION_US as f64)),
    );
    set_prop(
        &init,
        "duration",
        &JsValue::from_f64(FRAME_DURATION_US as f64),
    );
    JsVideoFrame::new_from_canvas(canvas, &init)
}

fn build_encoder_config(codec: &str) -> Object {
    let cfg = Object::new();
    set_prop(&cfg, "codec", &JsValue::from_str(codec));
    set_prop(&cfg, "width", &JsValue::from_f64(f64::from(EXPORT_WIDTH)));
    set_prop(&cfg, "height", &JsValue::from_f64(f64::from(EXPORT_HEIGHT)));
    set_prop(
        &cfg,
        "bitrate",
        &JsValue::from_f64(f64::from(EXPORT_BITRATE_BPS)),
    );
    set_prop(&cfg, "framerate", &JsValue::from_f64(f64::from(EXPORT_FPS)));
    set_prop(&cfg, "latencyMode", &JsValue::from_str("realtime"));
    // No `hardwareAcceleration`: `prefer-hardware` reports "unsupported" on a browser
    // that only has a software H.264 encoder, which skips WebCodecs altogether.
    let avc = Object::new();
    set_prop(&avc, "format", &JsValue::from_str("avc"));
    set_prop(&cfg, "avc", &avc);
    cfg
}

/// Probe WebCodecs H.264 profiles in spec order via callback chain.
pub fn probe_webcodecs_config<F: FnOnce(Option<Object>) + 'static>(on_done: F) {
    if !has_global("VideoEncoder") || !has_global("VideoFrame") {
        on_done(None);
        return;
    }
    let cb = Rc::new(RefCell::new(Some(on_done)));
    probe_at(0, &cb);
}

fn probe_at<F: FnOnce(Option<Object>) + 'static>(idx: usize, on_done: &Rc<RefCell<Option<F>>>) {
    let Some(&codec) = AVC_CODEC_PROBES.get(idx) else {
        if let Ok(mut slot) = on_done.try_borrow_mut() {
            if let Some(cb) = slot.take() {
                cb(None);
            }
        }
        return;
    };
    let cfg = build_encoder_config(codec);
    let cfg_ok = cfg.clone();
    let d_ok = Rc::clone(on_done);
    let on_res = Closure::<dyn FnMut(JsValue)>::new(move |res: JsValue| {
        if get_prop(&res, "supported").as_bool().unwrap_or(false) {
            if let Ok(mut slot) = d_ok.try_borrow_mut() {
                if let Some(cb) = slot.take() {
                    cb(Some(cfg_ok.clone()));
                }
            }
        } else {
            probe_at(idx + 1, &d_ok);
        }
    });
    let d_err = Rc::clone(on_done);
    let on_rej = Closure::<dyn FnMut(JsValue)>::new(move |_err: JsValue| probe_at(idx + 1, &d_err));
    let _ = JsVideoEncoder::is_config_supported(&cfg).then2(&on_res, &on_rej);
    on_res.forget();
    on_rej.forget();
}

/// Active WebCodecs H.264 encoder session backed by our pure-Rust ISO-BMFF `Mp4Muxer`.
pub struct WebCodecsSession {
    encoder: JsVideoEncoder,
    muxer: Rc<RefCell<Mp4Muxer>>,
    error_flag: Rc<RefCell<Option<&'static str>>>,
    _on_output: Closure<dyn FnMut(JsValue, JsValue)>,
    _on_error: Closure<dyn FnMut(JsValue)>,
    on_dequeue: Option<Closure<dyn FnMut(JsValue)>>,
}

impl WebCodecsSession {
    /// Configure and open a new WebCodecs H.264 encoder session. `on_fatal` runs
    /// when the encoder reports an error, since no further output will arrive.
    pub fn new<E: Fn() + 'static>(config: &Object, on_fatal: E) -> Self {
        let muxer = Rc::new(RefCell::new(Mp4Muxer::new(
            EXPORT_WIDTH as u16,
            EXPORT_HEIGHT as u16,
        )));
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
            mx.push_sample(buf.to_vec(), FRAME_DURATION_TICKS_90K, is_key);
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

    /// Install the session's only `ondequeue` handler, owned until abort/finish.
    pub fn listen_dequeue<F: FnMut(JsValue) + 'static>(&mut self, cb: F) {
        let closure = Closure::<dyn FnMut(JsValue)>::new(cb);
        self.encoder
            .set_ondequeue(Some(closure.as_ref().unchecked_ref()));
        self.on_dequeue = Some(closure);
    }

    fn unlisten_dequeue(&mut self) {
        self.encoder.set_ondequeue(None);
        self.on_dequeue = None;
    }

    /// Encode a transferred or local `VideoFrame` and immediately `frame.close()`.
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
            &JsValue::from_bool(is_keyframe_index(frame_idx)),
        );
        let res = self.encoder.encode(frame, &opts);
        frame.close();
        res.map_err(|_| "VideoEncoder encode failed")
    }

    /// Encode one `1920x1080` offscreen canvas frame and immediately `frame.close()`.
    pub fn encode_canvas(
        &self,
        canvas: &HtmlCanvasElement,
        frame_idx: u32,
    ) -> Result<(), &'static str> {
        let frame = new_video_frame(canvas, frame_idx);
        self.encode_frame(&frame, frame_idx)
    }

    /// Abort encoding immediately without flushing or muxing.
    pub fn abort(mut self) {
        self.unlisten_dequeue();
        let _ = self.encoder.close();
    }

    /// Flush encoder, close it, and finalize into a fast-start `.mp4` `Blob`.
    pub fn finish<F: FnOnce(Result<(JsBlob, &'static str), &'static str>) + 'static>(
        mut self,
        on_done: F,
    ) {
        self.unlisten_dequeue();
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
        if let Some(s) = s_slot.take() {
            let _ = s.encoder.close();
        }
    }
}

fn deliver_once<F: FnOnce(Result<(JsBlob, &'static str), &'static str>)>(
    done: &Rc<RefCell<Option<F>>>,
    res: Result<(JsBlob, &'static str), &'static str>,
) {
    if let Ok(mut slot) = done.try_borrow_mut() {
        if let Some(cb) = slot.take() {
            cb(res);
        }
    }
}

fn make_flush_ok_cb<F: FnOnce(Result<(JsBlob, &'static str), &'static str>) + 'static>(
    session: Rc<RefCell<Option<WebCodecsSession>>>,
    done: Rc<RefCell<Option<F>>>,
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

fn make_flush_err_cb<F: FnOnce(Result<(JsBlob, &'static str), &'static str>) + 'static>(
    session: Rc<RefCell<Option<WebCodecsSession>>>,
    done: Rc<RefCell<Option<F>>>,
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
    set_prop(&bag, "type", &JsValue::from_str(mime));
    JsBlob::new_blob(&parts, &bag)
}

/// Fallback `MediaRecorder` session when WebCodecs H.264 is unavailable.
pub struct MediaRecorderSession {
    recorder: JsMediaRecorder,
    chunks: Rc<RefCell<Array>>,
    bytes: Rc<RefCell<usize>>,
    ext: &'static str,
    mime: &'static str,
    _on_data: Closure<dyn FnMut(JsValue)>,
}

impl MediaRecorderSession {
    /// Start a fallback `MediaRecorder` capturing `canvas.captureStream(30)`.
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
            .call1(canvas, &JsValue::from_f64(f64::from(EXPORT_FPS)))
            .map_err(|_| "captureStream failed")?;

        let opts = Object::new();
        set_prop(&opts, "mimeType", &JsValue::from_str(fmt.codec_mime));
        set_prop(
            &opts,
            "videoBitsPerSecond",
            &JsValue::from_f64(f64::from(EXPORT_BITRATE_BPS)),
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
        let _ = Reflect::set(
            &recorder,
            &JsValue::from_str("ondataavailable"),
            on_data.as_ref(),
        );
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

    /// Abort recording without emitting a final Blob.
    ///
    /// `stop()` still queues a last `dataavailable` event, so detach the handlers
    /// first: their closures die with `self`.
    pub fn abort(self) {
        for handler in ["ondataavailable", "onstop"] {
            let _ = Reflect::set(&self.recorder, &JsValue::from_str(handler), &JsValue::NULL);
        }
        self.recorder.stop();
    }

    /// Stop `MediaRecorder`, await `onstop`, and assemble the final `Blob`.
    pub fn finish<F: FnOnce(Result<(JsBlob, &'static str), &'static str>) + 'static>(
        self,
        on_done: F,
    ) {
        let done = Rc::new(RefCell::new(Some(on_done)));
        let chunks = Rc::clone(&self.chunks);
        let ext = self.ext;
        let mime = self.mime;
        let rec_hold = Rc::new(RefCell::new(Some(self)));
        let rec_cb = Rc::clone(&rec_hold);
        let cb = Closure::<dyn FnMut(JsValue)>::new(move |_ev: JsValue| {
            let bag = Object::new();
            set_prop(&bag, "type", &JsValue::from_str(mime));
            let res = chunks
                .try_borrow()
                .map_err(|_| "chunks busy")
                .map(|ch| (JsBlob::new_blob(&ch, &bag), ext));
            if let Ok(mut r) = rec_cb.try_borrow_mut() {
                let _ = r.take();
            }
            if let Ok(mut slot) = done.try_borrow_mut() {
                if let Some(f) = slot.take() {
                    f(res);
                }
            }
        });
        if let Ok(r) = rec_hold.try_borrow() {
            if let Some(ref s) = *r {
                let _ = Reflect::set(&s.recorder, &JsValue::from_str("onstop"), cb.as_ref());
                s.recorder.stop();
            }
        }
        cb.forget();
    }
}
