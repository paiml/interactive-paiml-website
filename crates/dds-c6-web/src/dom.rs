//! Browser DOM mount, interactive learner controls, `embed=1&chrome=0&alpha=1`,
//! and `SIM-BRIDGE-001` `window.__paimlSim` deterministic frame-step host (`wasm32` only).

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use wasm_bindgen::closure::Closure;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{
    Document, Element, Event, HtmlCanvasElement, IntersectionObserver, IntersectionObserverEntry,
    IntersectionObserverInit, PointerEvent, WebGlContextEvent, WheelEvent, Window,
};

use crate::webgl::WebGl2Renderer;
use crate::{
    latest_entry_intersecting, parse_embed_flags, parse_manual_step_query, parse_sim_query,
    select_bridge_canvas_index, wheel_zoom_factor, DdsC6Controller, DdsC6Preset,
};

/// Interior-mutable rAF lifecycle state stored behind an `Rc` so `raf_step` can safely check
/// epochs and clear `running`/`id` even if `RefCell<DdsC6Mount>` is temporarily borrowed.
struct RafState {
    running: Cell<bool>,
    id: Cell<Option<i32>>,
    gen: Cell<u32>,
}

impl RafState {
    fn new() -> Self {
        Self {
            running: Cell::new(false),
            id: Cell::new(None),
            gen: Cell::new(0),
        }
    }
}

#[allow(clippy::struct_excessive_bools)]
struct DdsC6Mount {
    window: Window,
    root: Element,
    canvas: HtmlCanvasElement,
    controller: DdsC6Controller,
    renderer: Option<WebGl2Renderer>,
    active_raf: Option<Closure<dyn FnMut()>>,
    retired_raf: Option<Closure<dyn FnMut()>>,
    raf_state: Rc<RafState>,
    last_tick_ms: Option<f64>,
    last_pointer: Option<(f64, f64)>,
    paused_by_context_loss: bool,
    in_view: bool,
    needs_poster_hide: bool,
    author_aria_override: bool,
    alpha_mode: bool,
    manual_step: bool,
    pending_size: Option<(u32, u32)>,
}

impl DdsC6Mount {
    fn now_ms(&self) -> f64 {
        self.window.performance().map_or(f64::NAN, |p| p.now())
    }

    fn set_poster_visible(&self, visible: bool) {
        if let Ok(Some(poster)) = self.root.query_selector("[data-sim-poster]") {
            if visible {
                let _ = poster.remove_attribute("hidden");
            } else {
                let _ = poster.set_attribute("hidden", "");
            }
        }
        if visible {
            let _ = self.canvas.set_attribute("aria-hidden", "true");
        } else {
            let _ = self.canvas.remove_attribute("aria-hidden");
        }
    }

    fn sync_toggle_button(&self) {
        if let Ok(Some(btn)) = self.root.query_selector("[data-sim-toggle]") {
            let playing = self.controller.is_playing();
            let _ = btn.set_attribute("aria-pressed", if playing { "true" } else { "false" });
            btn.set_text_content(Some(if playing { "Pause" } else { "Play" }));
        }
    }

    fn sync_scenario_button(&self) {
        if let Ok(Some(btn)) = self.root.query_selector("button[data-sim-scenario]") {
            let label = self.controller.scenario_label();
            let _ = btn.set_attribute("aria-label", label);
            let _ = btn.set_attribute("title", label);
            btn.set_text_content(Some(label));
        }
    }

    fn sync_preset_attrs(&self) {
        let _ = self
            .canvas
            .set_attribute("data-sim-preset", self.controller.preset().slug());
        if !self.author_aria_override {
            let _ = self
                .canvas
                .set_attribute("aria-label", self.controller.aria_label());
        }
    }

    fn set_text(&self, selector: &str, value: &str) {
        if let Ok(Some(el)) = self.root.query_selector(selector) {
            el.set_text_content(Some(value));
        }
    }

    fn update_readouts(&self) {
        self.set_text("[data-sim-steps]", &self.controller.steps_text());
        self.set_text("[data-sim-invariant]", &self.controller.invariant_readout());
        self.set_text("[data-sim-metric]", &self.controller.metric_readout());
    }

    fn render_current_frame(&mut self) -> bool {
        let dpr = self.window.device_pixel_ratio();
        let Some(gl) = self.renderer.as_ref() else {
            return false;
        };
        let (cam, batch) = self.controller.prepare_scene();
        if gl.render(&self.canvas, dpr, cam, batch) {
            self.controller.mark_frame_rendered();
            if self.needs_poster_hide {
                self.needs_poster_hide = false;
                self.set_poster_visible(false);
            }
            return true;
        }
        false
    }

    /// Repaint immediately for paused interactive canvases (`!raf_running`).
    /// Under `?manual_step=1` (`SIM-BRIDGE-001` deterministic headless capture), `step`, `stepTo`,
    /// `setParams`, and `setSize` update controller state and DOM readouts without auto-painting
    /// until the caller explicitly invokes `window.__paimlSim.render()`.
    fn repaint_if_idle(&mut self) {
        if !self.raf_state.running.get() && !self.manual_step {
            self.render_current_frame();
        }
    }

    fn init_renderer(&mut self) {
        if self.renderer.is_some() {
            return;
        }
        if let Ok(mut renderer) = WebGl2Renderer::new(&self.canvas, self.alpha_mode) {
            if let Some((w, h)) = self.pending_size {
                renderer.set_override_size(w, h);
            }
            self.renderer = Some(renderer);
            self.needs_poster_hide = true;
            self.controller.mark_dirty();
            if self.paused_by_context_loss && !self.controller.is_reduced_motion() {
                self.controller.play();
            }
            self.paused_by_context_loss = false;
            self.render_current_frame();
            self.sync_toggle_button();
            self.sync_scenario_button();
            self.update_readouts();
        } else {
            self.paused_by_context_loss |= self.controller.is_playing();
            self.controller.pause();
            self.needs_poster_hide = true;
            self.set_poster_visible(true);
            self.sync_toggle_button();
        }
    }

    fn stop_tick(&mut self) -> bool {
        if self.canvas.is_connected() {
            self.update_readouts();
            self.sync_toggle_button();
        }
        self.raf_state.running.set(false);
        self.last_tick_ms = None;
        false
    }

    fn cancel_pending_raf(&mut self) {
        if let Some(id) = self.raf_state.id.take() {
            let _ = self.window.cancel_animation_frame(id);
        }
        self.raf_state.running.set(false);
        self.raf_state
            .gen
            .set(self.raf_state.gen.get().wrapping_add(1));
        self.retired_raf = self.active_raf.take();
    }

    fn tick(&mut self) -> bool {
        if self.manual_step
            || !self.in_view
            || !self.canvas.is_connected()
            || self.renderer.is_none()
        {
            if !self.canvas.is_connected() {
                self.renderer = None;
            }
            return self.stop_tick();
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
        if self.controller.should_render_frame() {
            self.render_current_frame();
        }
        if self.controller.should_update_readout(now) {
            self.update_readouts();
            self.sync_toggle_button();
        }
        if !self.controller.is_playing() && !self.controller.should_render_frame() {
            return self.stop_tick();
        }
        true
    }
}

/// Automatically executed when `dds_c6_boot.js` calls `init()`.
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

fn apply_embed_attrs(document: &Document, chrome_zero: bool, alpha: bool) {
    let Some(html_el) = document.document_element() else {
        return;
    };
    if chrome_zero {
        let _ = html_el.set_attribute("data-embed-chrome", "0");
    }
    if alpha {
        let _ = html_el.set_attribute("data-embed-alpha", "1");
    }
}

/// Collect only canvases whose `data-sim-preset` belongs to `dds-c6-web` so `?sim=` never
/// hijacks canvases owned by other courses on a multi-simulation page.
fn collect_mountable_canvases(
    nodes: &web_sys::NodeList,
) -> Vec<(HtmlCanvasElement, DdsC6Preset, bool)> {
    let mut mountable = Vec::with_capacity(nodes.length() as usize);
    for i in 0..nodes.length() {
        let Some(canvas) = nodes
            .item(i)
            .and_then(|n| n.dyn_into::<HtmlCanvasElement>().ok())
        else {
            continue;
        };
        let Some(preset) = canvas
            .get_attribute("data-sim-preset")
            .and_then(|s| DdsC6Preset::from_attr(&s))
        else {
            continue;
        };
        let is_primary = canvas.get_attribute("data-sim-primary").as_deref() == Some("1");
        mountable.push((canvas, preset, is_primary));
    }
    mountable
}

fn mount_all(window: &Window, document: &Document) {
    let search = window.location().search().unwrap_or_default();
    let (embed, chrome_zero, alpha) = parse_embed_flags(&search);
    let start_manual = parse_manual_step_query(&search);
    let query_preset = parse_sim_query(&search);
    apply_embed_attrs(document, chrome_zero, alpha);

    let Ok(nodes) = document.query_selector_all("canvas[data-sim-preset]") else {
        return;
    };
    let reduced = window
        .match_media("(prefers-reduced-motion: reduce)")
        .ok()
        .flatten()
        .is_some_and(|mql| mql.matches());

    let mountable = collect_mountable_canvases(&nodes);
    let primary_flags: Vec<bool> = mountable.iter().map(|(_, _, p)| *p).collect();
    let target_idx = select_bridge_canvas_index(&primary_flags);
    for (idx, (canvas, attr, _)) in mountable.into_iter().enumerate() {
        let is_target = target_idx == Some(idx);
        let preset = if is_target {
            query_preset.unwrap_or(attr)
        } else {
            attr
        };
        // Only bind `?manual_step=1` to the bridge-targeted canvas so secondary canvases on a
        // multi-sim page remain interactive rather than freezing without a `__paimlSim` handle.
        mount_canvas(
            window,
            &canvas,
            preset,
            reduced,
            (embed, start_manual && is_target, alpha, is_target),
        );
    }
}

fn start_mount_lifecycle(
    canvas: &HtmlCanvasElement,
    mount: &Rc<RefCell<DdsC6Mount>>,
    embed: bool,
    start_manual: bool,
) {
    if embed {
        let should_run = mount.try_borrow_mut().is_ok_and(|mut inner| {
            inner.init_renderer();
            !start_manual && inner.controller.is_playing()
        });
        if should_run {
            start_raf_loop(mount);
        }
    } else {
        observe_intersection(canvas, mount);
    }
}

/// Mount one WebGL2 simulation canvas. `window.__paimlSim` (`SIM-BRIDGE-001`) is single-sim
/// scoped and attaches to the primary/first mounted canvas (`bind_bridge = true`).
fn mount_canvas(
    window: &Window,
    canvas: &HtmlCanvasElement,
    preset: DdsC6Preset,
    reduced_motion: bool,
    flags: (bool, bool, bool, bool),
) {
    let (embed, start_manual, alpha_mode, bind_bridge) = flags;
    if canvas.get_attribute("data-dds-c6-mounted").as_deref() == Some("1") {
        return;
    }
    let _ = canvas.set_attribute("data-dds-c6-mounted", "1");
    let _ = canvas.set_attribute("role", "img");
    let author_aria_override =
        canvas.has_attribute("aria-label") || canvas.has_attribute("aria-labelledby");
    if !author_aria_override {
        let _ = canvas.set_attribute("aria-label", preset.aria_label());
    }

    let root = canvas
        .closest("[data-sim-root]")
        .ok()
        .flatten()
        .or_else(|| canvas.parent_element())
        .unwrap_or_else(|| canvas.clone().into());

    let mount = Rc::new(RefCell::new(DdsC6Mount {
        window: window.clone(),
        root: root.clone(),
        canvas: canvas.clone(),
        controller: DdsC6Controller::new(preset, reduced_motion),
        renderer: None,
        active_raf: None,
        retired_raf: None,
        raf_state: Rc::new(RafState::new()),
        last_tick_ms: None,
        last_pointer: None,
        paused_by_context_loss: false,
        in_view: embed,
        needs_poster_hide: true,
        author_aria_override,
        alpha_mode,
        manual_step: start_manual,
        pending_size: None,
    }));

    if let Ok(m) = mount.try_borrow() {
        m.sync_preset_attrs();
        m.sync_toggle_button();
        m.sync_scenario_button();
        m.update_readouts();
    }

    if bind_bridge {
        expose_sim_bridge(window, &mount);
    }
    wire_reduced_motion(window, &mount);
    wire_context_events(canvas, &mount);
    wire_pointer_and_wheel(canvas, &mount);
    wire_controls(&root, &mount);
    start_mount_lifecycle(canvas, &mount, embed, start_manual);
}

fn set_bridge_prop(bridge: &js_sys::Object, name: &str, val: &JsValue) {
    let _ = js_sys::Reflect::set(bridge, &JsValue::from_str(name), val);
}

fn bind_manual_and_size(bridge: &js_sys::Object, mount: &Rc<RefCell<DdsC6Mount>>) {
    let m_manual = Rc::clone(mount);
    let set_manual = Closure::<dyn FnMut(bool)>::new(move |enabled: bool| {
        let should_resume = m_manual.try_borrow_mut().is_ok_and(|mut inner| {
            inner.manual_step = enabled;
            if enabled {
                inner.cancel_pending_raf();
                inner.update_readouts();
                false
            } else {
                inner.last_tick_ms = None;
                inner.in_view && inner.controller.is_playing()
            }
        });
        if should_resume {
            start_raf_loop(&m_manual);
        }
    });
    set_bridge_prop(bridge, "setManualStep", set_manual.as_ref());
    set_manual.forget();

    let m_size = Rc::clone(mount);
    let set_size = Closure::<dyn FnMut(u32, u32)>::new(move |w: u32, h: u32| {
        if let Ok(mut inner) = m_size.try_borrow_mut() {
            inner.pending_size = (w > 0 && h > 0).then_some((w, h));
            if let Some(gl) = inner.renderer.as_mut() {
                gl.set_override_size(w, h);
            }
            inner.controller.mark_dirty();
            inner.repaint_if_idle();
        }
    });
    set_bridge_prop(bridge, "setSize", set_size.as_ref());
    set_size.forget();
}

fn bind_params_bridge(bridge: &js_sys::Object, mount: &Rc<RefCell<DdsC6Mount>>) {
    let m_params = Rc::clone(mount);
    let set_params = Closure::<dyn FnMut(String)>::new(move |spec: String| {
        if let Ok(mut inner) = m_params.try_borrow_mut() {
            let prev = inner.controller.preset();
            inner.controller.apply_params(&spec);
            if inner.controller.preset() != prev {
                inner.sync_preset_attrs();
            }
            inner.sync_scenario_button();
            inner.update_readouts();
            inner.repaint_if_idle();
        }
    });
    set_bridge_prop(bridge, "setParams", set_params.as_ref());
    set_params.forget();
}

fn bind_steps_bridge(bridge: &js_sys::Object, mount: &Rc<RefCell<DdsC6Mount>>) {
    let m_step = Rc::clone(mount);
    let step_fn = Closure::<dyn FnMut(f64)>::new(move |dt_sec: f64| {
        if let Ok(mut inner) = m_step.try_borrow_mut() {
            inner.controller.step_deterministic(dt_sec as f32);
            inner.update_readouts();
            inner.repaint_if_idle();
        }
    });
    set_bridge_prop(bridge, "step", step_fn.as_ref());
    step_fn.forget();

    let m_step_to = Rc::clone(mount);
    let step_to_fn = Closure::<dyn FnMut(f64)>::new(move |t_sec: f64| {
        if let Ok(mut inner) = m_step_to.try_borrow_mut() {
            inner.controller.step_to(t_sec as f32);
            inner.update_readouts();
            inner.repaint_if_idle();
        }
    });
    set_bridge_prop(bridge, "stepTo", step_to_fn.as_ref());
    step_to_fn.forget();
}

fn bind_render_bridge(bridge: &js_sys::Object, mount: &Rc<RefCell<DdsC6Mount>>) {
    let m_render = Rc::clone(mount);
    let render_fn = Closure::<dyn FnMut()>::new(move || {
        if let Ok(mut inner) = m_render.try_borrow_mut() {
            if inner.renderer.is_none() {
                inner.init_renderer();
            } else {
                inner.render_current_frame();
            }
        }
    });
    set_bridge_prop(bridge, "render", render_fn.as_ref());
    set_bridge_prop(bridge, "renderFrame", render_fn.as_ref());
    render_fn.forget();
}

/// Expose `SIM-BRIDGE-001` deterministic host API on `window.__paimlSim`.
///
/// Under `manual_step=1`, rAF is stopped and handler/bridge mutations mark the controller dirty
/// without auto-painting until the caller explicitly invokes `render()` / `renderFrame()`.
fn expose_sim_bridge(window: &Window, mount: &Rc<RefCell<DdsC6Mount>>) {
    let bridge = js_sys::Object::new();
    bind_manual_and_size(&bridge, mount);
    bind_params_bridge(&bridge, mount);
    bind_steps_bridge(&bridge, mount);
    bind_render_bridge(&bridge, mount);
    let _ = js_sys::Reflect::set(window, &JsValue::from_str("__paimlSim"), &bridge);
}

fn wire_reduced_motion(window: &Window, mount: &Rc<RefCell<DdsC6Mount>>) {
    let Ok(Some(mql)) = window.match_media("(prefers-reduced-motion: reduce)") else {
        return;
    };
    let mql_cb = mql.clone();
    let m = Rc::clone(mount);
    let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
        let should_run = m.try_borrow_mut().is_ok_and(|mut inner| {
            inner.controller.set_reduced_motion(mql_cb.matches());
            inner.sync_toggle_button();
            if !inner.manual_step && inner.in_view {
                inner.render_current_frame();
            }
            inner.update_readouts();
            if inner.controller.is_playing() && !inner.manual_step && inner.in_view {
                inner.last_tick_ms = None;
                true
            } else {
                false
            }
        });
        if should_run {
            start_raf_loop(&m);
        }
    });
    let _ = mql.add_event_listener_with_callback("change", cb.as_ref().unchecked_ref());
    cb.forget();
}

fn wire_context_events(canvas: &HtmlCanvasElement, mount: &Rc<RefCell<DdsC6Mount>>) {
    let m_lost = Rc::clone(mount);
    let on_lost = Closure::<dyn FnMut(WebGlContextEvent)>::new(move |ev: WebGlContextEvent| {
        ev.prevent_default();
        if let Ok(mut inner) = m_lost.try_borrow_mut() {
            inner.paused_by_context_loss |= inner.controller.is_playing();
            inner.controller.pause();
            inner.controller.set_dragging(false);
            inner.last_pointer = None;
            inner.renderer = None;
            inner.cancel_pending_raf();
            inner.needs_poster_hide = true;
            inner.set_poster_visible(true);
            inner.sync_toggle_button();
            inner.update_readouts();
        }
    });
    let _ = canvas
        .add_event_listener_with_callback("webglcontextlost", on_lost.as_ref().unchecked_ref());
    on_lost.forget();

    let m_rest = Rc::clone(mount);
    let on_rest = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
        let should_run = m_rest.try_borrow_mut().is_ok_and(|mut inner| {
            inner.needs_poster_hide = true;
            inner.init_renderer();
            !inner.manual_step && inner.in_view && inner.controller.is_playing()
        });
        if should_run {
            start_raf_loop(&m_rest);
        }
    });
    let _ = canvas
        .add_event_listener_with_callback("webglcontextrestored", on_rest.as_ref().unchecked_ref());
    on_rest.forget();
}

fn wire_pointer_move(canvas: &HtmlCanvasElement, mount: &Rc<RefCell<DdsC6Mount>>) {
    let m_move = Rc::clone(mount);
    let on_move = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
        let Ok(mut inner) = m_move.try_borrow_mut() else {
            return;
        };
        if ev.buttons() == 0 {
            inner.last_pointer = None;
            inner.controller.set_dragging(false);
            return;
        }
        let cur = (f64::from(ev.client_x()), f64::from(ev.client_y()));
        if let Some(prev) = inner.last_pointer {
            inner.controller.orbit_camera(
                -((cur.0 - prev.0) as f32) * 0.008,
                ((cur.1 - prev.1) as f32) * 0.008,
            );
            if !inner.raf_state.running.get() && !inner.manual_step {
                inner.render_current_frame();
            }
        }
        inner.last_pointer = Some(cur);
    });
    let _ =
        canvas.add_event_listener_with_callback("pointermove", on_move.as_ref().unchecked_ref());
    on_move.forget();
}

fn wire_pointer_up_and_wheel(canvas: &HtmlCanvasElement, mount: &Rc<RefCell<DdsC6Mount>>) {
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

    let m_wheel = Rc::clone(mount);
    let on_wheel = Closure::<dyn FnMut(WheelEvent)>::new(move |ev: WheelEvent| {
        let Some(factor) = wheel_zoom_factor(ev.delta_y(), ev.ctrl_key() || ev.meta_key()) else {
            return;
        };
        ev.prevent_default();
        if let Ok(mut inner) = m_wheel.try_borrow_mut() {
            inner.controller.zoom_camera(factor);
            if !inner.raf_state.running.get() && !inner.manual_step {
                inner.render_current_frame();
            }
        }
    });
    let _ = canvas.add_event_listener_with_callback("wheel", on_wheel.as_ref().unchecked_ref());
    on_wheel.forget();
}

fn wire_pointer_and_wheel(canvas: &HtmlCanvasElement, mount: &Rc<RefCell<DdsC6Mount>>) {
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
    wire_pointer_move(canvas, mount);
    wire_pointer_up_and_wheel(canvas, mount);
}

fn wire_toggle_button(root: &Element, mount: &Rc<RefCell<DdsC6Mount>>) {
    let Ok(Some(btn)) = root.query_selector("[data-sim-toggle]") else {
        return;
    };
    let m = Rc::clone(mount);
    let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
        let should_run = m.try_borrow_mut().is_ok_and(|mut inner| {
            inner.paused_by_context_loss = false;
            inner.controller.toggle_play();
            inner.sync_toggle_button();
            inner.update_readouts();
            let active = inner.controller.is_playing() && !inner.manual_step && inner.in_view;
            if active {
                inner.last_tick_ms = None;
            }
            active
        });
        if should_run {
            start_raf_loop(&m);
        }
    });
    let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
    cb.forget();
}

fn wire_reset_button(root: &Element, mount: &Rc<RefCell<DdsC6Mount>>) {
    let Ok(Some(btn)) = root.query_selector("[data-sim-reset]") else {
        return;
    };
    let m = Rc::clone(mount);
    let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
        if let Ok(mut inner) = m.try_borrow_mut() {
            inner.paused_by_context_loss = false;
            inner.controller.reset();
            if !inner.manual_step && inner.in_view {
                inner.render_current_frame();
            }
            inner.sync_toggle_button();
            inner.sync_scenario_button();
            inner.update_readouts();
        }
    });
    let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
    cb.forget();
}

fn wire_scenario_button(root: &Element, mount: &Rc<RefCell<DdsC6Mount>>) {
    let Ok(Some(btn)) = root.query_selector("button[data-sim-scenario]") else {
        return;
    };
    let m = Rc::clone(mount);
    let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
        if let Ok(mut inner) = m.try_borrow_mut() {
            inner.controller.cycle_scenario();
            if !inner.manual_step && inner.in_view {
                inner.render_current_frame();
            }
            inner.sync_scenario_button();
            inner.update_readouts();
        }
    });
    let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
    cb.forget();
}

fn wire_controls(root: &Element, mount: &Rc<RefCell<DdsC6Mount>>) {
    wire_toggle_button(root, mount);
    wire_reset_button(root, mount);
    wire_scenario_button(root, mount);
}

fn latest_js_entry_intersecting(entries: &js_sys::Array) -> Option<bool> {
    let mut states = Vec::with_capacity(entries.length() as usize);
    for idx in 0..entries.length() {
        if let Ok(entry) = entries.get(idx).dyn_into::<IntersectionObserverEntry>() {
            states.push(entry.is_intersecting());
        }
    }
    latest_entry_intersecting(&states)
}

fn apply_intersection_visibility(
    inner: &mut DdsC6Mount,
    visible: bool,
    observer: &IntersectionObserver,
) -> bool {
    if !inner.canvas.is_connected() {
        observer.disconnect();
        inner.in_view = false;
        return false;
    }
    inner.in_view = visible;
    if !visible {
        return false;
    }
    if inner.renderer.is_none() {
        inner.init_renderer();
    }
    inner.last_tick_ms = None;
    !inner.manual_step && inner.controller.is_playing()
}

fn handle_intersection_event(
    mount: &Rc<RefCell<DdsC6Mount>>,
    entries: &js_sys::Array,
    observer: &IntersectionObserver,
) {
    let Some(visible) = latest_js_entry_intersecting(entries) else {
        return;
    };
    let should_run = mount
        .try_borrow_mut()
        .is_ok_and(|mut inner| apply_intersection_visibility(&mut inner, visible, observer));
    if should_run {
        start_raf_loop(mount);
    }
}

fn fallback_start_visible(mount: &Rc<RefCell<DdsC6Mount>>) {
    let should_run = mount.try_borrow_mut().is_ok_and(|mut inner| {
        inner.in_view = true;
        inner.init_renderer();
        !inner.manual_step && inner.controller.is_playing()
    });
    if should_run {
        start_raf_loop(mount);
    }
}

fn observe_intersection(canvas: &HtmlCanvasElement, mount: &Rc<RefCell<DdsC6Mount>>) {
    let options = IntersectionObserverInit::new();
    options.set_root_margin("200px");

    let m_cb = Rc::clone(mount);
    let callback = Closure::<dyn FnMut(js_sys::Array, IntersectionObserver)>::new(
        move |entries: js_sys::Array, observer: IntersectionObserver| {
            handle_intersection_event(&m_cb, &entries, &observer);
        },
    );

    if let Ok(observer) =
        IntersectionObserver::new_with_options(callback.as_ref().unchecked_ref(), &options)
    {
        observer.observe(canvas);
        callback.forget();
    } else {
        fallback_start_visible(mount);
    }
}

fn schedule_active_raf(m: &mut DdsC6Mount) {
    let scheduled = m.active_raf.as_ref().and_then(|cb| {
        m.window
            .request_animation_frame(cb.as_ref().unchecked_ref())
            .ok()
    });
    m.raf_state.id.set(scheduled);
    if scheduled.is_none() {
        m.raf_state.running.set(false);
        m.retired_raf = m.active_raf.take();
    }
}

/// Defer dropping the currently-executing rAF `Closure` until the next loop start so
/// `raf_step` never frees its own active closure while still on the stack.
/// Capturing only `Weak<RefCell<DdsC6Mount>>` + `Rc<RafState>` avoids rAF-closure `Rc` cycles
/// across stop/start cycles and guarantees by construction that stale-epoch callbacks never touch
/// the live `raf_id`, while a failed `try_borrow_mut()` still clears `raf_state.running` and
/// `raf_state.id` so subsequent interactions can always restart the loop.
fn raf_step(mount_weak: &Weak<RefCell<DdsC6Mount>>, raf_state: &Rc<RafState>, epoch: u32) {
    if raf_state.gen.get() != epoch {
        return;
    }
    raf_state.id.set(None);
    let Some(mount) = mount_weak.upgrade() else {
        raf_state.running.set(false);
        return;
    };
    let Ok(mut m) = mount.try_borrow_mut() else {
        raf_state.running.set(false);
        return;
    };
    if raf_state.gen.get() == epoch && m.tick() {
        schedule_active_raf(&mut m);
    } else if raf_state.gen.get() == epoch {
        raf_state.running.set(false);
        m.retired_raf = m.active_raf.take();
    }
}

fn start_raf_loop(mount: &Rc<RefCell<DdsC6Mount>>) {
    let Ok(mut m) = mount.try_borrow_mut() else {
        return;
    };
    if m.raf_state.running.get() || m.renderer.is_none() || !m.canvas.is_connected() {
        return;
    }
    m.retired_raf = None;
    m.raf_state.running.set(true);
    let epoch = m.raf_state.gen.get().wrapping_add(1);
    m.raf_state.gen.set(epoch);
    let weak = Rc::downgrade(mount);
    let raf_state = Rc::clone(&m.raf_state);
    m.active_raf = Some(Closure::new(move || {
        raf_step(&weak, &raf_state, epoch);
    }));
    schedule_active_raf(&mut m);
}
