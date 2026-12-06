//! Browser DOM mount, `IntersectionObserver`, pointer orbit/zoom, and readout
//! wiring (`wasm32` only).

use std::cell::RefCell;
use std::rc::Rc;

use wasm_bindgen::closure::Closure;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{
    Element, Event, HtmlCanvasElement, HtmlElement, IntersectionObserver,
    IntersectionObserverEntry, IntersectionObserverInit, PointerEvent, WebGlContextEvent,
    WheelEvent, Window,
};

use crate::dag::AgentsController;
use crate::webgl::WebGl2Renderer;

type RafSlot = Rc<RefCell<Option<Closure<dyn FnMut()>>>>;

struct AgentsMount {
    window: Window,
    root: Element,
    canvas: HtmlCanvasElement,
    controller: AgentsController,
    renderer: Option<WebGl2Renderer>,
    last_tick_ms: Option<f64>,
    last_pointer: Option<(f64, f64)>,
    paused_by_context_loss: bool,
    raf_running: bool,
}

impl AgentsMount {
    fn now_ms(&self) -> f64 {
        self.window.performance().map_or(0.0, |p| p.now())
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

    fn set_text(&self, selector: &str, value: &str) {
        if let Ok(Some(el)) = self.root.query_selector(selector) {
            el.set_text_content(Some(value));
        }
    }

    fn update_readouts(&self) {
        self.set_text("[data-sim-steps]", &self.controller.steps().to_string());
        self.set_text("[data-sim-invariant]", self.controller.invariant_summary());
        self.set_text(
            "[data-sim-metric]",
            &format!(
                "{} deployed \u{00b7} {:.0}% pass",
                self.controller.completed_tasks(),
                self.controller.pass_rate_pct()
            ),
        );
    }

    fn init_gl(&mut self) {
        if self.renderer.is_some() {
            return;
        }
        if let Ok(renderer) = WebGl2Renderer::new(&self.canvas) {
            self.renderer = Some(renderer);
            self.controller.mark_dirty();
            if self.paused_by_context_loss && !self.controller.is_reduced_motion() {
                self.controller.play();
            }
            self.paused_by_context_loss = false;
            self.set_poster_visible(false);
            self.sync_toggle_button();
            self.update_readouts();
        } else {
            self.controller.pause();
            self.set_poster_visible(true);
            self.sync_toggle_button();
        }
    }

    fn tick(&mut self) {
        let now = self.now_ms();
        let dt_sec = self
            .last_tick_ms
            .map_or(1.0 / 60.0, |prev| ((now - prev) * 0.001).clamp(0.0, 0.1));
        self.last_tick_ms = Some(now);

        self.controller.advance_frame(dt_sec as f32);

        if self.controller.should_render_frame() {
            if let Some(renderer) = self.renderer.as_ref() {
                let dpr = self.window.device_pixel_ratio();
                renderer.render(&self.canvas, dpr, &self.controller);
                self.controller.mark_frame_rendered();
            }
        }

        if self.controller.should_update_readout(now) {
            self.update_readouts();
            self.sync_toggle_button();
        }
    }
}

/// Automatically executed when `agents_boot.js` calls `init()`.
#[wasm_bindgen(start)]
pub fn start() {
    let Some(window) = web_sys::window() else {
        return;
    };
    let Some(document) = window.document() else {
        return;
    };
    let Ok(nodes) = document
        .query_selector_all("canvas[data-sim-preset=\"agentic_coding\"], [data-agents-canvas]")
    else {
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
        mount_canvas(&window, &canvas, reduced);
    }
}

fn mount_canvas(window: &Window, canvas: &HtmlCanvasElement, reduced_motion: bool) {
    let _ = canvas.set_attribute("role", "img");
    let _ = canvas.remove_attribute("tabindex");
    if canvas.get_attribute("aria-label").is_none()
        && canvas.get_attribute("aria-labelledby").is_none()
    {
        let _ = canvas.set_attribute(
            "aria-label",
            "Interactive 3D agentic coding orchestration DAG",
        );
    }

    let root = canvas
        .closest("[data-sim-root]")
        .ok()
        .flatten()
        .or_else(|| canvas.parent_element())
        .unwrap_or_else(|| canvas.clone().into());

    let mount = Rc::new(RefCell::new(AgentsMount {
        window: window.clone(),
        root: root.clone(),
        canvas: canvas.clone(),
        controller: AgentsController::new(reduced_motion),
        renderer: None,
        last_tick_ms: None,
        last_pointer: None,
        paused_by_context_loss: false,
        raf_running: false,
    }));

    {
        let m = mount.borrow();
        m.sync_toggle_button();
        m.update_readouts();
    }

    wire_reduced_motion(window, &mount);
    wire_context_events(canvas, &mount);
    wire_pointer_and_wheel(canvas, &mount);
    wire_controls(&root, &mount);
    observe_intersection(canvas, &mount);
}

fn wire_reduced_motion(window: &Window, mount: &Rc<RefCell<AgentsMount>>) {
    let Ok(Some(mql)) = window.match_media("(prefers-reduced-motion: reduce)") else {
        return;
    };
    let mql_cb = mql.clone();
    let m = Rc::clone(mount);
    let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
        let mut inner = m.borrow_mut();
        inner.controller.set_reduced_motion(mql_cb.matches());
        inner.sync_toggle_button();
    });
    let _ = mql.add_event_listener_with_callback("change", cb.as_ref().unchecked_ref());
    cb.forget();
}

fn wire_context_events(canvas: &HtmlCanvasElement, mount: &Rc<RefCell<AgentsMount>>) {
    let m_lost = Rc::clone(mount);
    let on_lost = Closure::<dyn FnMut(WebGlContextEvent)>::new(move |ev: WebGlContextEvent| {
        ev.prevent_default();
        let mut inner = m_lost.borrow_mut();
        inner.paused_by_context_loss = inner.controller.is_playing();
        inner.controller.pause();
        inner.renderer = None;
        inner.set_poster_visible(true);
        inner.sync_toggle_button();
    });
    let _ = canvas
        .add_event_listener_with_callback("webglcontextlost", on_lost.as_ref().unchecked_ref());
    on_lost.forget();

    let m_rest = Rc::clone(mount);
    let on_rest = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
        m_rest.borrow_mut().init_gl();
        start_raf_loop(&m_rest);
    });
    let _ = canvas
        .add_event_listener_with_callback("webglcontextrestored", on_rest.as_ref().unchecked_ref());
    on_rest.forget();
}

fn wire_pointer_and_wheel(canvas: &HtmlCanvasElement, mount: &Rc<RefCell<AgentsMount>>) {
    let m_down = Rc::clone(mount);
    let on_down = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
        let mut inner = m_down.borrow_mut();
        inner.controller.set_dragging(true);
        inner.last_pointer = Some((f64::from(ev.client_x()), f64::from(ev.client_y())));
        let _ = inner.canvas.set_pointer_capture(ev.pointer_id());
    });
    let _ =
        canvas.add_event_listener_with_callback("pointerdown", on_down.as_ref().unchecked_ref());
    on_down.forget();

    let m_move = Rc::clone(mount);
    let on_move = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
        if ev.buttons() == 0 {
            return;
        }
        let mut inner = m_move.borrow_mut();
        let cur = (f64::from(ev.client_x()), f64::from(ev.client_y()));
        if let Some(prev) = inner.last_pointer {
            let dx = (cur.0 - prev.0) as f32;
            let dy = (cur.1 - prev.1) as f32;
            inner.controller.orbit_camera(-dx * 0.008, dy * 0.008);
        }
        inner.last_pointer = Some(cur);
    });
    let _ =
        canvas.add_event_listener_with_callback("pointermove", on_move.as_ref().unchecked_ref());
    on_move.forget();

    let m_up = Rc::clone(mount);
    let on_up = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
        let mut inner = m_up.borrow_mut();
        inner.controller.set_dragging(false);
        inner.last_pointer = None;
        let _ = inner.canvas.release_pointer_capture(ev.pointer_id());
    });
    let _ = canvas.add_event_listener_with_callback("pointerup", on_up.as_ref().unchecked_ref());
    let _ =
        canvas.add_event_listener_with_callback("pointercancel", on_up.as_ref().unchecked_ref());
    on_up.forget();

    let m_wheel = Rc::clone(mount);
    let on_wheel = Closure::<dyn FnMut(WheelEvent)>::new(move |ev: WheelEvent| {
        ev.prevent_default();
        let factor = if ev.delta_y() > 0.0 { 1.10 } else { 1.0 / 1.10 };
        m_wheel.borrow_mut().controller.zoom_camera(factor);
    });
    let _ = canvas.add_event_listener_with_callback("wheel", on_wheel.as_ref().unchecked_ref());
    on_wheel.forget();
}

fn wire_controls(root: &Element, mount: &Rc<RefCell<AgentsMount>>) {
    if let Ok(Some(btn)) = root.query_selector("[data-sim-toggle]") {
        let m = Rc::clone(mount);
        let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            let mut inner = m.borrow_mut();
            inner.controller.toggle_play();
            inner.sync_toggle_button();
        });
        let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    if let Ok(Some(btn)) = root.query_selector("[data-sim-reset]") {
        let m = Rc::clone(mount);
        let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            let mut inner = m.borrow_mut();
            inner.controller.reset();
            inner.sync_toggle_button();
            inner.update_readouts();
        });
        let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    if let Ok(Some(btn)) = root.query_selector("[data-sim-inject-fail]") {
        let m = Rc::clone(mount);
        let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            m.borrow_mut().controller.inject_hydrogen_fail();
        });
        let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
        cb.forget();
    }
}

fn observe_intersection(canvas: &HtmlCanvasElement, mount: &Rc<RefCell<AgentsMount>>) {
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
                m_cb.borrow_mut().init_gl();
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
        mount.borrow_mut().init_gl();
        start_raf_loop(mount);
    }
}

fn start_raf_loop(mount: &Rc<RefCell<AgentsMount>>) {
    {
        let mut m = mount.borrow_mut();
        if m.raf_running || m.renderer.is_none() {
            return;
        }
        m.raf_running = true;
    }

    let slot: RafSlot = Rc::new(RefCell::new(None));
    let slot_inner = Rc::clone(&slot);
    let mount_inner = Rc::clone(mount);

    *slot.borrow_mut() = Some(Closure::new(move || {
        mount_inner.borrow_mut().tick();
        let win = mount_inner.borrow().window.clone();
        if let Some(cb) = slot_inner.borrow().as_ref() {
            let _ = win.request_animation_frame(cb.as_ref().unchecked_ref());
        }
    }));

    let win = mount.borrow().window.clone();
    let cb_ref = slot.borrow();
    if let Some(cb) = cb_ref.as_ref() {
        let _ = win.request_animation_frame(cb.as_ref().unchecked_ref());
    }
    drop(cb_ref);
}
