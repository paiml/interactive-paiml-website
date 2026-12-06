//! DOM mounting, controls, readouts, and animation loop for `energy-web`.

#![cfg(target_arch = "wasm32")]

use crate::render::draw_sim;
use crate::{EnergyPreset, EnergySim};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, Element, Event, HtmlCanvasElement, HtmlElement, Window};

const SEL_TOGGLE: &str = "button[data-sim-toggle], button[data-sim-action='toggle-play']";
const SEL_RESET: &str = "button[data-sim-reset], button[data-sim-action='reset']";
const SEL_SCENARIO: &str = "button[data-sim-scenario]";
const SEL_STEPS: &str = "[data-sim-steps], [data-sim-readout='sim-days']";
const SEL_INVARIANT: &str = "[data-sim-invariant], [data-sim-readout='energy-drift']";
const SEL_METRIC: &str = "[data-sim-metric], [data-sim-readout='angular-momentum-drift']";
const SEL_POSTER: &str = "[data-sim-poster]";

struct AppState {
    sim: EnergySim,
    canvas: HtmlCanvasElement,
    ctx: CanvasRenderingContext2d,
    running: bool,
    last_timestamp_ms: Option<f64>,
    frame_counter: u32,
    steps_el: Option<Element>,
    invariant_el: Option<Element>,
    metric_el: Option<Element>,
}

impl AppState {
    fn sync_canvas_size(&self) -> (f64, f64) {
        let raw_dpr = web_sys::window().map_or(1.0, |w| w.device_pixel_ratio());
        let dpr = if raw_dpr.is_finite() && raw_dpr > 0.0 {
            raw_dpr.clamp(1.0, 2.0)
        } else {
            1.0
        };
        let rect = self.canvas.get_bounding_client_rect();
        let raw_w = rect.width();
        let raw_h = rect.height();
        let css_w = if raw_w.is_finite() && raw_w > 0.0 {
            raw_w.max(300.0)
        } else {
            640.0
        };
        let css_h = if raw_h.is_finite() && raw_h > 0.0 {
            raw_h.max(220.0)
        } else {
            360.0
        };
        let px_w = (css_w * dpr) as u32;
        let px_h = (css_h * dpr) as u32;
        if self.canvas.width() != px_w || self.canvas.height() != px_h {
            self.canvas.set_width(px_w);
            self.canvas.set_height(px_h);
        }
        let _ = self.ctx.set_transform(dpr, 0.0, 0.0, dpr, 0.0, 0.0);
        (css_w, css_h)
    }

    fn render_frame(&self) {
        let (w, h) = self.sync_canvas_size();
        draw_sim(&self.ctx, &self.sim, w, h);
    }

    fn update_readouts(&self) {
        if let Some(el) = &self.steps_el {
            el.set_text_content(Some(&self.sim.steps().to_string()));
        }
        if let Some(el) = &self.invariant_el {
            el.set_text_content(Some(&self.sim.invariant_text()));
        }
        if let Some(el) = &self.metric_el {
            el.set_text_content(Some(&self.sim.metric_text()));
        }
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
        self.render_frame();

        self.frame_counter = self.frame_counter.wrapping_add(1);
        if self.frame_counter.is_multiple_of(6) {
            self.update_readouts();
        }
    }
}

/// Mounts all energy simulations found on matching `<canvas data-sim-preset="...">`.
pub fn mount_all() {
    let Some(window) = web_sys::window() else {
        return;
    };
    let Some(document) = window.document() else {
        return;
    };
    let Ok(nodes) = document.query_selector_all("canvas[data-sim-preset]") else {
        return;
    };

    for idx in 0..nodes.length() {
        let Some(node) = nodes.item(idx) else {
            continue;
        };
        let Ok(canvas) = node.dyn_into::<HtmlCanvasElement>() else {
            continue;
        };
        if canvas.get_attribute("data-energy-mounted").as_deref() == Some("1") {
            continue;
        }
        let Some(attr) = canvas.get_attribute("data-sim-preset") else {
            continue;
        };
        let Some(preset) = EnergyPreset::from_attr(&attr) else {
            continue;
        };
        mount_canvas(&window, canvas, preset);
    }
}

fn find_scoped(scope: &Option<Element>, selector: &str) -> Option<Element> {
    scope
        .as_ref()
        .and_then(|root| root.query_selector(selector).ok().flatten())
}

fn hide_poster(canvas: &HtmlCanvasElement, scope: &Option<Element>) {
    let stage = canvas.closest(".sim-stage").ok().flatten();
    let poster = stage
        .as_ref()
        .and_then(|el| el.query_selector(SEL_POSTER).ok().flatten())
        .or_else(|| find_scoped(scope, SEL_POSTER));
    if let Some(el) = poster {
        let _ = el.set_attribute("hidden", "");
        if let Ok(html) = el.dyn_into::<HtmlElement>() {
            let _ = html.style().set_property("display", "none");
        }
    }
}

fn mount_canvas(window: &Window, canvas: HtmlCanvasElement, preset: EnergyPreset) {
    let Ok(Some(ctx_obj)) = canvas.get_context("2d") else {
        return;
    };
    let Ok(ctx) = ctx_obj.dyn_into::<CanvasRenderingContext2d>() else {
        return;
    };
    let _ = canvas.set_attribute("data-energy-mounted", "1");
    let scope = canvas
        .closest("[data-sim-root], [data-sim-container], section, article, main")
        .ok()
        .flatten();

    let app = AppState {
        sim: EnergySim::from_preset(preset),
        canvas: canvas.clone(),
        ctx,
        running: true,
        last_timestamp_ms: None,
        frame_counter: 0,
        steps_el: find_scoped(&scope, SEL_STEPS),
        invariant_el: find_scoped(&scope, SEL_INVARIANT),
        metric_el: find_scoped(&scope, SEL_METRIC),
    };

    app.render_frame();
    app.update_readouts();
    hide_poster(&canvas, &scope);

    let state = Rc::new(RefCell::new(app));
    wire_controls(&scope, &state);
    start_raf_loop(window, state);
}

fn wire_controls(scope: &Option<Element>, state: &Rc<RefCell<AppState>>) {
    let toggle_btn = find_scoped(scope, SEL_TOGGLE);
    let scenario_btn = find_scoped(scope, SEL_SCENARIO);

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

    if let Some(btn) = &scenario_btn {
        let st = Rc::clone(state);
        let btn_clone = btn.clone();
        let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            if let Ok(mut s) = st.try_borrow_mut() {
                let next_label = s.sim.toggle_scenario();
                btn_clone.set_text_content(Some(next_label));
                let default_lbl = s.sim.preset().default_scenario_label();
                let active = next_label != default_lbl;
                let _ =
                    btn_clone.set_attribute("aria-pressed", if active { "true" } else { "false" });
                s.update_readouts();
            }
        });
        let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    if let Some(btn) = find_scoped(scope, SEL_RESET) {
        let st = Rc::clone(state);
        let toggle_reset = toggle_btn.clone();
        let scenario_reset = scenario_btn.clone();
        let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            let mut default_lbl = None;
            if let Ok(mut s) = st.try_borrow_mut() {
                s.sim.reset();
                s.running = true;
                s.last_timestamp_ms = None;
                default_lbl = Some(s.sim.preset().default_scenario_label());
                s.render_frame();
                s.update_readouts();
            }
            if let Some(t_btn) = &toggle_reset {
                t_btn.set_text_content(Some("Pause"));
                let _ = t_btn.set_attribute("aria-pressed", "false");
            }
            if let (Some(s_btn), Some(lbl)) = (&scenario_reset, default_lbl) {
                s_btn.set_text_content(Some(lbl));
                let _ = s_btn.set_attribute("aria-pressed", "false");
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
            if let Ok(mut guard) = slot_inner.try_borrow_mut() {
                *guard = None;
            }
            return;
        }
        if let Ok(guard) = slot_inner.try_borrow() {
            if let Some(cb) = guard.as_ref() {
                let _ = win_inner.request_animation_frame(cb.as_ref().unchecked_ref());
            }
        }
    }));

    let guard = slot.try_borrow();
    if let Ok(ref cb_opt) = guard {
        if let Some(cb) = cb_opt.as_ref() {
            let _ = window.request_animation_frame(cb.as_ref().unchecked_ref());
        }
    }
}
