//! Browser DOM + RAF + HiDPI DPR host (`wasm32` only) for `quant-web`.

use std::cell::RefCell;
use std::rc::Rc;

use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use web_sys::{
    Document, Element, Event, HtmlCanvasElement, IntersectionObserver, IntersectionObserverEntry,
    Window,
};

use crate::render::Canvas2dRenderer;
use crate::sim::{QuantController, QuantPreset};

type RafCb = Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>>;

struct MountedSim {
    window: Window,
    canvas: HtmlCanvasElement,
    ctrl: QuantController,
    renderer: Canvas2dRenderer,
    poster_el: Option<Element>,
    toggle_btn: Option<Element>,
    scenario_btn: Option<Element>,
    steps_el: Option<Element>,
    inv_el: Option<Element>,
    metric_el: Option<Element>,
    visible: bool,
    last_ts: Option<f64>,
}

impl MountedSim {
    fn sync_ui(&mut self, force: bool, now_ms: f64) {
        if !force && !self.ctrl.should_update_readout(now_ms) {
            return;
        }
        if let Some(el) = &self.steps_el {
            el.set_text_content(Some(&self.ctrl.sim.steps.to_string()));
        }
        if let Some(el) = &self.inv_el {
            el.set_text_content(Some(&self.ctrl.sim.invariant_text()));
        }
        if let Some(el) = &self.metric_el {
            el.set_text_content(Some(&self.ctrl.sim.metric_text()));
        }
        if let Some(btn) = &self.toggle_btn {
            let playing = self.ctrl.is_playing();
            btn.set_text_content(Some(if playing { "Pause" } else { "Play" }));
            let _ = btn.set_attribute("aria-pressed", if playing { "true" } else { "false" });
        }
        if let Some(btn) = &self.scenario_btn {
            btn.set_text_content(Some(self.ctrl.sim.scenario_label()));
        }
    }

    fn render(&mut self) {
        let dpr = self.window.device_pixel_ratio();
        self.renderer.render(&self.canvas, dpr, &self.ctrl);
        if let Some(poster) = &self.poster_el {
            let _ = poster.set_attribute("hidden", "");
            let _ = poster.set_attribute("style", "display:none");
        }
        self.ctrl.mark_rendered();
    }
}

pub fn mount_all() {
    let Some(window) = web_sys::window() else {
        return;
    };
    let Some(doc) = window.document() else {
        return;
    };
    let Ok(nodes) = doc.query_selector_all("canvas[data-sim-preset]") else {
        return;
    };
    let reduced = window
        .match_media("(prefers-reduced-motion: reduce)")
        .ok()
        .flatten()
        .is_some_and(|m| m.matches());
    for i in 0..nodes.length() {
        let Some(node) = nodes.item(i) else {
            continue;
        };
        let Ok(canvas) = node.dyn_into::<HtmlCanvasElement>() else {
            continue;
        };
        let Some(attr) = canvas.get_attribute("data-sim-preset") else {
            continue;
        };
        let Some(preset) = QuantPreset::from_attr(&attr) else {
            continue;
        };
        mount_one(&window, &doc, canvas, preset, reduced);
    }
}

fn find_scope(canvas: &HtmlCanvasElement, doc: &Document) -> Element {
    canvas
        .closest("[data-sim-root]")
        .ok()
        .flatten()
        .or_else(|| canvas.closest("section").ok().flatten())
        .or_else(|| doc.document_element())
        .unwrap_or_else(|| canvas.clone().into())
}

fn q_sel(scope: &Element, sel: &str) -> Option<Element> {
    scope.query_selector(sel).ok().flatten()
}

fn find_poster(canvas: &HtmlCanvasElement, scope: &Element) -> Option<Element> {
    canvas
        .closest(".sim-stage")
        .ok()
        .flatten()
        .and_then(|s| q_sel(&s, "[data-sim-poster]"))
        .or_else(|| q_sel(scope, "[data-sim-poster]"))
}

fn mount_one(
    window: &Window,
    doc: &Document,
    canvas: HtmlCanvasElement,
    preset: QuantPreset,
    reduced: bool,
) {
    let Ok(renderer) = Canvas2dRenderer::new(&canvas) else {
        return;
    };
    let scope = find_scope(&canvas, doc);
    let mut mounted = MountedSim {
        window: window.clone(),
        poster_el: find_poster(&canvas, &scope),
        canvas: canvas.clone(),
        ctrl: QuantController::new(preset, reduced),
        renderer,
        toggle_btn: q_sel(&scope, "[data-sim-toggle]"),
        scenario_btn: q_sel(&scope, "[data-sim-scenario]"),
        steps_el: q_sel(&scope, "[data-sim-steps]"),
        inv_el: q_sel(&scope, "[data-sim-invariant]"),
        metric_el: q_sel(&scope, "[data-sim-metric]"),
        visible: true,
        last_ts: None,
    };
    mounted.render();
    mounted.sync_ui(true, 0.0);

    let state = Rc::new(RefCell::new(mounted));
    if let Some(btn) = q_sel(&scope, "[data-sim-toggle]") {
        let st = Rc::clone(&state);
        let cb = Closure::<dyn FnMut(Event)>::new(move |_| {
            let Ok(mut m) = st.try_borrow_mut() else {
                return;
            };
            m.ctrl.toggle_play();
            m.render();
            m.sync_ui(true, 0.0);
        });
        let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
        cb.forget();
    }
    if let Some(btn) = q_sel(&scope, "[data-sim-reset]") {
        let st = Rc::clone(&state);
        let cb = Closure::<dyn FnMut(Event)>::new(move |_| {
            let Ok(mut m) = st.try_borrow_mut() else {
                return;
            };
            m.ctrl.reset();
            m.render();
            m.sync_ui(true, 0.0);
        });
        let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
        cb.forget();
    }
    if let Some(btn) = q_sel(&scope, "[data-sim-scenario]") {
        let st = Rc::clone(&state);
        let cb = Closure::<dyn FnMut(Event)>::new(move |_| {
            let Ok(mut m) = st.try_borrow_mut() else {
                return;
            };
            m.ctrl.next_scenario();
            m.render();
            m.sync_ui(true, 0.0);
        });
        let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
        cb.forget();
    }
    {
        let st = Rc::clone(&state);
        let cb = Closure::<dyn FnMut(Event)>::new(move |_| {
            if let Ok(mut m) = st.try_borrow_mut() {
                if m.canvas.is_connected() {
                    m.render();
                }
            }
        });
        let _ = window.add_event_listener_with_callback("resize", cb.as_ref().unchecked_ref());
        cb.forget();
    }
    {
        let st = Rc::clone(&state);
        let cb = Closure::<dyn FnMut(js_sys::Array)>::new(move |entries: js_sys::Array| {
            if let Some(v) = entries.get(0).dyn_ref::<IntersectionObserverEntry>() {
                if let Ok(mut m) = st.try_borrow_mut() {
                    m.visible = v.is_intersecting();
                }
            }
        });
        if let Ok(obs) = IntersectionObserver::new(cb.as_ref().unchecked_ref()) {
            obs.observe(&canvas);
            std::mem::forget(obs);
        }
        cb.forget();
    }
    start_raf(state);
}

fn start_raf(state: Rc<RefCell<MountedSim>>) {
    let win = state.borrow().window.clone();
    let f: RafCb = Rc::new(RefCell::new(None));
    let g = Rc::clone(&f);
    let win_inner = win.clone();

    *g.borrow_mut() = Some(Closure::new(move |ts: f64| {
        let keep = {
            let Ok(mut m) = state.try_borrow_mut() else {
                if let Some(cb) = f.borrow().as_ref() {
                    let _ = win_inner.request_animation_frame(cb.as_ref().unchecked_ref());
                }
                return;
            };
            if !m.canvas.is_connected() {
                false
            } else {
                let dt = m.last_ts.map_or(0.016, |p| (ts - p) * 0.001);
                m.last_ts = Some(ts);
                if m.visible && m.ctrl.is_playing() {
                    m.ctrl.advance_frame(dt);
                }
                if m.ctrl.should_render() {
                    m.render();
                    m.sync_ui(false, ts);
                }
                true
            }
        };
        if keep {
            if let Some(cb) = f.borrow().as_ref() {
                let _ = win_inner.request_animation_frame(cb.as_ref().unchecked_ref());
            }
        } else {
            f.borrow_mut().take();
        }
    }));

    if let Some(cb) = g.borrow().as_ref() {
        let _ = win.request_animation_frame(cb.as_ref().unchecked_ref());
    };
}
