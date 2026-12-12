//! Browser DOM, getComputedStyle palette, scoped focus/keyboard lifecycle, and RAF host (`wasm32`).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use js_sys::{Function, Promise, Reflect};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{
    Document, Element, Event, HtmlCanvasElement, HtmlElement, IntersectionObserver,
    IntersectionObserverEntry, KeyboardEvent, PointerEvent, Window,
};

use crate::bridge::{export_target_index, BridgeState, EXPORT_TARGET_ATTR};
use crate::common::{parse_css_color, DragDirs, DragTracker, GamePreset, Palette};
use crate::render::Canvas2dRenderer;
use crate::sim::GamesController;

type RafCb = Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>>;

struct MountedSim {
    window: Window,
    doc: Document,
    scope: Element,
    canvas: HtmlCanvasElement,
    ctrl: GamesController,
    renderer: Canvas2dRenderer,
    drag: DragTracker,
    touch_btns: Vec<(Element, Rc<Cell<Option<i32>>>)>,
    poster_el: Option<Element>,
    toggle_btn: Option<Element>,
    scenario_btn: Option<Element>,
    fullscreen_btn: Option<Element>,
    steps_el: Option<Element>,
    inv_el: Option<Element>,
    metric_el: Option<Element>,
    visible: bool,
    last_ts: Option<f64>,
    /// Manual-step state; `Some` only for the export-target canvas (`window.__paimlSim`).
    bridge: Option<BridgeState>,
}

impl MountedSim {
    fn bridge_manual(&self) -> bool {
        self.bridge.is_some_and(|b| b.manual)
    }

    fn set_bridge_manual(&mut self, on: bool) {
        if let Some(b) = self.bridge.as_mut() {
            b.set_manual(on);
        }
    }

    fn set_bridge_size(&mut self, w: u32, h: u32) {
        if let Some(b) = self.bridge.as_mut() {
            b.set_size(w, h);
        }
    }

    fn step_bridge(&mut self, dt: f64) -> u32 {
        let Some(b) = self.bridge.as_mut() else {
            return 0;
        };
        let count = b.step(dt);
        if count > 0 {
            self.ctrl.advance_frame(dt);
        }
        count
    }

    fn sync_readouts(&self) {
        if let Some(el) = &self.steps_el {
            el.set_text_content(Some(&self.ctrl.game.steps().to_string()));
        }
        if let Some(el) = &self.inv_el {
            el.set_text_content(Some(&self.ctrl.game.invariant_text()));
        }
        if let Some(el) = &self.metric_el {
            el.set_text_content(Some(&self.ctrl.game.metric_text(self.ctrl.ai_mode)));
        }
    }

    fn sync_buttons(&self) {
        if let Some(btn) = &self.toggle_btn {
            let playing = self.ctrl.is_playing();
            btn.set_text_content(Some(if playing { "Pause" } else { "Play" }));
            let _ = btn.set_attribute("aria-pressed", if playing { "true" } else { "false" });
        }
        if let Some(btn) = &self.scenario_btn {
            btn.set_text_content(Some(self.ctrl.scenario_label()));
        }
    }

    fn sync_ui(&mut self, force: bool, now_ms: f64) {
        if !force && !self.ctrl.should_update_readout(now_ms) {
            return;
        }
        self.sync_readouts();
        self.sync_buttons();
    }

    fn render(&mut self) {
        let dpr = self.window.device_pixel_ratio();
        match self.bridge.and_then(|b| b.size) {
            Some((w, h)) => {
                self.renderer
                    .render_at(&self.canvas, f64::from(w), f64::from(h), dpr, &self.ctrl);
            }
            None => self.renderer.render(&self.canvas, dpr, &self.ctrl),
        }
        if let Some(poster) = &self.poster_el {
            let _ = poster.set_attribute("hidden", "");
            let _ = poster.set_attribute("style", "display:none");
        }
        self.ctrl.mark_rendered();
    }
}

fn resolve_palette(window: &Window, doc: &Document, scope: &Element) -> Palette {
    let target = doc.document_element().unwrap_or_else(|| scope.clone());
    let Ok(Some(style)) = window.get_computed_style(&target) else {
        return Palette::default();
    };
    let read = |var: &str, fallback| {
        style
            .get_property_value(var)
            .ok()
            .and_then(|v| parse_css_color(&v))
            .unwrap_or(fallback)
    };
    let d = Palette::default();
    Palette {
        bg_ground: read("--bg-ground", d.bg_ground),
        bg_surface: read("--bg-surface", d.bg_surface),
        border_subtle: read("--border-subtle", d.border_subtle),
        text_primary: read("--text-primary", d.text_primary),
        text_muted: read("--text-muted", d.text_muted),
        accent: read("--accent", d.accent),
        green: read("--green", d.green),
        blue: read("--blue", d.blue),
        coral: read("--coral", d.coral),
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
    let export_target = export_target_of(&nodes);
    for i in 0..nodes.length() {
        let Some(node) = nodes.item(i) else {
            continue;
        };
        let Ok(canvas) = node.dyn_into::<HtmlCanvasElement>() else {
            continue;
        };
        if canvas.get_attribute("data-games-mounted").as_deref() == Some("1") {
            continue;
        }
        let Some(attr) = canvas.get_attribute("data-sim-preset") else {
            continue;
        };
        let Some(preset) = GamePreset::from_attr(&attr) else {
            continue;
        };
        let _ = canvas.set_attribute("data-games-mounted", "1");
        let bridge_on = export_target == Some(i as usize);
        mount_one(&window, &doc, canvas, preset, reduced, bridge_on);
    }
}

/// Index (into the preset-canvas node list) of the one canvas marked as export target.
fn export_target_of(nodes: &web_sys::NodeList) -> Option<usize> {
    let attrs: Vec<Option<String>> = (0..nodes.length())
        .map(|i| {
            nodes
                .item(i)
                .and_then(|n| n.dyn_into::<Element>().ok())
                .and_then(|el| el.get_attribute(EXPORT_TARGET_ATTR))
        })
        .collect();
    let refs: Vec<Option<&str>> = attrs.iter().map(Option::as_deref).collect();
    export_target_index(&refs)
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

fn target_is_interactive(ev: &Event) -> bool {
    ev.target()
        .and_then(|t| t.dyn_into::<Element>().ok())
        .and_then(|el| {
            el.closest("button, input, textarea, select, a, summary")
                .ok()
                .flatten()
        })
        .is_some()
}

fn should_prevent_scroll(key: &str) -> bool {
    matches!(
        key,
        "ArrowUp" | "ArrowDown" | "ArrowLeft" | "ArrowRight" | " " | "Spacebar"
    )
}

fn mount_one(
    window: &Window,
    doc: &Document,
    canvas: HtmlCanvasElement,
    preset: GamePreset,
    reduced: bool,
    bridge_on: bool,
) {
    let scope = find_scope(&canvas, doc);
    let pal = resolve_palette(window, doc, &scope);
    let Ok(renderer) = Canvas2dRenderer::new(&canvas, pal) else {
        return;
    };
    let mut mounted = MountedSim {
        window: window.clone(),
        doc: doc.clone(),
        scope: scope.clone(),
        poster_el: find_poster(&canvas, &scope),
        canvas: canvas.clone(),
        ctrl: GamesController::new(preset, reduced),
        renderer,
        drag: DragTracker::default(),
        touch_btns: Vec::new(),
        toggle_btn: q_sel(&scope, "[data-sim-toggle]"),
        scenario_btn: q_sel(&scope, "[data-sim-scenario]"),
        fullscreen_btn: q_sel(&scope, "[data-sim-fullscreen]"),
        steps_el: q_sel(&scope, "[data-sim-steps]"),
        inv_el: q_sel(&scope, "[data-sim-invariant]"),
        metric_el: q_sel(&scope, "[data-sim-metric]"),
        visible: true,
        last_ts: None,
        bridge: bridge_on.then(BridgeState::default),
    };
    mounted.render();
    mounted.sync_ui(true, 0.0);

    let state = Rc::new(RefCell::new(mounted));
    bind_buttons(&scope, &state);
    let touch_btns = wire_touch_pad(&scope, &state);
    if let Ok(mut m) = state.try_borrow_mut() {
        m.touch_btns = touch_btns;
    }
    wire_fullscreen(doc, &scope, &state);
    bind_keyboard_and_lifecycle(window, doc, &scope, &canvas, &state);
    observe_visibility(&canvas, &state);
    if bridge_on {
        expose_sim_bridge(window, &state);
    }
    start_raf(state);
}

fn set_bridge_prop(bridge: &js_sys::Object, name: &str, val: &JsValue) {
    let _ = Reflect::set(bridge, &JsValue::from_str(name), val);
}

fn bind_manual_and_step(bridge: &js_sys::Object, state: &Rc<RefCell<MountedSim>>) {
    let st_manual = Rc::clone(state);
    let set_manual = Closure::<dyn FnMut(bool)>::new(move |on: bool| {
        if let Ok(mut m) = st_manual.try_borrow_mut() {
            m.set_bridge_manual(on);
        }
    });
    set_bridge_prop(bridge, "setManualStep", set_manual.as_ref());
    set_manual.forget();

    let st_step = Rc::clone(state);
    let step = Closure::<dyn FnMut(f64) -> u32>::new(move |dt: f64| {
        if let Ok(mut m) = st_step.try_borrow_mut() {
            m.step_bridge(dt)
        } else {
            0
        }
    });
    set_bridge_prop(bridge, "step", step.as_ref());
    step.forget();
}

fn bind_size_and_render(bridge: &js_sys::Object, state: &Rc<RefCell<MountedSim>>) {
    let st_size = Rc::clone(state);
    let set_size = Closure::<dyn FnMut(f64, f64)>::new(move |w: f64, h: f64| {
        if let Ok(mut m) = st_size.try_borrow_mut() {
            m.set_bridge_size(w as u32, h as u32);
        }
    });
    set_bridge_prop(bridge, "setSize", set_size.as_ref());
    set_size.forget();

    let st_render = Rc::clone(state);
    let render = Closure::<dyn FnMut()>::new(move || {
        if let Ok(mut m) = st_render.try_borrow_mut() {
            m.render();
        }
    });
    set_bridge_prop(bridge, "render", render.as_ref());
    render.forget();
}

/// Publish `window.__paimlSim` (singleton) bound to the export-target canvas only.
fn expose_sim_bridge(window: &Window, state: &Rc<RefCell<MountedSim>>) {
    let bridge = js_sys::Object::new();
    bind_manual_and_step(&bridge, state);
    bind_size_and_render(&bridge, state);
    let _ = Reflect::set(window, &JsValue::from_str("__paimlSim"), &bridge);
}

fn bind_buttons(scope: &Element, state: &Rc<RefCell<MountedSim>>) {
    if let Some(btn) = q_sel(scope, "[data-sim-toggle]") {
        let st = Rc::clone(state);
        let cb = Closure::<dyn FnMut(Event)>::new(move |_| {
            if let Ok(mut m) = st.try_borrow_mut() {
                m.ctrl.toggle_play();
                m.render();
                m.sync_ui(true, 0.0);
            }
        });
        let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
        cb.forget();
    }
    if let Some(btn) = q_sel(scope, "[data-sim-reset]") {
        let st = Rc::clone(state);
        let root_el = scope.clone();
        let cb = Closure::<dyn FnMut(Event)>::new(move |_| {
            if let Ok(mut m) = st.try_borrow_mut() {
                m.ctrl.reset();
                m.render();
                m.sync_ui(true, 0.0);
            }
            if let Ok(html_el) = root_el.clone().dyn_into::<HtmlElement>() {
                let _ = html_el.focus();
            }
        });
        let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
        cb.forget();
    }
    if let Some(btn) = q_sel(scope, "[data-sim-scenario]") {
        let st = Rc::clone(state);
        let root_el = scope.clone();
        let cb = Closure::<dyn FnMut(Event)>::new(move |_| {
            if let Ok(mut m) = st.try_borrow_mut() {
                m.ctrl.toggle_mode();
                m.render();
                m.sync_ui(true, 0.0);
            }
            if let Ok(html_el) = root_el.clone().dyn_into::<HtmlElement>() {
                let _ = html_el.focus();
            }
        });
        let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
        cb.forget();
    }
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

fn clear_all_inputs(m: &mut MountedSim) {
    if let Some(id) = m.drag.clear() {
        release_ptr_capture(&m.canvas, id);
    }
    clear_touch_active(&m.touch_btns);
    m.ctrl.release_capture();
}

fn wire_touch_button(
    btn: &Element,
    key_name: String,
    state: &Rc<RefCell<MountedSim>>,
) -> Rc<Cell<Option<i32>>> {
    let active_ptr = Rc::new(Cell::new(None::<i32>));

    let st_down = Rc::clone(state);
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
        if let Ok(mut m) = st_down.try_borrow_mut() {
            m.ctrl.handle_key_down(&key_down);
            m.render();
            m.sync_ui(true, 0.0);
        }
    });
    let _ = btn.add_event_listener_with_callback("pointerdown", on_down.as_ref().unchecked_ref());
    on_down.forget();

    let st_rel = Rc::clone(state);
    let btn_rel = btn.clone();
    let ptr_rel = Rc::clone(&active_ptr);
    let on_rel = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
        let id = ev.pointer_id();
        if ptr_rel.get() == Some(id) {
            ev.prevent_default();
            ptr_rel.set(None);
            release_ptr_capture(&btn_rel, id);
            let _ = btn_rel.class_list().remove_1("is-active");
            if let Ok(mut m) = st_rel.try_borrow_mut() {
                m.ctrl.handle_key_up(&key_name);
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
    scope: &Element,
    state: &Rc<RefCell<MountedSim>>,
) -> Vec<(Element, Rc<Cell<Option<i32>>>)> {
    let mut tracked = Vec::new();
    let Ok(nodes) = scope.query_selector_all("[data-touch-key]") else {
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
            let ptr = wire_touch_button(&btn, key_name, state);
            tracked.push((btn, ptr));
        }
    }
    tracked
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

fn is_fullscreen_active(doc: &Document, scope: &Element) -> bool {
    doc.fullscreen_element().is_some_and(|el| el == *scope)
        || scope.class_list().contains("is-fullscreen")
}

fn sync_fullscreen_ui(doc: &Document, scope: &Element, btn: Option<&Element>) {
    let active = is_fullscreen_active(doc, scope);
    if let Some(el) = btn {
        let _ = el.set_attribute("aria-pressed", if active { "true" } else { "false" });
        el.set_text_content(Some(if active {
            "Exit Fullscreen"
        } else {
            "Fullscreen"
        }));
    }
}

fn exit_fullscreen_now(doc: &Document, scope: &Element, noop_cb: &Closure<dyn FnMut(JsValue)>) {
    let _ = scope.class_list().remove_1("is-fullscreen");
    if doc.fullscreen_element().is_some() {
        invoke_async_void(doc.as_ref(), "exitFullscreen", noop_cb);
    }
}

fn toggle_fullscreen_state(m: &mut MountedSim, noop_cb: &Closure<dyn FnMut(JsValue)>) {
    if is_fullscreen_active(&m.doc, &m.scope) {
        exit_fullscreen_now(&m.doc, &m.scope, noop_cb);
    } else {
        let _ = m.scope.class_list().add_1("is-fullscreen");
        if m.doc.fullscreen_enabled() {
            invoke_async_void(m.scope.as_ref(), "requestFullscreen", noop_cb);
        }
    }
    sync_fullscreen_ui(&m.doc, &m.scope, m.fullscreen_btn.as_ref());
    m.render();
}

fn handle_fullscreen_change(m: &mut MountedSim) {
    if m.doc.fullscreen_element().is_some_and(|el| el == m.scope) {
        let _ = m.scope.class_list().add_1("is-fullscreen");
    } else if m.doc.fullscreen_element().is_none() {
        let _ = m.scope.class_list().remove_1("is-fullscreen");
    }
    sync_fullscreen_ui(&m.doc, &m.scope, m.fullscreen_btn.as_ref());
    m.render();
}

fn exit_fullscreen_on_escape(m: &mut MountedSim) {
    if m.doc.fullscreen_element().is_none() && m.scope.class_list().contains("is-fullscreen") {
        let _ = m.scope.class_list().remove_1("is-fullscreen");
        sync_fullscreen_ui(&m.doc, &m.scope, m.fullscreen_btn.as_ref());
        clear_all_inputs(m);
        m.render();
        m.sync_ui(true, 0.0);
    }
}

fn wire_fullscreen(doc: &Document, scope: &Element, state: &Rc<RefCell<MountedSim>>) {
    let noop_cb = Closure::<dyn FnMut(JsValue)>::new(|_: JsValue| {});

    if let Some(btn) = q_sel(scope, "[data-sim-fullscreen]") {
        let st = Rc::clone(state);
        let cb = Closure::<dyn FnMut(Event)>::new(move |_| {
            if let Ok(mut m) = st.try_borrow_mut() {
                toggle_fullscreen_state(&mut m, &noop_cb);
            }
        });
        let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    let st_fs = Rc::clone(state);
    let on_fs = Closure::<dyn FnMut(Event)>::new(move |_| {
        if let Ok(mut m) = st_fs.try_borrow_mut() {
            handle_fullscreen_change(&mut m);
        }
    });
    let _ =
        doc.add_event_listener_with_callback("fullscreenchange", on_fs.as_ref().unchecked_ref());
    on_fs.forget();

    let st_esc = Rc::clone(state);
    let on_esc = Closure::<dyn FnMut(KeyboardEvent)>::new(move |ev: KeyboardEvent| {
        if ev.key() == "Escape" {
            if let Ok(mut m) = st_esc.try_borrow_mut() {
                exit_fullscreen_on_escape(&mut m);
            }
        }
    });
    let _ = doc.add_event_listener_with_callback("keydown", on_esc.as_ref().unchecked_ref());
    on_esc.forget();
}

fn handle_canvas_ptr_down(m: &mut MountedSim, root_el: &Element, ev: &PointerEvent) {
    if ev.pointer_type() == "touch" {
        ev.prevent_default();
    }
    if let Ok(html_el) = root_el.clone().dyn_into::<HtmlElement>() {
        let _ = html_el.focus();
    }
    let id = ev.pointer_id();
    if m.drag
        .begin(id, f64::from(ev.client_x()), f64::from(ev.client_y()))
    {
        let _ = m.canvas.set_pointer_capture(id);
    }
}

fn handle_canvas_ptr_move(m: &mut MountedSim, ev: &PointerEvent) {
    let axes = m.ctrl.game.preset().drag_axes();
    if let Some(dirs) = m.drag.update(
        ev.pointer_id(),
        f64::from(ev.client_x()),
        f64::from(ev.client_y()),
        axes,
    ) {
        ev.prevent_default();
        m.ctrl.apply_drag_dirs(dirs);
        m.render();
        m.sync_ui(true, 0.0);
    }
}

fn handle_canvas_ptr_up(m: &mut MountedSim, ev: &PointerEvent) {
    let id = ev.pointer_id();
    release_ptr_capture(&m.canvas, id);
    if m.drag.end(id) {
        m.ctrl.apply_drag_dirs(DragDirs::default());
        m.render();
        m.sync_ui(true, 0.0);
    }
}

fn wire_canvas_drag(scope: &Element, canvas: &HtmlCanvasElement, state: &Rc<RefCell<MountedSim>>) {
    let root_el = scope.clone();
    let st_down = Rc::clone(state);
    let on_down = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
        if let Ok(mut m) = st_down.try_borrow_mut() {
            handle_canvas_ptr_down(&mut m, &root_el, &ev);
        }
    });
    let _ =
        canvas.add_event_listener_with_callback("pointerdown", on_down.as_ref().unchecked_ref());
    on_down.forget();

    let root_click = scope.clone();
    let on_click = Closure::<dyn FnMut(Event)>::new(move |_| {
        if let Ok(html_el) = root_click.clone().dyn_into::<HtmlElement>() {
            let _ = html_el.focus();
        }
    });
    let _ = canvas.add_event_listener_with_callback("click", on_click.as_ref().unchecked_ref());
    on_click.forget();

    let st_move = Rc::clone(state);
    let on_move = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
        if let Ok(mut m) = st_move.try_borrow_mut() {
            handle_canvas_ptr_move(&mut m, &ev);
        }
    });
    let _ =
        canvas.add_event_listener_with_callback("pointermove", on_move.as_ref().unchecked_ref());
    on_move.forget();

    for ev_name in ["pointerup", "pointercancel"] {
        let st_up = Rc::clone(state);
        let on_up = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
            if let Ok(mut m) = st_up.try_borrow_mut() {
                handle_canvas_ptr_up(&mut m, &ev);
            }
        });
        let _ = canvas.add_event_listener_with_callback(ev_name, on_up.as_ref().unchecked_ref());
        on_up.forget();
    }
}

fn root_owns_focus(doc: &Document, root: &Element) -> bool {
    doc.active_element()
        .is_some_and(|act| act == *root || root.contains(Some(&act)))
}

fn handle_keydown(
    ev: &KeyboardEvent,
    doc: &Document,
    root: &Element,
    state: &Rc<RefCell<MountedSim>>,
) {
    if ev.meta_key() || ev.ctrl_key() || ev.alt_key() || target_is_interactive(ev.as_ref()) {
        return;
    }
    let key = ev.key();
    if root_owns_focus(doc, root) && should_prevent_scroll(&key) {
        ev.prevent_default();
    }
    let Ok(mut m) = state.try_borrow_mut() else {
        return;
    };
    if !m.ctrl.handle_key_down(&key) {
        return;
    }
    if key == "Escape" {
        if m.doc.fullscreen_element().is_none() && m.scope.class_list().contains("is-fullscreen") {
            let _ = m.scope.class_list().remove_1("is-fullscreen");
            sync_fullscreen_ui(&m.doc, &m.scope, m.fullscreen_btn.as_ref());
        }
        clear_all_inputs(&mut m);
        if let Ok(html_el) = root.clone().dyn_into::<HtmlElement>() {
            let _ = html_el.blur();
        }
    }
    m.render();
    m.sync_ui(true, 0.0);
}

fn bind_root_keys(doc: &Document, scope: &Element, state: &Rc<RefCell<MountedSim>>) {
    let st = Rc::clone(state);
    let doc_c = doc.clone();
    let root_c = scope.clone();
    let cb = Closure::<dyn FnMut(KeyboardEvent)>::new(move |ev: KeyboardEvent| {
        handle_keydown(&ev, &doc_c, &root_c, &st);
    });
    let _ = scope.add_event_listener_with_callback("keydown", cb.as_ref().unchecked_ref());
    cb.forget();

    let st_up = Rc::clone(state);
    let cb_up = Closure::<dyn FnMut(KeyboardEvent)>::new(move |ev: KeyboardEvent| {
        if !target_is_interactive(ev.as_ref()) {
            if let Ok(mut m) = st_up.try_borrow_mut() {
                m.ctrl.handle_key_up(&ev.key());
            }
        }
    });
    let _ = scope.add_event_listener_with_callback("keyup", cb_up.as_ref().unchecked_ref());
    cb_up.forget();
}

fn bind_keyboard_and_lifecycle(
    window: &Window,
    doc: &Document,
    scope: &Element,
    canvas: &HtmlCanvasElement,
    state: &Rc<RefCell<MountedSim>>,
) {
    wire_canvas_drag(scope, canvas, state);
    bind_root_keys(doc, scope, state);

    for (target, ev_name) in [
        (scope.clone().into(), "blur"),
        (window.clone().into(), "blur"),
        (doc.clone().into(), "visibilitychange"),
    ] as [(web_sys::EventTarget, &str); 3]
    {
        let st = Rc::clone(state);
        let cb = Closure::<dyn FnMut(Event)>::new(move |_| {
            if let Ok(mut m) = st.try_borrow_mut() {
                clear_all_inputs(&mut m);
            }
        });
        let _ = target.add_event_listener_with_callback(ev_name, cb.as_ref().unchecked_ref());
        cb.forget();
    }

    {
        let st = Rc::clone(state);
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
}

fn observe_visibility(canvas: &HtmlCanvasElement, state: &Rc<RefCell<MountedSim>>) {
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

fn schedule_next_frame(win: &Window, slot: &RafCb) {
    if let Some(cb) = slot.borrow().as_ref() {
        let _ = win.request_animation_frame(cb.as_ref().unchecked_ref());
    }
}

fn tick_mounted(m: &mut MountedSim, ts: f64) -> bool {
    if !m.canvas.is_connected() {
        return false;
    }
    let dt = m.last_ts.map_or(0.016, |p| (ts - p) * 0.001);
    m.last_ts = Some(ts);
    if m.visible && m.ctrl.is_playing() && !m.bridge_manual() {
        m.ctrl.advance_frame(dt);
    }
    if m.ctrl.should_render() {
        m.render();
        m.sync_ui(false, ts);
    }
    true
}

fn start_raf(state: Rc<RefCell<MountedSim>>) {
    let win = state.borrow().window.clone();
    let f: RafCb = Rc::new(RefCell::new(None));
    let g = Rc::clone(&f);
    let win_inner = win.clone();

    *g.borrow_mut() = Some(Closure::new(move |ts: f64| {
        let keep = state
            .try_borrow_mut()
            .map_or(true, |mut m| tick_mounted(&mut m, ts));
        if keep {
            schedule_next_frame(&win_inner, &f);
        } else {
            f.borrow_mut().take();
        }
    }));

    if let Some(cb) = g.borrow().as_ref() {
        let _ = win.request_animation_frame(cb.as_ref().unchecked_ref());
    };
}
