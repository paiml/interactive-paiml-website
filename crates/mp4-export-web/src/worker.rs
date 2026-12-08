//! Dedicated Web Worker off-main-thread H.264 WebCodecs encoder (`wasm32` only).
//!
//! Negotiates the exact supported `ExportTier` (`4k60 -> 1440p60 -> 1080p60 -> 1080p30`)
//! and replies `{kind: "ready", ok, tier}` so main thread and worker stay synchronized.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use js_sys::{Function, Object};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

use crate::cadence::{BackpressureGate, ExportTier};
use crate::encoder::{
    get_prop, probe_webcodecs_tier, set_f64, set_prop, set_str, JsVideoFrame, WebCodecsSession,
};

type SessionSlot = Rc<RefCell<Option<WebCodecsSession>>>;

fn post_msg(msg: &Object) {
    let global = js_sys::global();
    if let Some(f) = get_prop(&global, "postMessage").dyn_ref::<Function>() {
        let _ = f.call1(&global, msg);
    }
}

fn msg_obj(kind: &str) -> Object {
    let obj = Object::new();
    set_str(&obj, "kind", kind);
    obj
}

fn post_ready(ok: bool, tier: Option<ExportTier>) {
    let obj = msg_obj("ready");
    set_prop(&obj, "ok", &JsValue::from_bool(ok));
    if let Some(t) = tier {
        set_str(&obj, "tier", t.tag());
    }
    post_msg(&obj);
}

fn post_released_acks(sess: &WebCodecsSession, gate: &Cell<BackpressureGate>) {
    let mut g = gate.get();
    let released = g.release(sess.queue_size());
    gate.set(g);
    for _ in 0..released {
        let obj = msg_obj("ack");
        set_f64(&obj, "bytes", sess.payload_bytes() as f64);
        post_msg(&obj);
    }
}

fn post_err(err: &str) {
    let obj = msg_obj("err");
    set_str(&obj, "msg", err);
    post_msg(&obj);
}

/// Stateful Dedicated Worker handle owned by the worker module scope (zero `thread_local!`).
#[wasm_bindgen]
pub struct Mp4Worker {
    session: SessionSlot,
    gate: Rc<Cell<BackpressureGate>>,
}

#[wasm_bindgen]
impl Mp4Worker {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self {
            session: Rc::new(RefCell::new(None)),
            gate: Rc::default(),
        }
    }

    pub fn on_message(&self, msg: &JsValue) {
        match get_prop(msg, "cmd").as_string().as_deref() {
            Some("init") => self.handle_init(msg),
            Some("frame") => self.handle_frame(msg),
            Some("finish") => self.handle_finish(),
            _ => {}
        }
    }
}

impl Mp4Worker {
    fn handle_init(&self, msg: &JsValue) {
        let requested = get_prop(msg, "tier")
            .as_string()
            .map_or(ExportTier::Qhd1440p60, |s| ExportTier::from_value(&s));
        let slot_ref = Rc::clone(&self.session);
        let gate = Rc::clone(&self.gate);
        probe_webcodecs_tier(requested, move |maybe_res| {
            if let Some((actual_tier, cfg)) = maybe_res {
                let mut sess =
                    WebCodecsSession::new(actual_tier, &cfg, || post_err("VideoEncoder error"));
                let s_ref = Rc::clone(&slot_ref);
                sess.listen_dequeue(move |_ev: JsValue| {
                    if let Ok(slot) = s_ref.try_borrow() {
                        if let Some(ref wc) = *slot {
                            post_released_acks(wc, &gate);
                        }
                    }
                });
                if let Ok(mut slot) = slot_ref.try_borrow_mut() {
                    *slot = Some(sess);
                }
                post_ready(true, Some(actual_tier));
            } else {
                post_ready(false, None);
            }
        });
    }

    fn handle_frame(&self, msg: &JsValue) {
        let frame: JsVideoFrame = get_prop(msg, "frame").unchecked_into();
        let idx = get_prop(msg, "idx").as_f64().unwrap_or(0.0) as u32;

        let Ok(borrow) = self.session.try_borrow() else {
            frame.close();
            post_err("worker busy");
            return;
        };
        let Some(ref sess) = *borrow else {
            frame.close();
            post_err("no encoder");
            return;
        };
        if let Err(e) = sess.encode_frame(&frame, idx) {
            post_err(e);
            return;
        }
        let mut g = self.gate.get();
        g.hold();
        self.gate.set(g);
        post_released_acks(sess, &self.gate);
    }

    fn handle_finish(&self) {
        let maybe_sess = self
            .session
            .try_borrow_mut()
            .ok()
            .and_then(|mut s| s.take());
        let Some(sess) = maybe_sess else {
            post_err("no encoder");
            return;
        };
        sess.finish(|res| match res {
            Ok((blob, ext)) => {
                let obj = msg_obj("done");
                set_prop(&obj, "blob", blob.as_ref());
                set_str(&obj, "ext", ext);
                post_msg(&obj);
            }
            Err(e) => post_err(e),
        });
    }
}
