//! Dedicated Web Worker off-main-thread H.264 WebCodecs encoder & ISO-BMFF muxer
//! (`wasm32` only). Zero `thread_local!`, zero `unsafe`. Receives zero-copy
//! transferred `VideoFrame`s via `postMessage` and replies with bounded-backpressure
//! `ack` telemetry and the final fast-start `.mp4` `Blob`.

use std::cell::RefCell;
use std::rc::Rc;

use js_sys::{Function, Object};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

use crate::encoder::{get_prop, probe_webcodecs_config, set_prop, JsVideoFrame, WebCodecsSession};

fn post_msg(msg: &Object) {
    let global = js_sys::global();
    if let Some(f) = get_prop(&global, "postMessage").dyn_ref::<Function>() {
        let _ = f.call1(&global, msg);
    }
}

fn post_ready(ok: bool) {
    let obj = Object::new();
    set_prop(&obj, "kind", &JsValue::from_str("ready"));
    set_prop(&obj, "ok", &JsValue::from_bool(ok));
    post_msg(&obj);
}

fn post_ack(encoded: u32, bytes: usize) {
    let obj = Object::new();
    set_prop(&obj, "kind", &JsValue::from_str("ack"));
    set_prop(&obj, "encoded", &JsValue::from_f64(f64::from(encoded)));
    set_prop(&obj, "bytes", &JsValue::from_f64(bytes as f64));
    post_msg(&obj);
}

fn post_err(err: &str) {
    let obj = Object::new();
    set_prop(&obj, "kind", &JsValue::from_str("err"));
    set_prop(&obj, "msg", &JsValue::from_str(err));
    post_msg(&obj);
}

/// Stateful Dedicated Worker handle owned by the worker module scope (zero `thread_local!`).
#[wasm_bindgen]
pub struct Mp4Worker {
    session: Rc<RefCell<Option<WebCodecsSession>>>,
}

#[wasm_bindgen]
impl Mp4Worker {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self {
            session: Rc::new(RefCell::new(None)),
        }
    }

    pub fn on_message(&self, msg: JsValue) {
        match get_prop(&msg, "cmd").as_string().as_deref() {
            Some("init") => self.handle_init(),
            Some("frame") => self.handle_frame(&msg),
            Some("finish") => self.handle_finish(),
            Some("cancel") => self.handle_cancel(),
            _ => {}
        }
    }
}

impl Mp4Worker {
    fn handle_init(&self) {
        if let Ok(mut slot) = self.session.try_borrow_mut() {
            if let Some(prev) = slot.take() {
                prev.abort();
            }
        }
        let slot_ref = Rc::clone(&self.session);
        probe_webcodecs_config(move |maybe_cfg| {
            if let Some(cfg) = maybe_cfg {
                let sess = WebCodecsSession::new(&cfg);
                if let Ok(mut slot) = slot_ref.try_borrow_mut() {
                    *slot = Some(sess);
                }
                post_ready(true);
            } else {
                post_ready(false);
            }
        });
    }

    fn handle_frame(&self, msg: &JsValue) {
        let frame: JsVideoFrame = get_prop(msg, "frame").unchecked_into();
        let idx = get_prop(msg, "idx").as_f64().unwrap_or(0.0) as u32;
        let encoded = idx.saturating_add(1);

        let res = {
            let Ok(borrow) = self.session.try_borrow() else {
                frame.close();
                post_err("worker busy");
                return;
            };
            let Some(ref sess) = *borrow else {
                frame.close();
                post_err("worker encoder not initialized");
                return;
            };
            match sess.encode_frame(&frame, idx) {
                Err(e) => Err(e),
                Ok(()) => {
                    let bytes = sess.payload_bytes();
                    if sess.queue_full() {
                        let s_ref = Rc::clone(&self.session);
                        sess.on_dequeue_once(move |_ev: JsValue| {
                            let cur_bytes = s_ref.try_borrow().ok().map_or(bytes, |b| {
                                if let Some(ref wc) = *b {
                                    wc.clear_dequeue();
                                    wc.payload_bytes()
                                } else {
                                    bytes
                                }
                            });
                            post_ack(encoded, cur_bytes);
                        });
                        Ok(None)
                    } else {
                        Ok(Some(bytes))
                    }
                }
            }
        };

        match res {
            Ok(Some(bytes)) => post_ack(encoded, bytes),
            Ok(None) => {}
            Err(e) => post_err(e),
        }
    }

    fn handle_finish(&self) {
        let maybe_sess = self
            .session
            .try_borrow_mut()
            .ok()
            .and_then(|mut s| s.take());
        let Some(sess) = maybe_sess else {
            post_err("worker encoder missing");
            return;
        };
        sess.finish(|res| match res {
            Ok((blob, ext)) => {
                let obj = Object::new();
                set_prop(&obj, "kind", &JsValue::from_str("done"));
                set_prop(&obj, "blob", blob.as_ref());
                set_prop(&obj, "ext", &JsValue::from_str(ext));
                post_msg(&obj);
            }
            Err(e) => post_err(e),
        });
    }

    fn handle_cancel(&self) {
        if let Ok(mut slot) = self.session.try_borrow_mut() {
            if let Some(sess) = slot.take() {
                sess.abort();
            }
        }
    }
}
