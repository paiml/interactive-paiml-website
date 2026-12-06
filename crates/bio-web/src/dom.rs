//! Browser DOM mount, RAF loop, control wiring, and readouts (`wasm32` only).

use std::cell::RefCell;
use std::rc::Rc;

use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, Element, Event, HtmlCanvasElement, HtmlElement, Window};

use crate::render::render_canvas;
use crate::sim::{BioController, BioPreset};

type RafSlot = Rc<RefCell<Option<Closure<dyn FnMut()>>>>;

struct BioMount {
    window: Window,
    root: Element,
    canvas: HtmlCanvasElement,
    ctx: CanvasRenderingContext2d,
    controller: BioController,
    last_tick_ms: Option<f64>,
    poster_hidden: bool,
    raf_running: bool,
}

impl BioMount {
    fn now_ms(&self) -> f64 {
        let raw = self.window.performance().map_or(0.0, |p| p.now());
        if raw.is_finite() {
            raw
        } else {
            0.0
        }
    }

    fn hide_poster_once(&mut self) {
        if self.poster_hidden {
            return;
        }
        if let Ok(Some(poster)) = self.root.query_selector("[data-sim-poster]") {
            if let Ok(el) = poster.dyn_into::<HtmlElement>() {
                let _ = el.style().set_property("display", "none");
            }
        }
        let _ = self.canvas.style().set_property("visibility", "visible");
        self.poster_hidden = true;
    }

    fn sync_toggle_button(&self) {
        if let Ok(Some(btn)) = self.root.query_selector("[data-sim-toggle]") {
            let playing = self.controller.is_playing();
            let _ = btn.set_attribute("aria-pressed", if playing { "true" } else { "false" });
            btn.set_text_content(Some(if playing { "Pause" } else { "Play" }));
        }
    }

    fn sync_scenario_button(&self) {
        if let Ok(Some(btn)) = self.root.query_selector("[data-sim-scenario]") {
            let label = self.controller.scenario_label();
            let _ = btn.set_attribute("aria-label", label);
            let _ = btn.set_attribute("title", label);
            btn.set_text_content(Some(label));
        }
    }

    fn set_text(&self, selector: &str, value: &str) {
        if let Ok(Some(el)) = self.root.query_selector(selector) {
            el.set_text_content(Some(value));
        }
    }

    fn update_readouts(&self) {
        self.set_text("[data-sim-steps]", &self.controller.steps().to_string());
        self.set_text("[data-sim-invariant]", &self.controller.invariant_text());
        self.set_text("[data-sim-metric]", &self.controller.metric_text());
    }

    fn render_now(&mut self) {
        let dpr = self.window.device_pixel_ratio();
        if render_canvas(&self.canvas, &self.ctx, dpr, &self.controller) {
            self.controller.mark_rendered();
            self.hide_poster_once();
        }
    }

    fn tick(&mut self) {
        let now = self.now_ms();
        let dt_sec = self.last_tick_ms.map_or(1.0 / 60.0, |prev| {
            let delta = (now - prev) * 0.001;
            if delta.is_finite() {
                delta.clamp(0.0, 0.1)
            } else {
                1.0 / 60.0
            }
        });
        self.last_tick_ms = Some(now);

        if !self.controller.is_playing() && !self.controller.should_render() {
            return;
        }

        self.controller.advance_frame(dt_sec);

        if self.controller.should_render() {
            self.render_now();
        }
        if self.controller.should_update_readout(now) {
            self.update_readouts();
            self.sync_toggle_button();
        }
    }
}

fn prefers_reduced_motion(window: &Window) -> bool {
    window
        .match_media("(prefers-reduced-motion: reduce)")
        .ok()
        .flatten()
        .is_some_and(|mql| mql.matches())
}

fn find_root_container(canvas: &HtmlCanvasElement) -> Element {
    canvas
        .closest("[data-sim-root]")
        .ok()
        .flatten()
        .or_else(|| canvas.parent_element())
        .unwrap_or_else(|| canvas.clone().into())
}

fn start_raf_loop(mount: &Rc<RefCell<BioMount>>) {
    let Ok(mut guard) = mount.try_borrow_mut() else {
        return;
    };
    if guard.raf_running {
        return;
    }
    guard.raf_running = true;
    let window = guard.window.clone();
    drop(guard);

    let slot: RafSlot = Rc::new(RefCell::new(None));
    let slot_cb = Rc::clone(&slot);
    let mount_cb = Rc::clone(mount);
    let raf_window = window.clone();

    let closure = Closure::wrap(Box::new(move || {
        let keep_going = mount_cb.try_borrow_mut().map_or(true, |mut state| {
            if state.canvas.is_connected() {
                state.tick();
                true
            } else {
                state.raf_running = false;
                false
            }
        });
        if keep_going {
            if let Ok(slot_guard) = slot_cb.try_borrow() {
                if let Some(cb) = slot_guard.as_ref() {
                    let _ = raf_window.request_animation_frame(cb.as_ref().unchecked_ref());
                }
            }
        } else if let Ok(mut slot_guard) = slot_cb.try_borrow_mut() {
            *slot_guard = None;
        }
    }) as Box<dyn FnMut()>);

    let _ = window.request_animation_frame(closure.as_ref().unchecked_ref());
    if let Ok(mut slot_guard) = slot.try_borrow_mut() {
        *slot_guard = Some(closure);
    };
}

fn wire_button<F: FnMut(&mut BioMount) + 'static>(
    root: &Element,
    selector: &str,
    mount: &Rc<RefCell<BioMount>>,
    mut action: F,
) {
    let Ok(Some(btn)) = root.query_selector(selector) else {
        return;
    };
    let mount_cb = Rc::clone(mount);
    let handler = Closure::wrap(Box::new(move |_ev: Event| {
        if let Ok(mut state) = mount_cb.try_borrow_mut() {
            action(&mut state);
            state.render_now();
            state.update_readouts();
            state.sync_toggle_button();
            state.sync_scenario_button();
        }
    }) as Box<dyn FnMut(Event)>);
    let _ = btn.add_event_listener_with_callback("click", handler.as_ref().unchecked_ref());
    handler.forget();
}

fn mount_single(window: &Window, canvas: HtmlCanvasElement, preset: BioPreset) {
    if canvas.get_attribute("data-bio-mounted").as_deref() == Some("1") {
        return;
    }
    let Ok(Some(ctx_obj)) = canvas.get_context("2d") else {
        return;
    };
    let Ok(ctx) = ctx_obj.dyn_into::<CanvasRenderingContext2d>() else {
        return;
    };

    let _ = canvas.set_attribute("data-bio-mounted", "1");
    let root = find_root_container(&canvas);
    let reduced = prefers_reduced_motion(window);
    let controller = BioController::new(preset, reduced);

    let mount = Rc::new(RefCell::new(BioMount {
        window: window.clone(),
        root: root.clone(),
        canvas,
        ctx,
        controller,
        last_tick_ms: None,
        poster_hidden: false,
        raf_running: false,
    }));

    wire_button(&root, "[data-sim-toggle]", &mount, |s| {
        s.controller.toggle_play();
    });
    wire_button(&root, "[data-sim-reset]", &mount, |s| {
        s.controller.reset();
    });
    wire_button(&root, "[data-sim-scenario]", &mount, |s| {
        s.controller.next_scenario();
    });

    if let Ok(mut state) = mount.try_borrow_mut() {
        state.render_now();
        state.update_readouts();
        state.sync_toggle_button();
        state.sync_scenario_button();
    }
    start_raf_loop(&mount);
}

/// Discover and mount all `canvas[data-sim-preset]` matching the 3 bio presets.
pub fn mount_all() {
    let Some(window) = web_sys::window() else {
        return;
    };
    let Some(document) = window.document() else {
        return;
    };
    let selector = "canvas[data-sim-preset=\"dna_alignment\"], canvas[data-sim-preset=\"pkpd_dosing\"], canvas[data-sim-preset=\"enzyme_kinetics\"]";
    let Ok(nodes) = document.query_selector_all(selector) else {
        return;
    };

    for idx in 0..nodes.length() {
        let Some(node) = nodes.item(idx) else {
            continue;
        };
        let Ok(canvas) = node.dyn_into::<HtmlCanvasElement>() else {
            continue;
        };
        let Some(preset) = canvas
            .get_attribute("data-sim-preset")
            .and_then(|s| BioPreset::from_attr(&s))
        else {
            continue;
        };
        mount_single(&window, canvas, preset);
    }
}
