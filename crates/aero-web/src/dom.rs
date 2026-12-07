//! Browser DOM mount, `IntersectionObserver`, pointer/wheel interaction,
//! RAF lifecycle, and readout wiring (`wasm32` only).
//!
//! Uses `try_borrow_mut()` in every callback and halts RAF immediately if
//! `!canvas.is_connected()`.

use std::cell::RefCell;
use std::rc::Rc;

use wasm_bindgen::closure::Closure;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{
    Document, Element, Event, HtmlCanvasElement, HtmlElement, IntersectionObserver,
    IntersectionObserverEntry, IntersectionObserverInit, PointerEvent, WebGlContextEvent,
    WheelEvent, Window,
};

use crate::canvas2d::Canvas2dRenderer;
use crate::webgl::WebGl2Renderer;
use crate::{AeroController, Preset};

type RafSlot = Rc<RefCell<Option<Closure<dyn FnMut()>>>>;

enum Renderer {
    WebGl2(WebGl2Renderer),
    Canvas2d(Canvas2dRenderer),
}

struct AeroMount {
    window: Window,
    document: Document,
    root: Element,
    canvas: HtmlCanvasElement,
    controller: AeroController,
    renderer: Option<Renderer>,
    last_tick_ms: Option<f64>,
    last_pointer: Option<(f64, f64)>,
    paused_by_context_loss: bool,
    raf_running: bool,
    needs_poster_hide: bool,
    raf_gen: u32,
}

impl AeroMount {
    fn now_ms(&self) -> f64 {
        self.window.performance().map_or(f64::NAN, |p| p.now())
    }

    fn set_poster_visible(&self, visible: bool) {
        if let Ok(Some(poster)) = self.root.query_selector("[data-sim-poster]") {
            if let Ok(el) = poster.dyn_into::<HtmlElement>() {
                let _ = el
                    .style()
                    .set_property("display", if visible { "" } else { "none" });
            }
        }
        let _ = self
            .canvas
            .style()
            .set_property("visibility", if visible { "hidden" } else { "visible" });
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
            btn.set_text_content(Some(self.controller.scenario_label()));
        }
    }

    fn sync_speed_button(&self) {
        if let Ok(Some(btn)) = self.root.query_selector("[data-sim-speed]") {
            btn.set_text_content(Some(self.controller.speed_label()));
        }
    }

    fn set_text(&self, selector: &str, value: &str) {
        if let Ok(Some(el)) = self.root.query_selector(selector) {
            el.set_text_content(Some(value));
        }
    }

    fn update_readouts(&self) {
        self.set_text("[data-sim-steps]", &self.controller.steps().to_string());
        self.set_text("[data-sim-invariant]", &self.controller.invariant_readout());
        self.set_text("[data-sim-metric]", &self.controller.metric_readout());
    }

    fn init_renderer(&mut self) {
        if self.renderer.is_some() {
            return;
        }
        let res = if self.controller.preset().is_3d() {
            WebGl2Renderer::new(&self.canvas).map(Renderer::WebGl2)
        } else {
            Canvas2dRenderer::new(&self.document, &self.canvas).map(Renderer::Canvas2d)
        };
        if let Ok(r) = res {
            self.renderer = Some(r);
            self.needs_poster_hide = true;
            self.controller.mark_dirty();
            if self.paused_by_context_loss && !self.controller.is_reduced_motion() {
                self.controller.play();
            }
            self.paused_by_context_loss = false;
            self.sync_toggle_button();
            self.sync_scenario_button();
            self.sync_speed_button();
            self.update_readouts();
        } else {
            self.controller.pause();
            self.needs_poster_hide = true;
            self.set_poster_visible(true);
            self.sync_toggle_button();
        }
    }

    fn render_current_frame(&mut self) -> bool {
        let dpr = self.window.device_pixel_ratio();
        match self.renderer.as_ref() {
            Some(Renderer::WebGl2(gl)) => {
                if let Some((cam, batch)) = self.controller.prepare_3d_scene() {
                    gl.render(&self.canvas, dpr, cam, batch);
                    self.controller.mark_frame_rendered();
                    return true;
                }
            }
            Some(Renderer::Canvas2d(c2d)) => {
                if let Some(sim) = self.controller.fluid_sim_mut() {
                    c2d.render(&self.canvas, dpr, sim);
                    self.controller.mark_frame_rendered();
                    return true;
                }
            }
            None => {}
        }
        false
    }

    fn tick(&mut self) -> bool {
        if !self.canvas.is_connected() {
            self.renderer = None;
            self.raf_running = false;
            return false;
        }
        if self.renderer.is_none() {
            self.raf_running = false;
            return false;
        }

        let now = self.now_ms();
        let dt_sec = if now.is_finite() {
            let dt = self
                .last_tick_ms
                .map_or(1.0 / 60.0, |prev| ((now - prev) * 0.001).clamp(0.0, 0.1));
            self.last_tick_ms = Some(now);
            dt
        } else {
            1.0 / 60.0
        };

        self.controller.advance_frame(dt_sec as f32);

        if self.controller.should_render_frame()
            && self.render_current_frame()
            && self.needs_poster_hide
        {
            self.needs_poster_hide = false;
            self.set_poster_visible(false);
        }

        if self.controller.should_update_readout(now) {
            self.update_readouts();
            self.sync_toggle_button();
        }
        true
    }
}

/// Automatically executed when `aero_boot.js` calls `init()`.
#[wasm_bindgen(start)]
pub fn start() {
    let Some(window) = web_sys::window() else {
        return;
    };
    let Some(document) = window.document() else {
        return;
    };

    if document.ready_state() == "loading" {
        let doc_cb = document.clone();
        let on_ready = Closure::once(move |_ev: Event| {
            mount_all(&window, &doc_cb);
        });
        let _ = document.add_event_listener_with_callback(
            "DOMContentLoaded",
            on_ready.as_ref().unchecked_ref(),
        );
        on_ready.forget();
    } else {
        mount_all(&window, &document);
    }
}

fn mount_all(window: &Window, document: &Document) {
    let selector = concat!(
        "canvas[data-sim-preset=\"rocket_ascent_3d\"], ",
        "canvas[data-sim-preset=\"boids_swarm_3d\"], ",
        "canvas[data-sim-preset=\"fluid_vortex_2d\"]"
    );
    let Ok(nodes) = document.query_selector_all(selector) else {
        return;
    };

    let reduced = window
        .match_media("(prefers-reduced-motion: reduce)")
        .ok()
        .flatten()
        .is_some_and(|mql| mql.matches());

    for i in 0..nodes.length() {
        let Some(canvas) = nodes
            .item(i)
            .and_then(|n| n.dyn_into::<HtmlCanvasElement>().ok())
        else {
            continue;
        };
        let Some(preset) = canvas
            .get_attribute("data-sim-preset")
            .and_then(|s| Preset::from_attr(&s))
        else {
            continue;
        };
        mount_canvas(window, document, &canvas, preset, reduced);
    }
}

fn mount_canvas(
    window: &Window,
    document: &Document,
    canvas: &HtmlCanvasElement,
    preset: Preset,
    reduced_motion: bool,
) {
    if canvas.get_attribute("data-aero-mounted").as_deref() == Some("1") {
        return;
    }
    let _ = canvas.set_attribute("data-aero-mounted", "1");
    let _ = canvas.set_attribute("role", "img");
    let _ = canvas.remove_attribute("tabindex");
    if canvas.get_attribute("aria-label").is_none()
        && canvas.get_attribute("aria-labelledby").is_none()
    {
        let _ = canvas.set_attribute("aria-label", preset.aria_label());
    }

    let root = canvas
        .closest("[data-sim-root]")
        .ok()
        .flatten()
        .or_else(|| canvas.parent_element())
        .unwrap_or_else(|| canvas.clone().into());

    let mount = Rc::new(RefCell::new(AeroMount {
        window: window.clone(),
        document: document.clone(),
        root: root.clone(),
        canvas: canvas.clone(),
        controller: AeroController::new(preset, reduced_motion),
        renderer: None,
        last_tick_ms: None,
        last_pointer: None,
        paused_by_context_loss: false,
        raf_running: false,
        needs_poster_hide: true,
        raf_gen: 0,
    }));

    if let Ok(m) = mount.try_borrow() {
        m.sync_toggle_button();
        m.sync_scenario_button();
        m.sync_speed_button();
        m.update_readouts();
    }

    wire_reduced_motion(window, &mount);
    if preset.is_3d() {
        wire_context_events(canvas, &mount);
    }
    wire_pointer_and_wheel(canvas, &mount, preset.is_3d());
    wire_controls(&root, &mount);
    observe_intersection(canvas, &mount);
}

fn wire_reduced_motion(window: &Window, mount: &Rc<RefCell<AeroMount>>) {
    let Ok(Some(mql)) = window.match_media("(prefers-reduced-motion: reduce)") else {
        return;
    };
    let mql_cb = mql.clone();
    let m = Rc::clone(mount);
    let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
        if let Ok(mut inner) = m.try_borrow_mut() {
            inner.controller.set_reduced_motion(mql_cb.matches());
            inner.sync_toggle_button();
        }
    });
    let _ = mql.add_event_listener_with_callback("change", cb.as_ref().unchecked_ref());
    cb.forget();
}

fn wire_context_events(canvas: &HtmlCanvasElement, mount: &Rc<RefCell<AeroMount>>) {
    let m_lost = Rc::clone(mount);
    let on_lost = Closure::<dyn FnMut(WebGlContextEvent)>::new(move |ev: WebGlContextEvent| {
        ev.prevent_default();
        if let Ok(mut inner) = m_lost.try_borrow_mut() {
            inner.paused_by_context_loss = inner.controller.is_playing();
            inner.controller.pause();
            inner.renderer = None;
            inner.raf_running = false;
            inner.raf_gen = inner.raf_gen.wrapping_add(1);
            inner.needs_poster_hide = true;
            inner.set_poster_visible(true);
            inner.sync_toggle_button();
        }
    });
    let _ = canvas
        .add_event_listener_with_callback("webglcontextlost", on_lost.as_ref().unchecked_ref());
    on_lost.forget();

    let m_rest = Rc::clone(mount);
    let on_rest = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
        if let Ok(mut inner) = m_rest.try_borrow_mut() {
            inner.needs_poster_hide = true;
            inner.init_renderer();
        }
        start_raf_loop(&m_rest);
    });
    let _ = canvas
        .add_event_listener_with_callback("webglcontextrestored", on_rest.as_ref().unchecked_ref());
    on_rest.forget();
}

fn wire_pointer_and_wheel(canvas: &HtmlCanvasElement, mount: &Rc<RefCell<AeroMount>>, is_3d: bool) {
    let m_down = Rc::clone(mount);
    let on_down = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
        if let Ok(mut inner) = m_down.try_borrow_mut() {
            inner.controller.set_dragging(true);
            inner.last_pointer = Some((f64::from(ev.client_x()), f64::from(ev.client_y())));
            let _ = inner.canvas.set_pointer_capture(ev.pointer_id());
        }
    });
    let _ =
        canvas.add_event_listener_with_callback("pointerdown", on_down.as_ref().unchecked_ref());
    on_down.forget();

    let m_move = Rc::clone(mount);
    let on_move = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
        if ev.buttons() == 0 {
            return;
        }
        if let Ok(mut inner) = m_move.try_borrow_mut() {
            let cur = (f64::from(ev.client_x()), f64::from(ev.client_y()));
            if let Some(prev) = inner.last_pointer {
                let dx = (cur.0 - prev.0) as f32;
                let dy = (cur.1 - prev.1) as f32;
                if is_3d {
                    inner.controller.orbit_camera(-dx * 0.008, dy * 0.008);
                } else {
                    let rect = inner.canvas.get_bounding_client_rect();
                    let nx = ((cur.0 - rect.left()) / rect.width().max(1.0)) as f32;
                    let ny = ((cur.1 - rect.top()) / rect.height().max(1.0)) as f32;
                    inner
                        .controller
                        .inject_fluid_impulse(nx, ny, dx * 0.08, dy * 0.08);
                }
            }
            inner.last_pointer = Some(cur);
        }
    });
    let _ =
        canvas.add_event_listener_with_callback("pointermove", on_move.as_ref().unchecked_ref());
    on_move.forget();

    let m_up = Rc::clone(mount);
    let on_up = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
        if let Ok(mut inner) = m_up.try_borrow_mut() {
            inner.controller.set_dragging(false);
            inner.last_pointer = None;
            let _ = inner.canvas.release_pointer_capture(ev.pointer_id());
        }
    });
    let _ = canvas.add_event_listener_with_callback("pointerup", on_up.as_ref().unchecked_ref());
    let _ =
        canvas.add_event_listener_with_callback("pointercancel", on_up.as_ref().unchecked_ref());
    on_up.forget();

    if is_3d {
        let m_wheel = Rc::clone(mount);
        let on_wheel = Closure::<dyn FnMut(WheelEvent)>::new(move |ev: WheelEvent| {
            ev.prevent_default();
            let factor = if ev.delta_y() > 0.0 { 1.10 } else { 1.0 / 1.10 };
            if let Ok(mut inner) = m_wheel.try_borrow_mut() {
                inner.controller.zoom_camera(factor);
            }
        });
        let _ = canvas.add_event_listener_with_callback("wheel", on_wheel.as_ref().unchecked_ref());
        on_wheel.forget();
    }
}

fn wire_controls(root: &Element, mount: &Rc<RefCell<AeroMount>>) {
    if let Ok(Some(btn)) = root.query_selector("[data-sim-toggle]") {
        let m = Rc::clone(mount);
        let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            if let Ok(mut inner) = m.try_borrow_mut() {
                inner.controller.toggle_play();
                inner.sync_toggle_button();
            }
        });
        let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    if let Ok(Some(btn)) = root.query_selector("[data-sim-reset]") {
        let m = Rc::clone(mount);
        let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            if let Ok(mut inner) = m.try_borrow_mut() {
                inner.controller.reset();
                inner.sync_toggle_button();
                inner.sync_scenario_button();
                inner.sync_speed_button();
                inner.update_readouts();
            }
        });
        let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    if let Ok(Some(btn)) = root.query_selector("[data-sim-scenario]") {
        let m = Rc::clone(mount);
        let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            if let Ok(mut inner) = m.try_borrow_mut() {
                inner.controller.cycle_scenario();
                inner.sync_scenario_button();
                inner.update_readouts();
            }
        });
        let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    if let Ok(Some(btn)) = root.query_selector("[data-sim-speed]") {
        let m = Rc::clone(mount);
        let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            if let Ok(mut inner) = m.try_borrow_mut() {
                inner.controller.cycle_speed();
                inner.sync_speed_button();
                inner.update_readouts();
            }
        });
        let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
        cb.forget();
    }
}

fn observe_intersection(canvas: &HtmlCanvasElement, mount: &Rc<RefCell<AeroMount>>) {
    let options = IntersectionObserverInit::new();
    options.set_root_margin("200px");

    let m_cb = Rc::clone(mount);
    let callback = Closure::<dyn FnMut(js_sys::Array, IntersectionObserver)>::new(
        move |entries: js_sys::Array, observer: IntersectionObserver| {
            let mut hit = false;
            for idx in 0..entries.length() {
                if let Ok(entry) = entries.get(idx).dyn_into::<IntersectionObserverEntry>() {
                    if entry.is_intersecting() {
                        hit = true;
                        break;
                    }
                }
            }
            if hit {
                observer.disconnect();
                if let Ok(mut inner) = m_cb.try_borrow_mut() {
                    inner.init_renderer();
                }
                start_raf_loop(&m_cb);
            }
        },
    );

    if let Ok(observer) =
        IntersectionObserver::new_with_options(callback.as_ref().unchecked_ref(), &options)
    {
        observer.observe(canvas);
        callback.forget();
    } else {
        if let Ok(mut inner) = mount.try_borrow_mut() {
            inner.init_renderer();
        }
        start_raf_loop(mount);
    }
}

fn schedule_raf(mount: &Rc<RefCell<AeroMount>>, slot: &RafSlot) {
    let Ok(m) = mount.try_borrow() else {
        return;
    };
    let Ok(cb_ref) = slot.try_borrow() else {
        return;
    };
    if let Some(cb) = cb_ref.as_ref() {
        let _ = m
            .window
            .request_animation_frame(cb.as_ref().unchecked_ref());
    }
}

fn raf_step(mount: &Rc<RefCell<AeroMount>>, slot: &RafSlot, epoch: u32) {
    let keep_going = match mount.try_borrow_mut() {
        Ok(mut m) => m.raf_gen == epoch && m.tick(),
        Err(_) => true,
    };
    if !keep_going {
        if let Ok(mut m) = mount.try_borrow_mut() {
            if m.raf_gen == epoch {
                m.raf_running = false;
            }
        }
        if let Ok(mut s) = slot.try_borrow_mut() {
            *s = None;
        }
        return;
    }
    schedule_raf(mount, slot);
}

fn start_raf_loop(mount: &Rc<RefCell<AeroMount>>) {
    let epoch = {
        let Ok(mut m) = mount.try_borrow_mut() else {
            return;
        };
        if m.raf_running || m.renderer.is_none() || !m.canvas.is_connected() {
            return;
        }
        m.raf_running = true;
        m.raf_gen = m.raf_gen.wrapping_add(1);
        m.raf_gen
    };

    let slot: RafSlot = Rc::new(RefCell::new(None));
    let slot_inner = Rc::clone(&slot);
    let mount_inner = Rc::clone(mount);

    if let Ok(mut guard) = slot.try_borrow_mut() {
        *guard = Some(Closure::new(move || {
            raf_step(&mount_inner, &slot_inner, epoch);
        }));
    }
    schedule_raf(mount, &slot);
}
