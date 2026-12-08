//! Browser DOM host for `dracula3d-web` (`wasm32` only).
//!
//! Handles `getComputedStyle` palette resolution (`--coral -> --stripe-pink -> --stripe-orange`,
//! `--green -> --stripe-green`, `--blue -> --stripe-blue`), scoped `[data-sim-root]` focus & keys,
//! `Ctrl`/`Meta`/`Alt` guard, `Escape`/`blur`/`visibilitychange` clearing, `prefers-reduced-motion`,
//! `IntersectionObserver`, `webglcontextlost`/`webglcontextrestored`, `Canvas2D` fallback, and
//! `is_connected()`-bounded RAF.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use js_sys::{Function, Promise, Reflect};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{
    Document, Element, Event, EventTarget, HtmlCanvasElement, HtmlElement, IntersectionObserver,
    IntersectionObserverEntry, IntersectionObserverInit, KeyboardEvent, PointerEvent,
    WebGlContextEvent, Window,
};

use crate::webgl::ActiveRenderer;
use crate::{DraculaController, DraculaPreset, Palette};

type RafSlot = Rc<RefCell<Option<Closure<dyn FnMut()>>>>;

struct DraculaMount {
    window: Window,
    document: Document,
    root: Element,
    canvas: HtmlCanvasElement,
    controller: DraculaController,
    renderer: Option<ActiveRenderer>,
    last_tick_ms: Option<f64>,
    paused_by_context_loss: bool,
    raf_running: bool,
    needs_poster_hide: bool,
    raf_gen: u32,
}

fn read_css_prop(window: &Window, el: Option<&Element>, prop: &str) -> Option<String> {
    let target = el?;
    let style = window.get_computed_style(target).ok().flatten()?;
    let val = style.get_property_value(prop).ok()?;
    let trimmed = val.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn resolve_palette(window: &Window, document: &Document, root: &Element) -> Palette {
    let doc_el = document.document_element();
    let slots: [(usize, &[&str]); 7] = [
        (0, &["--bg-ground"]),
        (1, &["--border-subtle"]),
        (2, &["--accent"]),
        (3, &["--green", "--stripe-green"]),
        (4, &["--blue", "--stripe-blue"]),
        (5, &["--coral", "--stripe-pink", "--stripe-orange"]),
        (6, &["--text-primary"]),
    ];
    let mut pal = Palette::default();
    for (slot, props) in slots {
        for prop in props {
            let val = read_css_prop(window, Some(root), prop)
                .or_else(|| read_css_prop(window, doc_el.as_ref(), prop));
            if let Some(raw) = val {
                if pal.apply_css_slot(slot, &raw) {
                    break;
                }
            }
        }
    }
    pal
}

impl DraculaMount {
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
        if let Ok(Some(btn)) = self.root.query_selector("button[data-sim-scenario]") {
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
        self.set_text(
            "[data-sim-steps]",
            &crate::math3d::fmt_u64(self.controller.game.steps),
        );
        self.set_text(
            "[data-sim-invariant]",
            &self.controller.game.invariant_readout(),
        );
        self.set_text("[data-sim-metric]", &self.controller.game.metric_readout());
    }

    fn render_current_frame(&mut self) -> bool {
        let dpr = self.window.device_pixel_ratio();
        let Some(renderer) = self.renderer.as_ref() else {
            return false;
        };
        let (aspect, w, h) = renderer.sync_viewport(&self.canvas, dpr);
        let pal = self.controller.palette;
        let batch = self.controller.prepare_scene(aspect);
        if renderer.render(&pal, w, h, batch) {
            self.controller.mark_frame_rendered();
            if self.needs_poster_hide {
                self.needs_poster_hide = false;
                self.set_poster_visible(false);
            }
            return true;
        }
        false
    }

    fn init_renderer(&mut self) {
        if self.renderer.is_some() {
            return;
        }
        let pal = resolve_palette(&self.window, &self.document, &self.root);
        self.controller.set_palette(pal);
        if let Some(renderer) = ActiveRenderer::init(&self.canvas) {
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
            self.controller.pause();
            self.needs_poster_hide = true;
            self.set_poster_visible(true);
            self.sync_toggle_button();
        }
    }

    fn clear_input_state(&mut self) {
        self.controller.clear_input();
        self.last_tick_ms = None;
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
            let dt = self.last_tick_ms.map_or(1.0 / 60.0, |prev| {
                crate::math3d::clamp_f64((now - prev) * 0.001, 0.0, 0.05)
            });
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
            self.sync_scenario_button();
        }
        true
    }
}

/// Automatically executed when `dracula3d_boot.js` calls `init()`.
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
        "canvas[data-sim-preset=\"dracula_boss_3d\"], ",
        "canvas[data-sim-preset=\"dracula-boss-3d\"]"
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
            .and_then(|s| DraculaPreset::from_attr(&s))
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
    preset: DraculaPreset,
    reduced_motion: bool,
) {
    if canvas.get_attribute("data-games-mounted").as_deref() == Some("1") {
        return;
    }
    let _ = canvas.set_attribute("data-games-mounted", "1");
    let _ = canvas.set_attribute("role", "img");
    let _ = canvas.set_attribute("tabindex", "0");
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

    let mut controller = DraculaController::new(preset, reduced_motion);
    controller.set_palette(resolve_palette(window, document, &root));

    let mount = Rc::new(RefCell::new(DraculaMount {
        window: window.clone(),
        document: document.clone(),
        root: root.clone(),
        canvas: canvas.clone(),
        controller,
        renderer: None,
        last_tick_ms: None,
        paused_by_context_loss: false,
        raf_running: false,
        needs_poster_hide: true,
        raf_gen: 0,
    }));

    if let Ok(m) = mount.try_borrow() {
        m.sync_toggle_button();
        m.sync_scenario_button();
        m.update_readouts();
    }

    wire_reduced_motion(window, &mount);
    wire_context_events(canvas, &mount);
    wire_focus_and_keys(window, document, &root, canvas, &mount);
    wire_resize(window, &mount);
    wire_controls(document, &root, &mount);
    observe_intersection(canvas, &mount);
}

fn wire_reduced_motion(window: &Window, mount: &Rc<RefCell<DraculaMount>>) {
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

fn wire_context_events(canvas: &HtmlCanvasElement, mount: &Rc<RefCell<DraculaMount>>) {
    let m_lost = Rc::clone(mount);
    let on_lost = Closure::<dyn FnMut(WebGlContextEvent)>::new(move |ev: WebGlContextEvent| {
        ev.prevent_default();
        if let Ok(mut inner) = m_lost.try_borrow_mut() {
            inner.paused_by_context_loss |= inner.controller.is_playing();
            inner.controller.pause();
            inner.clear_input_state();
            if let Some(ref mut r) = inner.renderer {
                r.mark_context_lost();
            }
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

fn is_interactive_target(ev: &KeyboardEvent) -> bool {
    let Some(target) = ev.target() else {
        return false;
    };
    let Ok(el) = target.dyn_into::<Element>() else {
        return false;
    };
    el.closest("button, input, textarea, select, a, summary")
        .ok()
        .flatten()
        .is_some()
}

fn root_owns_focus(document: &Document, root: &Element) -> bool {
    document
        .active_element()
        .is_some_and(|active| active == *root || root.contains(Some(&active)))
}

fn apply_key_event(inner: &mut DraculaMount, ev: &KeyboardEvent, pressed: bool) {
    let owns = root_owns_focus(&inner.document, &inner.root);
    let out = inner
        .controller
        .handle_key(&ev.key(), &ev.code(), pressed, ev.repeat());
    if pressed && out.effect == crate::KeyEffect::Escape {
        inner.clear_input_state();
        if let Some(active) = inner.document.active_element() {
            if let Ok(el) = active.dyn_into::<HtmlElement>() {
                let _ = el.blur();
            }
        }
        return;
    }
    if pressed && owns && out.should_prevent_default {
        ev.prevent_default();
    }
    apply_key_effect(inner, out.effect);
}

fn apply_key_effect(inner: &mut DraculaMount, effect: crate::KeyEffect) {
    match effect {
        crate::KeyEffect::ModeChanged => inner.sync_scenario_button(),
        crate::KeyEffect::ActionTaken => {
            inner.last_tick_ms = None;
            inner.sync_toggle_button();
            inner.update_readouts();
        }
        crate::KeyEffect::None | crate::KeyEffect::Escape => {}
    }
}

fn attach_key_listener(
    root: &Element,
    mount: &Rc<RefCell<DraculaMount>>,
    ev_name: &str,
    pressed: bool,
) {
    let m = Rc::clone(mount);
    let cb = Closure::<dyn FnMut(KeyboardEvent)>::new(move |ev: KeyboardEvent| {
        if ev.ctrl_key() || ev.meta_key() || ev.alt_key() || is_interactive_target(&ev) {
            return;
        }
        if let Ok(mut inner) = m.try_borrow_mut() {
            apply_key_event(&mut inner, &ev, pressed);
        }
    });
    let _ = root.add_event_listener_with_callback(ev_name, cb.as_ref().unchecked_ref());
    cb.forget();
}

fn attach_clear_listener(target: &EventTarget, mount: &Rc<RefCell<DraculaMount>>, ev_name: &str) {
    let m = Rc::clone(mount);
    let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
        if let Ok(mut inner) = m.try_borrow_mut() {
            inner.clear_input_state();
        }
    });
    let _ = target.add_event_listener_with_callback(ev_name, cb.as_ref().unchecked_ref());
    cb.forget();
}

fn attach_focus_listener(
    canvas: &HtmlCanvasElement,
    mount: &Rc<RefCell<DraculaMount>>,
    ev_name: &str,
) {
    let m_click = Rc::clone(mount);
    let on_focus = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
        if let Ok(inner) = m_click.try_borrow() {
            let _ = inner.canvas.focus();
        }
    });
    let _ = canvas.add_event_listener_with_callback(ev_name, on_focus.as_ref().unchecked_ref());
    on_focus.forget();
}

fn wire_resize(window: &Window, mount: &Rc<RefCell<DraculaMount>>) {
    let m = Rc::clone(mount);
    let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
        if let Ok(mut inner) = m.try_borrow_mut() {
            inner.controller.mark_dirty();
            inner.render_current_frame();
        }
    });
    let _ = window.add_event_listener_with_callback("resize", cb.as_ref().unchecked_ref());
    cb.forget();
}

fn wire_focus_and_keys(
    window: &Window,
    document: &Document,
    root: &Element,
    canvas: &HtmlCanvasElement,
    mount: &Rc<RefCell<DraculaMount>>,
) {
    // Clicking <canvas> focuses [data-sim-root] while keeping AI running.
    attach_focus_listener(canvas, mount, "pointerdown");
    attach_focus_listener(canvas, mount, "click");

    attach_key_listener(root, mount, "keydown", true);
    attach_key_listener(root, mount, "keyup", false);

    attach_clear_listener(root.as_ref(), mount, "blur");
    attach_clear_listener(window.as_ref(), mount, "blur");
    attach_clear_listener(document.as_ref(), mount, "visibilitychange");
}

fn invoke_async_void(target: &JsValue, method: &str, noop_cb: &Closure<dyn FnMut(JsValue)>) {
    if let Ok(val) = Reflect::get(target, &JsValue::from_str(method)) {
        if let Ok(func) = val.dyn_into::<Function>() {
            if let Ok(res) = func.call0(target) {
                if let Ok(prom) = res.dyn_into::<Promise>() {
                    let _ = prom.then2(noop_cb, noop_cb);
                }
            }
        }
    }
}

fn is_fullscreen_active(doc: &Document, root: &Element) -> bool {
    doc.fullscreen_element().is_some_and(|el| el == *root)
        || root.class_list().contains("is-fullscreen")
}

fn sync_fullscreen_ui(doc: &Document, root: &Element) {
    let active = is_fullscreen_active(doc, root);
    if let Ok(Some(btn)) = root.query_selector("[data-sim-fullscreen]") {
        let _ = btn.set_attribute("aria-pressed", if active { "true" } else { "false" });
        btn.set_text_content(Some(if active {
            "Exit Fullscreen"
        } else {
            "Fullscreen"
        }));
    }
}

fn toggle_fullscreen_state(inner: &mut DraculaMount, noop_cb: &Closure<dyn FnMut(JsValue)>) {
    if is_fullscreen_active(&inner.document, &inner.root) {
        let _ = inner.root.class_list().remove_1("is-fullscreen");
        if inner.document.fullscreen_element().is_some() {
            invoke_async_void(inner.document.as_ref(), "exitFullscreen", noop_cb);
        }
    } else {
        let _ = inner.root.class_list().add_1("is-fullscreen");
        if inner.document.fullscreen_enabled() {
            invoke_async_void(inner.root.as_ref(), "requestFullscreen", noop_cb);
        }
    }
    sync_fullscreen_ui(&inner.document, &inner.root);
    inner.controller.mark_dirty();
    inner.render_current_frame();
}

fn handle_fullscreen_change(inner: &mut DraculaMount) {
    if inner
        .document
        .fullscreen_element()
        .is_some_and(|el| el == inner.root)
    {
        let _ = inner.root.class_list().add_1("is-fullscreen");
    } else if inner.document.fullscreen_element().is_none() {
        let _ = inner.root.class_list().remove_1("is-fullscreen");
    }
    sync_fullscreen_ui(&inner.document, &inner.root);
    inner.controller.mark_dirty();
    inner.render_current_frame();
}

fn wire_fullscreen_click(root: &Element, mount: &Rc<RefCell<DraculaMount>>) {
    let Ok(Some(btn)) = root.query_selector("[data-sim-fullscreen]") else {
        return;
    };
    let noop_cb = Closure::<dyn FnMut(JsValue)>::new(|_: JsValue| {});
    let m = Rc::clone(mount);
    let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
        if let Ok(mut inner) = m.try_borrow_mut() {
            toggle_fullscreen_state(&mut inner, &noop_cb);
        }
    });
    let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
    cb.forget();
}

fn wire_fullscreen_escape(document: &Document, mount: &Rc<RefCell<DraculaMount>>) {
    let m_esc = Rc::clone(mount);
    let on_esc = Closure::<dyn FnMut(KeyboardEvent)>::new(move |ev: KeyboardEvent| {
        if ev.key() != "Escape" && ev.code() != "Escape" {
            return;
        }
        let Ok(mut inner) = m_esc.try_borrow_mut() else {
            return;
        };
        if inner.document.fullscreen_element().is_none()
            && inner.root.class_list().contains("is-fullscreen")
        {
            let _ = inner.root.class_list().remove_1("is-fullscreen");
            sync_fullscreen_ui(&inner.document, &inner.root);
            inner.controller.mark_dirty();
            inner.render_current_frame();
        }
    });
    let _ = document.add_event_listener_with_callback("keydown", on_esc.as_ref().unchecked_ref());
    on_esc.forget();
}

fn wire_fullscreen(document: &Document, root: &Element, mount: &Rc<RefCell<DraculaMount>>) {
    wire_fullscreen_click(root, mount);
    let m_fs = Rc::clone(mount);
    let on_fs = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
        if let Ok(mut inner) = m_fs.try_borrow_mut() {
            handle_fullscreen_change(&mut inner);
        }
    });
    let _ = document
        .add_event_listener_with_callback("fullscreenchange", on_fs.as_ref().unchecked_ref());
    on_fs.forget();
    wire_fullscreen_escape(document, mount);
}

fn wire_touch_down(
    btn: &Element,
    key_name: String,
    active_ptr: &Rc<Cell<Option<i32>>>,
    mount: &Rc<RefCell<DraculaMount>>,
) {
    let m_down = Rc::clone(mount);
    let btn_down = btn.clone();
    let ptr_down = Rc::clone(active_ptr);
    let on_down = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
        ev.prevent_default();
        if ptr_down.get().is_some() {
            return;
        }
        let id = ev.pointer_id();
        ptr_down.set(Some(id));
        let _ = btn_down.set_pointer_capture(id);
        let _ = btn_down.class_list().add_1("is-active");
        if let Ok(mut inner) = m_down.try_borrow_mut() {
            if inner
                .controller
                .handle_key(&key_name, &key_name, true, false)
                .should_prevent_default
            {
                inner.sync_scenario_button();
            }
        }
    });
    let _ = btn.add_event_listener_with_callback("pointerdown", on_down.as_ref().unchecked_ref());
    on_down.forget();
}

fn wire_touch_release(
    btn: &Element,
    key_name: String,
    active_ptr: &Rc<Cell<Option<i32>>>,
    mount: &Rc<RefCell<DraculaMount>>,
) {
    let m_rel = Rc::clone(mount);
    let btn_rel = btn.clone();
    let ptr_rel = Rc::clone(active_ptr);
    let on_rel = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
        let id = ev.pointer_id();
        if ptr_rel.get() != Some(id) {
            return;
        }
        ev.prevent_default();
        ptr_rel.set(None);
        if btn_rel.has_pointer_capture(id) {
            let _ = btn_rel.release_pointer_capture(id);
        }
        let _ = btn_rel.class_list().remove_1("is-active");
        if let Ok(mut inner) = m_rel.try_borrow_mut() {
            let _ = inner
                .controller
                .handle_key(&key_name, &key_name, false, false);
        }
    });
    for ev_name in ["pointerup", "pointercancel", "pointerleave"] {
        let _ = btn.add_event_listener_with_callback(ev_name, on_rel.as_ref().unchecked_ref());
    }
    on_rel.forget();
}

fn wire_touch_button(btn: &Element, key_name: String, mount: &Rc<RefCell<DraculaMount>>) {
    let active_ptr = Rc::new(Cell::new(None::<i32>));
    wire_touch_down(btn, key_name.clone(), &active_ptr, mount);
    wire_touch_release(btn, key_name, &active_ptr, mount);
}

fn wire_touch_pad(root: &Element, mount: &Rc<RefCell<DraculaMount>>) {
    let Ok(nodes) = root.query_selector_all(crate::TOUCH_KEY_SELECTOR) else {
        return;
    };
    for i in 0..nodes.length() {
        let Some(btn) = nodes.item(i).and_then(|n| n.dyn_into::<Element>().ok()) else {
            continue;
        };
        let key_name = btn.get_attribute(crate::TOUCH_KEY_ATTR).unwrap_or_default();
        if !key_name.is_empty() {
            wire_touch_button(&btn, key_name, mount);
        }
    }
}

fn wire_controls(document: &Document, root: &Element, mount: &Rc<RefCell<DraculaMount>>) {
    wire_fullscreen(document, root, mount);
    wire_touch_pad(root, mount);
    if let Ok(Some(btn)) = root.query_selector("[data-sim-toggle]") {
        let m = Rc::clone(mount);
        let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            if let Ok(mut inner) = m.try_borrow_mut() {
                inner.controller.toggle_play();
                inner.last_tick_ms = None;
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
                inner.last_tick_ms = None;
                inner.render_current_frame();
                inner.sync_toggle_button();
                inner.sync_scenario_button();
                inner.update_readouts();
            }
        });
        let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    if let Ok(Some(btn)) = root.query_selector("button[data-sim-scenario]") {
        let m = Rc::clone(mount);
        let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            if let Ok(mut inner) = m.try_borrow_mut() {
                inner.controller.toggle_human_mode();
                inner.render_current_frame();
                inner.sync_scenario_button();
                inner.update_readouts();
            }
        });
        let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
        cb.forget();
    }
}

fn entries_intersect(entries: &js_sys::Array) -> bool {
    (0..entries.length()).any(|idx| {
        entries
            .get(idx)
            .dyn_into::<IntersectionObserverEntry>()
            .is_ok_and(|entry| entry.is_intersecting())
    })
}

fn boot_mounted_renderer(mount: &Rc<RefCell<DraculaMount>>) {
    if let Ok(mut inner) = mount.try_borrow_mut() {
        inner.init_renderer();
    }
    start_raf_loop(mount);
}

fn observe_intersection(canvas: &HtmlCanvasElement, mount: &Rc<RefCell<DraculaMount>>) {
    let options = IntersectionObserverInit::new();
    options.set_root_margin("200px");

    let m_cb = Rc::clone(mount);
    let callback = Closure::<dyn FnMut(js_sys::Array, IntersectionObserver)>::new(
        move |entries: js_sys::Array, observer: IntersectionObserver| {
            if entries_intersect(&entries) {
                observer.disconnect();
                boot_mounted_renderer(&m_cb);
            }
        },
    );

    if let Ok(observer) =
        IntersectionObserver::new_with_options(callback.as_ref().unchecked_ref(), &options)
    {
        observer.observe(canvas);
        callback.forget();
    } else {
        boot_mounted_renderer(mount);
    }
}

fn schedule_raf(mount: &Rc<RefCell<DraculaMount>>, slot: &RafSlot) {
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

fn stop_raf_epoch(mount: &Rc<RefCell<DraculaMount>>, slot: &RafSlot, epoch: u32) {
    if let Ok(mut m) = mount.try_borrow_mut() {
        if m.raf_gen == epoch {
            m.raf_running = false;
        }
    }
    if let Ok(mut s) = slot.try_borrow_mut() {
        *s = None;
    }
}

fn raf_step(mount: &Rc<RefCell<DraculaMount>>, slot: &RafSlot, epoch: u32) {
    let keep_going = mount
        .try_borrow_mut()
        .map_or(true, |mut m| m.raf_gen == epoch && m.tick());
    if keep_going {
        schedule_raf(mount, slot);
    } else {
        stop_raf_epoch(mount, slot, epoch);
    }
}

fn start_raf_loop(mount: &Rc<RefCell<DraculaMount>>) {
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
