//! DOM mounting, interactive controls, and animation loop for `cloud-web`.

#![cfg(target_arch = "wasm32")]

use crate::geometry::SceneGeometry;
use crate::math3d::OrbitCamera;
use crate::renderer::WebGlRenderer;
use crate::sim::{AzHealth, LoadBalancerSim};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use web_sys::{
    Document, Element, Event, HtmlCanvasElement, HtmlElement, PointerEvent, WheelEvent, Window,
};

const DEFAULT_SEED: u64 = 0xC10D_2026;
const FAILOVER_AZ_INDEX: usize = 2; // us-east-1c

const SEL_TOGGLE: &str = "button[data-sim-toggle], button[data-sim-action='toggle-play']";
const SEL_RESET: &str = "button[data-sim-reset], button[data-sim-action='reset']";
const SEL_FAILOVER: &str = "button[data-sim-failover]";
const SEL_STEPS: &str = "[data-sim-steps], [data-sim-readout='sim-days']";
const SEL_INVARIANT: &str = "[data-sim-invariant], [data-sim-readout='energy-drift']";
const SEL_METRIC: &str = "[data-sim-metric], [data-sim-readout='angular-momentum-drift']";
const SEL_POSTER: &str = "[data-sim-poster]";

struct AppState {
    sim: LoadBalancerSim,
    camera: OrbitCamera,
    geom: SceneGeometry,
    renderer: WebGlRenderer,
    canvas: HtmlCanvasElement,
    running: bool,
    dragging: bool,
    last_x: f32,
    last_y: f32,
    last_timestamp_ms: Option<f64>,
    frame_counter: u32,
    steps_el: Option<Element>,
    invariant_el: Option<Element>,
    metric_el: Option<Element>,
}

impl AppState {
    fn sync_canvas_size(&self) -> (i32, i32) {
        let dpr = web_sys::window()
            .map_or(1.0, |w| w.device_pixel_ratio())
            .clamp(1.0, 2.0);
        let rect = self.canvas.get_bounding_client_rect();
        let w = ((rect.width().max(300.0)) * dpr) as u32;
        let h = ((rect.height().max(220.0)) * dpr) as u32;
        if self.canvas.width() != w || self.canvas.height() != h {
            self.canvas.set_width(w);
            self.canvas.set_height(h);
        }
        (w as i32, h as i32)
    }

    fn update_readouts(&self) {
        if let Some(el) = &self.steps_el {
            el.set_text_content(Some(&self.sim.steps.to_string()));
        }
        if let Some(el) = &self.invariant_el {
            let err = self.sim.littles_law_abs_error();
            let res = self.sim.littles_law_residual() * 100.0;
            let text = format!("|L - λW| = {err:.3} ({res:.1}%)");
            el.set_text_content(Some(&text));
        }
        if let Some(el) = &self.metric_el {
            let healthy = self.sim.healthy_az_count();
            let rps = self.sim.throughput_lambda();
            let p99 = self.sim.p99_ms();
            let text = format!("AZs {healthy}/3 · {rps:.1} req/s · p99 {p99:.0} ms");
            el.set_text_content(Some(&text));
        }
    }

    fn render_frame(&mut self) {
        let (w, h) = self.sync_canvas_size();
        let aspect = (w as f32) / (h.max(1) as f32);
        let mvp = self.camera.view_projection(aspect);
        self.geom.build(&self.sim);
        self.renderer.render(w, h, &mvp, &self.geom);
    }

    fn tick(&mut self, timestamp_ms: f64) {
        if !timestamp_ms.is_finite() {
            return;
        }
        let dt = match self.last_timestamp_ms {
            Some(prev) if prev.is_finite() => {
                let raw = (timestamp_ms - prev) * 0.001;
                if raw.is_finite() && raw > 0.0 {
                    raw.clamp(0.001, 0.05)
                } else {
                    1.0 / 60.0
                }
            }
            _ => 1.0 / 60.0,
        };
        self.last_timestamp_ms = Some(timestamp_ms);

        if self.running {
            self.sim.step(dt);
        }
        self.camera.tick(dt as f32, self.dragging);
        self.render_frame();

        self.frame_counter = self.frame_counter.wrapping_add(1);
        if self.frame_counter.is_multiple_of(6) {
            self.update_readouts();
        }
    }
}

/// Mounts the 3D AWS Load Balancer simulation onto all matching canvases.
pub fn mount_all() {
    let Some(window) = web_sys::window() else {
        return;
    };
    let Some(document) = window.document() else {
        return;
    };
    let Ok(nodes) = document.query_selector_all("canvas[data-sim-preset='aws_load_balancer']")
    else {
        return;
    };

    for idx in 0..nodes.length() {
        let Some(node) = nodes.item(idx) else {
            continue;
        };
        let Ok(canvas) = node.dyn_into::<HtmlCanvasElement>() else {
            continue;
        };
        mount_canvas(&window, &document, canvas);
    }
}

fn find_scoped(scope: &Option<Element>, document: &Document, selector: &str) -> Option<Element> {
    if let Some(root) = scope {
        if let Ok(Some(found)) = root.query_selector(selector) {
            return Some(found);
        }
    }
    document.query_selector(selector).ok().flatten()
}

fn hide_poster(canvas: &HtmlCanvasElement, scope: &Option<Element>, document: &Document) {
    let stage = canvas.closest(".sim-stage").ok().flatten();
    let poster = stage
        .as_ref()
        .and_then(|el| el.query_selector(SEL_POSTER).ok().flatten())
        .or_else(|| find_scoped(scope, document, SEL_POSTER));
    if let Some(el) = poster {
        let _ = el.set_attribute("hidden", "");
        if let Ok(html) = el.dyn_into::<HtmlElement>() {
            let _ = html.style().set_property("display", "none");
        }
    }
}

fn mount_canvas(window: &Window, document: &Document, canvas: HtmlCanvasElement) {
    let Ok(renderer) = WebGlRenderer::new(&canvas) else {
        return;
    };
    let scope = canvas
        .closest("[data-sim-container], .sim-stage, section, article, main")
        .ok()
        .flatten();

    let mut app = AppState {
        sim: LoadBalancerSim::new(DEFAULT_SEED),
        camera: OrbitCamera::new(),
        geom: SceneGeometry::new(),
        renderer,
        canvas: canvas.clone(),
        running: true,
        dragging: false,
        last_x: 0.0,
        last_y: 0.0,
        last_timestamp_ms: None,
        frame_counter: 0,
        steps_el: find_scoped(&scope, document, SEL_STEPS),
        invariant_el: find_scoped(&scope, document, SEL_INVARIANT),
        metric_el: find_scoped(&scope, document, SEL_METRIC),
    };

    // Render initial WebGL2 frame before hiding the static SVG poster.
    app.render_frame();
    app.update_readouts();
    hide_poster(&canvas, &scope, document);

    let state = Rc::new(RefCell::new(app));
    wire_pointer_controls(&canvas, &state);
    wire_button_controls(&scope, document, &state);
    start_raf_loop(window, state);
}

fn wire_pointer_controls(canvas: &HtmlCanvasElement, state: &Rc<RefCell<AppState>>) {
    let st_down = Rc::clone(state);
    let canvas_down = canvas.clone();
    let on_down = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
        if ev.button() != 0 {
            return;
        }
        let _ = canvas_down.set_pointer_capture(ev.pointer_id());
        if let Ok(mut s) = st_down.try_borrow_mut() {
            s.dragging = true;
            s.last_x = ev.client_x() as f32;
            s.last_y = ev.client_y() as f32;
        }
    });
    let _ =
        canvas.add_event_listener_with_callback("pointerdown", on_down.as_ref().unchecked_ref());
    on_down.forget();

    let st_move = Rc::clone(state);
    let on_move = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
        if let Ok(mut s) = st_move.try_borrow_mut() {
            if !s.dragging {
                return;
            }
            let x = ev.client_x() as f32;
            let y = ev.client_y() as f32;
            let dx = x - s.last_x;
            let dy = y - s.last_y;
            s.last_x = x;
            s.last_y = y;
            s.camera.drag(dx, dy);
        }
    });
    let _ =
        canvas.add_event_listener_with_callback("pointermove", on_move.as_ref().unchecked_ref());
    on_move.forget();

    for event_name in ["pointerup", "pointercancel", "pointerleave"] {
        let st_up = Rc::clone(state);
        let on_up = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            if let Ok(mut s) = st_up.try_borrow_mut() {
                s.dragging = false;
            }
        });
        let _ = canvas.add_event_listener_with_callback(event_name, on_up.as_ref().unchecked_ref());
        on_up.forget();
    }

    let st_wheel = Rc::clone(state);
    let on_wheel = Closure::<dyn FnMut(WheelEvent)>::new(move |ev: WheelEvent| {
        ev.prevent_default();
        if let Ok(mut s) = st_wheel.try_borrow_mut() {
            s.camera.zoom(ev.delta_y() as f32);
        }
    });
    let _ = canvas.add_event_listener_with_callback("wheel", on_wheel.as_ref().unchecked_ref());
    on_wheel.forget();
}

fn wire_button_controls(
    scope: &Option<Element>,
    document: &Document,
    state: &Rc<RefCell<AppState>>,
) {
    let toggle_btn = find_scoped(scope, document, SEL_TOGGLE);
    let failover_btn = find_scoped(scope, document, SEL_FAILOVER);

    if let Some(btn) = &toggle_btn {
        let st = Rc::clone(state);
        let btn_clone = btn.clone();
        let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            if let Ok(mut s) = st.try_borrow_mut() {
                s.running = !s.running;
                btn_clone.set_text_content(Some(if s.running { "Pause" } else { "Play" }));
                let _ = btn_clone
                    .set_attribute("aria-pressed", if s.running { "false" } else { "true" });
            }
        });
        let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    if let Some(btn) = &failover_btn {
        let st = Rc::clone(state);
        let btn_clone = btn.clone();
        let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            if let Ok(mut s) = st.try_borrow_mut() {
                let health = s.sim.toggle_az_failover(FAILOVER_AZ_INDEX);
                let (label, pressed) = match health {
                    AzHealth::Tripped => ("Recover AZ-1c", "true"),
                    AzHealth::Healthy => ("Trip AZ-1c Failover", "false"),
                };
                btn_clone.set_text_content(Some(label));
                let _ = btn_clone.set_attribute("aria-pressed", pressed);
                s.update_readouts();
            }
        });
        let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    if let Some(btn) = find_scoped(scope, document, SEL_RESET) {
        let st = Rc::clone(state);
        let toggle_reset = toggle_btn.clone();
        let failover_reset = failover_btn.clone();
        let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            if let Ok(mut s) = st.try_borrow_mut() {
                s.sim.reset(DEFAULT_SEED);
                s.camera = OrbitCamera::new();
                s.running = true;
                s.last_timestamp_ms = None;
                s.update_readouts();
            }
            if let Some(t_btn) = &toggle_reset {
                t_btn.set_text_content(Some("Pause"));
                let _ = t_btn.set_attribute("aria-pressed", "false");
            }
            if let Some(f_btn) = &failover_reset {
                f_btn.set_text_content(Some("Trip AZ-1c Failover"));
                let _ = f_btn.set_attribute("aria-pressed", "false");
            }
        });
        let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
        cb.forget();
    }
}

type RafSlot = Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>>;

fn start_raf_loop(window: &Window, state: Rc<RefCell<AppState>>) {
    let slot: RafSlot = Rc::new(RefCell::new(None));
    let slot_inner = Rc::clone(&slot);
    let win_inner = window.clone();

    *slot.borrow_mut() = Some(Closure::new(move |ts: f64| {
        let connected = if let Ok(mut s) = state.try_borrow_mut() {
            if !s.canvas.is_connected() {
                false
            } else {
                s.tick(ts);
                true
            }
        } else {
            true
        };
        if !connected {
            *slot_inner.borrow_mut() = None;
            return;
        }
        if let Some(cb) = slot_inner.borrow().as_ref() {
            let _ = win_inner.request_animation_frame(cb.as_ref().unchecked_ref());
        }
    }));

    let guard = slot.borrow();
    if let Some(cb) = guard.as_ref() {
        let _ = window.request_animation_frame(cb.as_ref().unchecked_ref());
    }
}
