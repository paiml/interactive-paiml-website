//! Browser DOM + RAF + HiDPI DPR + `webglcontextlost`/`webglcontextrestored` host (`wasm32` only).

use std::cell::RefCell;
use std::rc::Rc;

use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use web_sys::{
    Document, Element, Event, HtmlCanvasElement, IntersectionObserver, IntersectionObserverEntry,
    PointerEvent, WebGlContextEvent, WheelEvent, Window,
};

use crate::canvas2d::Canvas2dRenderer;
use crate::math::SceneBatch;
use crate::sim::{ChaosController, ChaosPreset};
use crate::webgl::WebGl2Renderer;

type RafCb = Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>>;

enum RendererKind {
    WebGl2 {
        gl: Option<WebGl2Renderer>,
        batch: SceneBatch,
    },
    Canvas2d(Canvas2dRenderer),
}

struct MountedSim {
    window: Window,
    canvas: HtmlCanvasElement,
    ctrl: ChaosController,
    renderer: RendererKind,
    poster_el: Option<Element>,
    toggle_btn: Option<Element>,
    scenario_btn: Option<Element>,
    steps_el: Option<Element>,
    inv_el: Option<Element>,
    metric_el: Option<Element>,
    visible: bool,
    dragging: bool,
    last_x: f32,
    last_y: f32,
    last_ts: Option<f64>,
}

impl MountedSim {
    fn set_poster_visible(&self, show: bool) {
        if let Some(el) = &self.poster_el {
            if show {
                let _ = el.remove_attribute("hidden");
                let _ = el.remove_attribute("style");
            } else {
                let _ = el.set_attribute("hidden", "");
                let _ = el.set_attribute("style", "display:none");
            }
        }
    }

    fn sync_ui(&mut self, force: bool, now_ms: f64) {
        if !force && !self.ctrl.should_update_readout(now_ms) {
            return;
        }
        if let Some(el) = &self.steps_el {
            el.set_text_content(Some(&self.ctrl.steps().to_string()));
        }
        if let Some(el) = &self.inv_el {
            el.set_text_content(Some(&self.ctrl.invariant_text()));
        }
        if let Some(el) = &self.metric_el {
            el.set_text_content(Some(&self.ctrl.metric_text()));
        }
        if let Some(btn) = &self.toggle_btn {
            let playing = self.ctrl.is_playing();
            btn.set_text_content(Some(if playing { "Pause" } else { "Play" }));
            let _ = btn.set_attribute("aria-pressed", if playing { "true" } else { "false" });
        }
        if let Some(btn) = &self.scenario_btn {
            btn.set_text_content(Some(self.ctrl.scenario_label()));
        }
    }

    fn render(&mut self) {
        let dpr = self.window.device_pixel_ratio();
        let ok = match &mut self.renderer {
            RendererKind::WebGl2 { gl, batch } => {
                if let Some(r) = gl {
                    self.ctrl.build_scene(batch);
                    r.render(&self.canvas, dpr, &self.ctrl.camera, batch);
                    true
                } else {
                    false
                }
            }
            RendererKind::Canvas2d(c2d) => {
                c2d.render(&self.canvas, dpr, &self.ctrl);
                true
            }
        };
        self.set_poster_visible(!ok);
        self.ctrl.mark_rendered();
    }

    fn lose_webgl(&mut self) {
        if let RendererKind::WebGl2 { gl, .. } = &mut self.renderer {
            *gl = None;
            self.set_poster_visible(true);
        }
    }

    fn restore_webgl(&mut self) {
        if let RendererKind::WebGl2 { gl, .. } = &mut self.renderer {
            *gl = WebGl2Renderer::new(&self.canvas).ok();
            self.render();
        }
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
    let reduced = prefers_reduced_motion(&window);
    for i in 0..nodes.length() {
        let Some(node) = nodes.item(i) else {
            continue;
        };
        let Ok(canvas) = node.dyn_into::<HtmlCanvasElement>() else {
            continue;
        };
        let Some(preset_str) = canvas.get_attribute("data-sim-preset") else {
            continue;
        };
        let Some(preset) = ChaosPreset::from_attr(&preset_str) else {
            continue;
        };
        mount_one(&window, &doc, canvas, preset, reduced);
    }
}

fn prefers_reduced_motion(window: &Window) -> bool {
    window
        .match_media("(prefers-reduced-motion: reduce)")
        .ok()
        .flatten()
        .is_some_and(|m| m.matches())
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
    preset: ChaosPreset,
    reduced: bool,
) {
    let scope = find_scope(&canvas, doc);
    let ctrl = ChaosController::new(preset, reduced);
    let renderer = if preset.is_3d() {
        RendererKind::WebGl2 {
            gl: WebGl2Renderer::new(&canvas).ok(),
            batch: SceneBatch::new(),
        }
    } else {
        let Ok(c2d) = Canvas2dRenderer::new(&canvas) else {
            return;
        };
        RendererKind::Canvas2d(c2d)
    };

    let mut mounted = MountedSim {
        window: window.clone(),
        poster_el: find_poster(&canvas, &scope),
        canvas: canvas.clone(),
        ctrl,
        renderer,
        toggle_btn: q_sel(&scope, "[data-sim-toggle]"),
        scenario_btn: q_sel(&scope, "[data-sim-scenario]"),
        steps_el: q_sel(&scope, "[data-sim-steps]"),
        inv_el: q_sel(&scope, "[data-sim-invariant]"),
        metric_el: q_sel(&scope, "[data-sim-metric]"),
        visible: true,
        dragging: false,
        last_x: 0.0,
        last_y: 0.0,
        last_ts: None,
    };
    mounted.render();
    mounted.sync_ui(true, 0.0);

    let state = Rc::new(RefCell::new(mounted));
    wire_controls(&state, window, &scope, &canvas, preset.is_3d());
    observe_visibility(&state, &canvas);
    start_raf(state);
}

fn wire_controls(
    state: &Rc<RefCell<MountedSim>>,
    window: &Window,
    scope: &Element,
    canvas: &HtmlCanvasElement,
    is_3d: bool,
) {
    if let Some(btn) = q_sel(scope, "[data-sim-toggle]") {
        let st = Rc::clone(state);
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

    if let Some(btn) = q_sel(scope, "[data-sim-reset]") {
        let st = Rc::clone(state);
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

    if let Some(btn) = q_sel(scope, "[data-sim-scenario]") {
        let st = Rc::clone(state);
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
        let st = Rc::clone(state);
        let cb = Closure::<dyn FnMut(Event)>::new(move |_| {
            let Ok(mut m) = st.try_borrow_mut() else {
                return;
            };
            if m.canvas.is_connected() {
                m.render();
            }
        });
        let _ = window.add_event_listener_with_callback("resize", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    if is_3d {
        wire_3d_events(state, canvas);
    }
}

fn wire_3d_events(state: &Rc<RefCell<MountedSim>>, canvas: &HtmlCanvasElement) {
    {
        let st = Rc::clone(state);
        let cb = Closure::<dyn FnMut(WebGlContextEvent)>::new(move |ev: WebGlContextEvent| {
            ev.prevent_default();
            if let Ok(mut m) = st.try_borrow_mut() {
                m.lose_webgl();
            }
        });
        let _ = canvas
            .add_event_listener_with_callback("webglcontextlost", cb.as_ref().unchecked_ref());
        cb.forget();
    }
    {
        let st = Rc::clone(state);
        let cb = Closure::<dyn FnMut(Event)>::new(move |_| {
            if let Ok(mut m) = st.try_borrow_mut() {
                if m.canvas.is_connected() {
                    m.restore_webgl();
                }
            }
        });
        let _ = canvas
            .add_event_listener_with_callback("webglcontextrestored", cb.as_ref().unchecked_ref());
        cb.forget();
    }
    {
        let st = Rc::clone(state);
        let cb = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
            let Ok(mut m) = st.try_borrow_mut() else {
                return;
            };
            m.dragging = true;
            m.last_x = ev.client_x() as f32;
            m.last_y = ev.client_y() as f32;
            let _ = m.canvas.set_pointer_capture(ev.pointer_id());
        });
        let _ = canvas.add_event_listener_with_callback("pointerdown", cb.as_ref().unchecked_ref());
        cb.forget();
    }
    {
        let st = Rc::clone(state);
        let cb = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
            let Ok(mut m) = st.try_borrow_mut() else {
                return;
            };
            if !m.dragging {
                return;
            }
            let (x, y) = (ev.client_x() as f32, ev.client_y() as f32);
            let (dx, dy) = (x - m.last_x, y - m.last_y);
            m.last_x = x;
            m.last_y = y;
            m.ctrl.orbit(dx, dy);
            m.render();
        });
        let _ = canvas.add_event_listener_with_callback("pointermove", cb.as_ref().unchecked_ref());
        cb.forget();
    }
    for kind in ["pointerup", "pointercancel"] {
        let st = Rc::clone(state);
        let cb = Closure::<dyn FnMut(PointerEvent)>::new(move |_| {
            if let Ok(mut m) = st.try_borrow_mut() {
                m.dragging = false;
            }
        });
        let _ = canvas.add_event_listener_with_callback(kind, cb.as_ref().unchecked_ref());
        cb.forget();
    }
    {
        let st = Rc::clone(state);
        let cb = Closure::<dyn FnMut(WheelEvent)>::new(move |ev: WheelEvent| {
            ev.prevent_default();
            if let Ok(mut m) = st.try_borrow_mut() {
                m.ctrl.zoom(ev.delta_y() as f32);
                m.render();
            }
        });
        let _ = canvas.add_event_listener_with_callback("wheel", cb.as_ref().unchecked_ref());
        cb.forget();
    }
}

fn observe_visibility(state: &Rc<RefCell<MountedSim>>, canvas: &HtmlCanvasElement) {
    let st = Rc::clone(state);
    let cb = Closure::<dyn FnMut(js_sys::Array)>::new(move |entries: js_sys::Array| {
        if let Some(v) = entries.get(0).dyn_ref::<IntersectionObserverEntry>() {
            if let Ok(mut m) = st.try_borrow_mut() {
                m.visible = v.is_intersecting();
            }
        }
    });
    if let Ok(obs) = IntersectionObserver::new(cb.as_ref().unchecked_ref()) {
        obs.observe(canvas);
        std::mem::forget(obs);
    }
    cb.forget();
}

fn start_raf(state: Rc<RefCell<MountedSim>>) {
    let win = state.borrow().window.clone();
    let f: RafCb = Rc::new(RefCell::new(None));
    let g = Rc::clone(&f);
    let win_inner = win.clone();

    *g.borrow_mut() = Some(Closure::new(move |ts: f64| {
        let keep_going = {
            let Ok(mut m) = state.try_borrow_mut() else {
                if let Some(cb) = f.borrow().as_ref() {
                    let _ = win_inner.request_animation_frame(cb.as_ref().unchecked_ref());
                }
                return;
            };
            if !m.canvas.is_connected() {
                false
            } else {
                let dt = m.last_ts.map_or(0.016, |prev| (ts - prev) * 0.001);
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
        if keep_going {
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
