//! Browser DOM host for `games3d-web` (`wasm32` only).
//!
//! Handles dynamic `getComputedStyle` palette resolution, scoped keyboard focus on `[data-sim-root]`,
//! `Escape`/`blur`/`visibilitychange` input clearing, `prefers-reduced-motion`, `IntersectionObserver`,
//! `webglcontextlost`/`webglcontextrestored`, and `is_connected()`-bounded RAF.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use js_sys::{Function, Promise, Reflect};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{
    Document, Element, Event, HtmlCanvasElement, HtmlElement, IntersectionObserver,
    IntersectionObserverEntry, IntersectionObserverInit, KeyboardEvent, PointerEvent,
    WebGlContextEvent, Window,
};

use crate::webgl::WebGl2Renderer;
use crate::{DragDirs, DragTracker, Games3dController, Games3dPreset, Palette, SpecialKey};

type RafSlot = Rc<RefCell<Option<Closure<dyn FnMut()>>>>;

struct Games3dMount {
    window: Window,
    document: Document,
    root: Element,
    canvas: HtmlCanvasElement,
    controller: Games3dController,
    renderer: Option<WebGl2Renderer>,
    drag: DragTracker,
    touch_btns: Vec<(Element, Rc<Cell<Option<i32>>>)>,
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
        (5, &["--coral", "--stripe-orange"]),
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

impl Games3dMount {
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
        self.set_text("[data-sim-steps]", &self.controller.steps().to_string());
        self.set_text("[data-sim-invariant]", &self.controller.invariant_readout());
        self.set_text("[data-sim-metric]", &self.controller.metric_readout());
    }

    fn render_current_frame(&mut self) -> bool {
        let dpr = self.window.device_pixel_ratio();
        let Some(gl) = self.renderer.as_ref() else {
            return false;
        };
        let (aspect, scale) = gl.sync_viewport(&self.canvas, dpr);
        let pal = *self.controller.palette();
        let batch = self.controller.prepare_scene(aspect);
        if gl.render(&pal, scale, batch) {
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
        if let Ok(renderer) = WebGl2Renderer::new(&self.canvas) {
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
        if let Some(id) = self.drag.clear() {
            release_ptr_capture(&self.canvas, id);
        }
        self.last_tick_ms = None;
        clear_touch_active(&self.touch_btns);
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
                .map_or(1.0 / 60.0, |prev| ((now - prev) * 0.001).clamp(0.0, 0.05));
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

/// Automatically executed when `games3d_boot.js` calls `init()`.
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
        "canvas[data-sim-preset=\"battlezone_3d\"], ",
        "canvas[data-sim-preset=\"battlezone-3d\"], ",
        "canvas[data-sim-preset=\"tempest_3d\"], ",
        "canvas[data-sim-preset=\"tempest-3d\"], ",
        "canvas[data-sim-preset=\"star_raiders_3d\"], ",
        "canvas[data-sim-preset=\"star-raiders-3d\"]"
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
            .and_then(|s| Games3dPreset::from_attr(&s))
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
    preset: Games3dPreset,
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

    let mut controller = Games3dController::new(preset, reduced_motion);
    controller.set_palette(resolve_palette(window, document, &root));

    let mount = Rc::new(RefCell::new(Games3dMount {
        window: window.clone(),
        document: document.clone(),
        root: root.clone(),
        canvas: canvas.clone(),
        controller,
        renderer: None,
        drag: DragTracker::default(),
        touch_btns: Vec::new(),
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
    wire_controls(document, &root, &mount);
    observe_intersection(canvas, &mount);
}

fn wire_reduced_motion(window: &Window, mount: &Rc<RefCell<Games3dMount>>) {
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

fn wire_context_events(canvas: &HtmlCanvasElement, mount: &Rc<RefCell<Games3dMount>>) {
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

fn handle_escape_key(inner: &mut Games3dMount) {
    if inner.document.fullscreen_element().is_none()
        && inner.root.class_list().contains("is-fullscreen")
    {
        let _ = inner.root.class_list().remove_1("is-fullscreen");
        sync_fullscreen_ui(&inner.document, &inner.root);
        inner.render_current_frame();
    }
    inner.clear_input_state();
    if let Ok(el) = inner.root.clone().dyn_into::<HtmlElement>() {
        let _ = el.blur();
    }
}

fn process_key_event(inner: &mut Games3dMount, ev: &KeyboardEvent, pressed: bool) {
    let key = ev.key();
    let code = ev.code();
    let owns = root_owns_focus(&inner.document, &inner.root);
    let out = inner.controller.handle_key(&key, &code, pressed);
    if pressed && out.is_escape {
        handle_escape_key(inner);
        return;
    }
    if pressed && owns && out.should_prevent_default {
        ev.prevent_default();
    }
    if pressed && out.special == SpecialKey::Pause {
        inner.last_tick_ms = None;
        inner.sync_toggle_button();
        inner.update_readouts();
    }
    if out.is_game_key || (pressed && out.special == SpecialKey::ModeToggle) {
        inner.sync_scenario_button();
        inner.update_readouts();
    }
}

fn attach_key_listener(
    root: &Element,
    mount: &Rc<RefCell<Games3dMount>>,
    ev_name: &str,
    pressed: bool,
) {
    let m = Rc::clone(mount);
    let cb = Closure::<dyn FnMut(KeyboardEvent)>::new(move |ev: KeyboardEvent| {
        if ev.ctrl_key() || ev.meta_key() || ev.alt_key() || is_interactive_target(&ev) {
            return;
        }
        if let Ok(mut inner) = m.try_borrow_mut() {
            process_key_event(&mut inner, &ev, pressed);
        }
    });
    let _ = root.add_event_listener_with_callback(ev_name, cb.as_ref().unchecked_ref());
    cb.forget();
}

fn attach_clear_listener(
    target: &web_sys::EventTarget,
    mount: &Rc<RefCell<Games3dMount>>,
    ev_name: &str,
) {
    let m = Rc::clone(mount);
    let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
        if let Ok(mut inner) = m.try_borrow_mut() {
            inner.clear_input_state();
        }
    });
    let _ = target.add_event_listener_with_callback(ev_name, cb.as_ref().unchecked_ref());
    cb.forget();
}

fn attach_canvas_focus_listener(
    canvas: &HtmlCanvasElement,
    mount: &Rc<RefCell<Games3dMount>>,
    ev_name: &str,
) {
    let m_click = Rc::clone(mount);
    let on_focus = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
        if let Ok(inner) = m_click.try_borrow() {
            if let Ok(el) = inner.root.clone().dyn_into::<HtmlElement>() {
                let _ = el.focus();
            }
        }
    });
    let _ = canvas.add_event_listener_with_callback(ev_name, on_focus.as_ref().unchecked_ref());
    on_focus.forget();
}

fn handle_canvas_ptr_down(inner: &mut Games3dMount, root: &Element, ev: &PointerEvent) {
    if ev.pointer_type() == "touch" {
        ev.prevent_default();
    }
    if let Ok(el) = root.clone().dyn_into::<HtmlElement>() {
        let _ = el.focus();
    }
    let id = ev.pointer_id();
    if inner
        .drag
        .begin(id, f64::from(ev.client_x()), f64::from(ev.client_y()))
    {
        let _ = inner.canvas.set_pointer_capture(id);
    }
}

fn handle_canvas_ptr_move(inner: &mut Games3dMount, ev: &PointerEvent) {
    let axes = inner.controller.preset().drag_axes();
    if let Some(dirs) = inner.drag.update(
        ev.pointer_id(),
        f64::from(ev.client_x()),
        f64::from(ev.client_y()),
        axes,
    ) {
        ev.prevent_default();
        inner.controller.apply_drag_dirs(dirs);
        inner.sync_scenario_button();
    }
}

fn handle_canvas_ptr_up(inner: &mut Games3dMount, ev: &PointerEvent) {
    let id = ev.pointer_id();
    release_ptr_capture(&inner.canvas, id);
    if inner.drag.end(id) {
        inner.controller.apply_drag_dirs(DragDirs::default());
    }
}

fn wire_canvas_drag(root: &Element, canvas: &HtmlCanvasElement, mount: &Rc<RefCell<Games3dMount>>) {
    let m_down = Rc::clone(mount);
    let root_down = root.clone();
    let on_down = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
        if let Ok(mut inner) = m_down.try_borrow_mut() {
            handle_canvas_ptr_down(&mut inner, &root_down, &ev);
        }
    });
    let _ =
        canvas.add_event_listener_with_callback("pointerdown", on_down.as_ref().unchecked_ref());
    on_down.forget();

    let m_move = Rc::clone(mount);
    let on_move = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
        if let Ok(mut inner) = m_move.try_borrow_mut() {
            handle_canvas_ptr_move(&mut inner, &ev);
        }
    });
    let _ =
        canvas.add_event_listener_with_callback("pointermove", on_move.as_ref().unchecked_ref());
    on_move.forget();

    for ev_name in ["pointerup", "pointercancel"] {
        let m_up = Rc::clone(mount);
        let on_up = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
            if let Ok(mut inner) = m_up.try_borrow_mut() {
                handle_canvas_ptr_up(&mut inner, &ev);
            }
        });
        let _ = canvas.add_event_listener_with_callback(ev_name, on_up.as_ref().unchecked_ref());
        on_up.forget();
    }
}

fn wire_focus_and_keys(
    window: &Window,
    document: &Document,
    root: &Element,
    canvas: &HtmlCanvasElement,
    mount: &Rc<RefCell<Games3dMount>>,
) {
    // Clicking <canvas> programmatically focuses [data-sim-root] (<canvas> itself stays non-focusable).
    wire_canvas_drag(root, canvas, mount);
    attach_canvas_focus_listener(canvas, mount, "click");

    let m_resize = Rc::clone(mount);
    let on_resize = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
        if let Ok(mut inner) = m_resize.try_borrow_mut() {
            if inner.canvas.is_connected() {
                inner.render_current_frame();
            }
        }
    });
    let _ = window.add_event_listener_with_callback("resize", on_resize.as_ref().unchecked_ref());
    on_resize.forget();

    attach_key_listener(root, mount, "keydown", true);
    attach_key_listener(root, mount, "keyup", false);

    // Clear held_keys on blur of both [data-sim-root] and window, and visibilitychange on document.
    attach_clear_listener(root.as_ref(), mount, "blur");
    attach_clear_listener(window.as_ref(), mount, "blur");
    attach_clear_listener(document.as_ref(), mount, "visibilitychange");
}

fn release_ptr_capture(el: &Element, id: i32) {
    if el.has_pointer_capture(id) {
        let _ = el.release_pointer_capture(id);
    }
}

fn clear_touch_active(btns: &[(Element, Rc<Cell<Option<i32>>>)]) {
    for (el, ptr) in btns {
        if let Some(id) = ptr.take() {
            release_ptr_capture(el, id);
        }
        let _ = el.class_list().remove_1("is-active");
    }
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

fn wire_touch_button(
    btn: &Element,
    key_name: String,
    mount: &Rc<RefCell<Games3dMount>>,
) -> Rc<Cell<Option<i32>>> {
    let active_ptr = Rc::new(Cell::new(None::<i32>));

    let m_down = Rc::clone(mount);
    let btn_down = btn.clone();
    let ptr_down = Rc::clone(&active_ptr);
    let key_down = key_name.clone();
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
            let out = inner.controller.handle_key(&key_down, &key_down, true);
            if out.is_game_key {
                inner.sync_scenario_button();
            }
        }
    });
    let _ = btn.add_event_listener_with_callback("pointerdown", on_down.as_ref().unchecked_ref());
    on_down.forget();

    let m_rel = Rc::clone(mount);
    let btn_rel = btn.clone();
    let ptr_rel = Rc::clone(&active_ptr);
    let on_rel = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
        let id = ev.pointer_id();
        if ptr_rel.get() == Some(id) {
            ev.prevent_default();
            ptr_rel.set(None);
            release_ptr_capture(&btn_rel, id);
            let _ = btn_rel.class_list().remove_1("is-active");
            if let Ok(mut inner) = m_rel.try_borrow_mut() {
                let _ = inner.controller.handle_key(&key_name, &key_name, false);
            }
        }
    });
    for ev_name in ["pointerup", "pointercancel", "pointerleave"] {
        let _ = btn.add_event_listener_with_callback(ev_name, on_rel.as_ref().unchecked_ref());
    }
    on_rel.forget();
    active_ptr
}

fn wire_touch_pad(
    root: &Element,
    mount: &Rc<RefCell<Games3dMount>>,
) -> Vec<(Element, Rc<Cell<Option<i32>>>)> {
    let mut tracked = Vec::new();
    let Ok(nodes) = root.query_selector_all("[data-touch-key]") else {
        return tracked;
    };
    for i in 0..nodes.length() {
        let Some(btn) = nodes.item(i).and_then(|n| n.dyn_into::<Element>().ok()) else {
            continue;
        };
        let Some(key_name) = btn.get_attribute("data-touch-key") else {
            continue;
        };
        if !key_name.is_empty() {
            let ptr = wire_touch_button(&btn, key_name, mount);
            tracked.push((btn, ptr));
        }
    }
    tracked
}

fn wire_fullscreen_escape(document: &Document, mount: &Rc<RefCell<Games3dMount>>) {
    let m_esc = Rc::clone(mount);
    let on_esc = Closure::<dyn FnMut(KeyboardEvent)>::new(move |ev: KeyboardEvent| {
        if ev.key() == "Escape" || ev.code() == "Escape" {
            if let Ok(mut inner) = m_esc.try_borrow_mut() {
                if inner.document.fullscreen_element().is_none()
                    && inner.root.class_list().contains("is-fullscreen")
                {
                    handle_escape_key(&mut inner);
                }
            }
        }
    });
    let _ = document.add_event_listener_with_callback("keydown", on_esc.as_ref().unchecked_ref());
    on_esc.forget();
}

fn toggle_fullscreen_state(inner: &mut Games3dMount, noop_cb: &Closure<dyn FnMut(JsValue)>) {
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
    inner.render_current_frame();
}

fn handle_fullscreen_change(inner: &mut Games3dMount) {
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
    inner.render_current_frame();
}

fn wire_fullscreen(document: &Document, root: &Element, mount: &Rc<RefCell<Games3dMount>>) {
    let noop_cb = Closure::<dyn FnMut(JsValue)>::new(|_: JsValue| {});

    if let Ok(Some(btn)) = root.query_selector("[data-sim-fullscreen]") {
        let m = Rc::clone(mount);
        let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            if let Ok(mut inner) = m.try_borrow_mut() {
                toggle_fullscreen_state(&mut inner, &noop_cb);
            }
        });
        let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
        cb.forget();
    }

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

fn wire_controls(document: &Document, root: &Element, mount: &Rc<RefCell<Games3dMount>>) {
    let touch_btns = wire_touch_pad(root, mount);
    if let Ok(mut inner) = mount.try_borrow_mut() {
        inner.touch_btns = touch_btns;
    }
    wire_fullscreen(document, root, mount);
    if let Ok(Some(btn)) = root.query_selector("[data-sim-toggle]") {
        let m = Rc::clone(mount);
        let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            if let Ok(mut inner) = m.try_borrow_mut() {
                inner.controller.toggle_play();
                inner.last_tick_ms = None;
                inner.sync_toggle_button();
                inner.update_readouts();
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
                if let Ok(el) = inner.root.clone().dyn_into::<HtmlElement>() {
                    let _ = el.focus();
                }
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
                if let Ok(el) = inner.root.clone().dyn_into::<HtmlElement>() {
                    let _ = el.focus();
                }
            }
        });
        let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
        cb.forget();
    }
}

fn observe_intersection(canvas: &HtmlCanvasElement, mount: &Rc<RefCell<Games3dMount>>) {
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

fn schedule_raf(mount: &Rc<RefCell<Games3dMount>>, slot: &RafSlot) {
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

fn raf_step(mount: &Rc<RefCell<Games3dMount>>, slot: &RafSlot, epoch: u32) {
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

fn start_raf_loop(mount: &Rc<RefCell<Games3dMount>>) {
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
