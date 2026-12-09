//! Browser DOM, getComputedStyle palette, touch controls, fullscreen, apr-editor & share URL host (`wasm32`).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use js_sys::{Function, Promise, Reflect, Uint8Array};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{
    Document, Element, Event, HtmlCanvasElement, HtmlElement, HtmlInputElement,
    HtmlTextAreaElement, IntersectionObserver, IntersectionObserverEntry, KeyboardEvent,
    PointerEvent, Response, Window,
};

use crate::common::{parse_css_color, DragDirs, DragTracker, GamePreset, Palette};
use crate::render::Canvas2dRenderer;
use crate::sim::ArcadePack04Controller;

type RafCb = Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>>;

struct MountedSim {
    window: Window,
    doc: Document,
    scope: Element,
    canvas: HtmlCanvasElement,
    ctrl: ArcadePack04Controller,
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
    spec_el: Option<HtmlTextAreaElement>,
    share_el: Option<HtmlInputElement>,
    visible: bool,
    last_ts: Option<f64>,
}

impl MountedSim {
    fn sync_ui(&mut self, force: bool, now_ms: f64) {
        if !force && !self.ctrl.should_update_readout(now_ms) {
            return;
        }
        set_opt_text(&self.steps_el, &self.ctrl.steps().to_string());
        set_opt_text(&self.inv_el, &self.ctrl.invariant_text());
        set_opt_text(&self.metric_el, &self.ctrl.metric_text());
        set_opt_text(&self.scenario_btn, self.ctrl.scenario_label());
        if let Some(btn) = &self.toggle_btn {
            let playing = self.ctrl.is_playing();
            btn.set_text_content(Some(if playing { "Pause" } else { "Play" }));
            let _ = btn.set_attribute("aria-pressed", if playing { "true" } else { "false" });
        }
    }

    fn sync_share_url(&self, spec: &str) {
        let hash = ArcadePack04Controller::encode_share_hash(spec);
        if let Ok(hist) = self.window.history() {
            let _ = hist.replace_state_with_url(&JsValue::NULL, "", Some(&hash));
        }
        let full_url = self
            .window
            .location()
            .href()
            .unwrap_or_else(|_| hash.clone());
        if let Some(inp) = &self.share_el {
            inp.set_value(&full_url);
        }
    }

    fn render(&mut self) {
        let dpr = self.window.device_pixel_ratio();
        self.renderer.render(&self.canvas, dpr, &self.ctrl);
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
    for i in 0..nodes.length() {
        let Some(canvas) = nodes
            .item(i)
            .and_then(|n| n.dyn_into::<HtmlCanvasElement>().ok())
        else {
            continue;
        };
        if canvas.get_attribute("data-games-mounted").as_deref() == Some("1") {
            continue;
        }
        let Some(preset) = canvas
            .get_attribute("data-sim-preset")
            .and_then(|attr| GamePreset::from_attr(&attr))
        else {
            continue;
        };
        let _ = canvas.set_attribute("data-games-mounted", "1");
        mount_one(&window, &doc, canvas, preset, reduced);
    }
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
) {
    let scope = find_scope(&canvas, doc);
    let pal = resolve_palette(window, doc, &scope);
    let Ok(renderer) = Canvas2dRenderer::new(&canvas, pal) else {
        return;
    };
    let spec_el = q_sel(&scope, "[data-apr-spec]").and_then(|e| e.dyn_into().ok());
    let share_el = q_sel(&scope, "[data-apr-share-url]").and_then(|e| e.dyn_into().ok());

    let mut mounted = MountedSim {
        window: window.clone(),
        doc: doc.clone(),
        scope: scope.clone(),
        poster_el: find_poster(&canvas, &scope),
        canvas: canvas.clone(),
        ctrl: ArcadePack04Controller::new(preset, reduced),
        renderer,
        drag: DragTracker::default(),
        touch_btns: Vec::new(),
        toggle_btn: q_sel(&scope, "[data-sim-toggle]"),
        scenario_btn: q_sel(&scope, "[data-sim-scenario]"),
        fullscreen_btn: q_sel(&scope, "[data-sim-fullscreen]"),
        steps_el: q_sel(&scope, "[data-sim-steps]"),
        inv_el: q_sel(&scope, "[data-sim-invariant]"),
        metric_el: q_sel(&scope, "[data-sim-metric]"),
        spec_el,
        share_el,
        visible: true,
        last_ts: None,
    };

    let init_spec = init_spec_from_url_or_dom(&mut mounted);
    mounted.sync_share_url(&init_spec);
    mounted.render();
    mounted.sync_ui(true, 0.0);

    let state = Rc::new(RefCell::new(mounted));
    fetch_apr_policy_if_present(window, &canvas, &state);
    bind_buttons(&scope, &state);
    bind_apr_editor(&scope, &state);
    let touch_btns = wire_touch_pad(&scope, &state);
    if let Ok(mut m) = state.try_borrow_mut() {
        m.touch_btns = touch_btns;
    }
    wire_fullscreen(doc, &scope, &state);
    bind_keyboard_and_lifecycle(window, doc, &scope, &canvas, &state);
    observe_visibility(&canvas, &state);
    start_raf(state);
}

type CbPair = Rc<
    RefCell<(
        Option<Closure<dyn FnMut(JsValue)>>,
        Option<Closure<dyn FnMut(JsValue)>>,
    )>,
>;

fn set_opt_text(el: &Option<Element>, text: &str) {
    if let Some(node) = el {
        node.set_text_content(Some(text));
    }
}

fn finish_apr_load(state: &Rc<RefCell<MountedSim>>, res: Result<Vec<u8>, &'static str>, sha: &str) {
    if let Ok(mut m) = state.try_borrow_mut() {
        match res {
            Ok(bytes) => m.ctrl.apply_apr_bytes(&bytes, sha),
            Err(msg) => m.ctrl.apply_apr_error(msg),
        }
        m.render();
        m.sync_ui(true, 0.0);
    }
}

fn attach_promise_handlers(
    prom: &Promise,
    mut on_ok: impl FnMut(JsValue) + 'static,
    mut on_err: impl FnMut(JsValue) + 'static,
) {
    let pair: CbPair = Rc::new(RefCell::new((None, None)));
    let p_ok = Rc::clone(&pair);
    let c_ok = Closure::new(move |val: JsValue| {
        p_ok.borrow_mut().1 = None;
        on_ok(val);
        p_ok.borrow_mut().0 = None;
    });
    let p_err = Rc::clone(&pair);
    let c_err = Closure::new(move |val: JsValue| {
        p_err.borrow_mut().0 = None;
        on_err(val);
        p_err.borrow_mut().1 = None;
    });
    let _ = prom.then2(&c_ok, &c_err);
    *pair.borrow_mut() = (Some(c_ok), Some(c_err));
}

fn handle_apr_response(val: JsValue, state: &Rc<RefCell<MountedSim>>, sha: &str) {
    let Ok(resp) = val.dyn_into::<Response>() else {
        finish_apr_load(state, Err("APR1 invalid response"), sha);
        return;
    };
    if !resp.ok() {
        finish_apr_load(state, Err("APR1 HTTP error"), sha);
        return;
    }
    let Ok(prom) = resp.array_buffer() else {
        finish_apr_load(state, Err("APR1 buffer error"), sha);
        return;
    };
    let (st_ok, st_err) = (Rc::clone(state), Rc::clone(state));
    let (sha_ok, sha_err) = (sha.to_string(), sha.to_string());
    attach_promise_handlers(
        &prom,
        move |buf| finish_apr_load(&st_ok, Ok(Uint8Array::new(&buf).to_vec()), &sha_ok),
        move |_| finish_apr_load(&st_err, Err("APR1 fetch failed"), &sha_err),
    );
}

fn fetch_apr_policy_if_present(
    window: &Window,
    canvas: &HtmlCanvasElement,
    state: &Rc<RefCell<MountedSim>>,
) {
    let Some(url) = canvas.get_attribute("data-apr-url") else {
        return;
    };
    let Some(sha) = canvas.get_attribute("data-apr-sha256") else {
        return;
    };
    if url.trim().is_empty() || sha.trim().is_empty() {
        return;
    }
    let (st_ok, st_fe) = (Rc::clone(state), Rc::clone(state));
    let (sha_ok, sha_fe) = (sha.clone(), sha);
    let prom = window.fetch_with_str(&url);
    attach_promise_handlers(
        &prom,
        move |val| handle_apr_response(val, &st_ok, &sha_ok),
        move |_| finish_apr_load(&st_fe, Err("APR1 network error"), &sha_fe),
    );
}

fn init_spec_from_url_or_dom(m: &mut MountedSim) -> String {
    let from_hash = m
        .window
        .location()
        .hash()
        .ok()
        .and_then(|h| ArcadePack04Controller::decode_share_hash(&h));
    if let Some(decoded) = from_hash {
        if let Some(ta) = &m.spec_el {
            ta.set_value(&decoded);
        }
        m.ctrl.apply_spec_str(&decoded);
        return decoded;
    }
    let spec = m.ctrl.spec_text();
    if let Some(ta) = &m.spec_el {
        if ta.value().trim().is_empty() {
            ta.set_value(&spec);
        } else {
            let existing = ta.value();
            m.ctrl.apply_spec_str(&existing);
            return existing;
        }
    }
    spec
}

fn bind_apr_editor(scope: &Element, state: &Rc<RefCell<MountedSim>>) {
    if let Some(ta) = q_sel(scope, "[data-apr-spec]") {
        let st = Rc::clone(state);
        let ta_el = ta.clone();
        let on_input = Closure::<dyn FnMut(Event)>::new(move |_| {
            let Ok(html_ta) = ta_el.clone().dyn_into::<HtmlTextAreaElement>() else {
                return;
            };
            let val = html_ta.value();
            if let Ok(mut m) = st.try_borrow_mut() {
                m.ctrl.apply_spec_str(&val);
                m.sync_share_url(&val);
                m.render();
                m.sync_ui(true, 0.0);
            }
        });
        let _ = ta.add_event_listener_with_callback("input", on_input.as_ref().unchecked_ref());
        on_input.forget();
    }

    if let Some(btn) = q_sel(scope, "[data-apr-fix]") {
        let st = Rc::clone(state);
        let on_fix = Closure::<dyn FnMut(Event)>::new(move |_| {
            if let Ok(mut m) = st.try_borrow_mut() {
                let fixed = m.ctrl.fix_and_recover();
                if let Some(ta) = &m.spec_el {
                    ta.set_value(&fixed);
                }
                m.sync_share_url(&fixed);
                m.render();
                m.sync_ui(true, 0.0);
            }
        });
        let _ = btn.add_event_listener_with_callback("click", on_fix.as_ref().unchecked_ref());
        on_fix.forget();
    }
}

fn bind_click_action(
    scope: &Element,
    sel: &str,
    state: &Rc<RefCell<MountedSim>>,
    action: fn(&mut MountedSim),
) {
    let Some(btn) = q_sel(scope, sel) else {
        return;
    };
    let st = Rc::clone(state);
    let cb = Closure::<dyn FnMut(Event)>::new(move |_| {
        if let Ok(mut m) = st.try_borrow_mut() {
            action(&mut m);
            m.render();
            m.sync_ui(true, 0.0);
        }
    });
    let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
    cb.forget();
}

fn bind_buttons(scope: &Element, state: &Rc<RefCell<MountedSim>>) {
    bind_click_action(scope, "[data-sim-toggle]", state, |m| {
        m.ctrl.toggle_play();
    });
    bind_click_action(scope, "[data-sim-reset]", state, |m| {
        m.ctrl.reset();
        let spec = m.ctrl.spec_text();
        if let Some(ta) = &m.spec_el {
            ta.set_value(&spec);
        }
        m.sync_share_url(&spec);
    });
    bind_click_action(scope, "[data-sim-scenario]", state, |m| {
        m.ctrl.toggle_mode();
    });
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

fn exit_fullscreen_on_escape(m: &mut MountedSim, noop_cb: &Closure<dyn FnMut(JsValue)>) {
    if is_fullscreen_active(&m.doc, &m.scope) {
        exit_fullscreen_now(&m.doc, &m.scope, noop_cb);
        sync_fullscreen_ui(&m.doc, &m.scope, m.fullscreen_btn.as_ref());
        clear_all_inputs(m);
        m.render();
        m.sync_ui(true, 0.0);
    }
}

fn wire_fullscreen(doc: &Document, scope: &Element, state: &Rc<RefCell<MountedSim>>) {
    let noop_cb = Rc::new(Closure::<dyn FnMut(JsValue)>::new(|_: JsValue| {}));

    if let Some(btn) = q_sel(scope, "[data-sim-fullscreen]") {
        let st = Rc::clone(state);
        let cb_noop = Rc::clone(&noop_cb);
        let cb = Closure::<dyn FnMut(Event)>::new(move |_| {
            if let Ok(mut m) = st.try_borrow_mut() {
                toggle_fullscreen_state(&mut m, &cb_noop);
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
    let esc_noop = Rc::clone(&noop_cb);
    let on_esc = Closure::<dyn FnMut(KeyboardEvent)>::new(move |ev: KeyboardEvent| {
        if ev.key() == "Escape" {
            if let Ok(mut m) = st_esc.try_borrow_mut() {
                exit_fullscreen_on_escape(&mut m, &esc_noop);
            }
        }
    });
    let _ = doc.add_event_listener_with_callback("keydown", on_esc.as_ref().unchecked_ref());
    on_esc.forget();
}

fn on_canvas_pointer_down(ev: &PointerEvent, root_el: &Element, m: &mut MountedSim) {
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

fn canvas_arena_coords(canvas: &HtmlCanvasElement, client_x: f64, client_y: f64) -> (f64, f64) {
    let rect = canvas.get_bounding_client_rect();
    let w = rect.width().max(1.0);
    let h = rect.height().max(1.0);
    let ax = ((client_x - rect.left()) / w) * crate::common::ARENA_W;
    let ay = ((client_y - rect.top()) / h) * crate::common::ARENA_H;
    (ax, ay)
}

fn handle_canvas_pointer_up(ev: &PointerEvent, is_up: bool, m: &mut MountedSim) {
    let id = ev.pointer_id();
    release_ptr_capture(&m.canvas, id);
    if m.drag.end(id) {
        m.ctrl.apply_drag_dirs(DragDirs::default());
        m.render();
        m.sync_ui(true, 0.0);
    } else if is_up {
        let (ax, ay) = canvas_arena_coords(
            &m.canvas,
            f64::from(ev.client_x()),
            f64::from(ev.client_y()),
        );
        if m.ctrl.handle_canvas_tap(ax, ay) {
            m.render();
            m.sync_ui(true, 0.0);
        }
    }
}

fn wire_canvas_drag(scope: &Element, canvas: &HtmlCanvasElement, state: &Rc<RefCell<MountedSim>>) {
    let root_el = scope.clone();
    let st_down = Rc::clone(state);
    let on_down = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
        if let Ok(mut m) = st_down.try_borrow_mut() {
            on_canvas_pointer_down(&ev, &root_el, &mut m);
        }
    });
    let _ =
        canvas.add_event_listener_with_callback("pointerdown", on_down.as_ref().unchecked_ref());
    on_down.forget();

    let st_move = Rc::clone(state);
    let on_move = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
        if let Ok(mut m) = st_move.try_borrow_mut() {
            let axes = m.ctrl.preset.drag_axes();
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
    });
    let _ =
        canvas.add_event_listener_with_callback("pointermove", on_move.as_ref().unchecked_ref());
    on_move.forget();

    for ev_name in ["pointerup", "pointercancel"] {
        let st_up = Rc::clone(state);
        let is_up = ev_name == "pointerup";
        let on_up = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
            if let Ok(mut m) = st_up.try_borrow_mut() {
                handle_canvas_pointer_up(&ev, is_up, &mut m);
            }
        });
        let _ = canvas.add_event_listener_with_callback(ev_name, on_up.as_ref().unchecked_ref());
        on_up.forget();
    }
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
    let owns_focus = doc.active_element().as_ref() == Some(root);
    if owns_focus && should_prevent_scroll(&key) {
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

fn bind_keyboard_and_lifecycle(
    window: &Window,
    doc: &Document,
    scope: &Element,
    canvas: &HtmlCanvasElement,
    state: &Rc<RefCell<MountedSim>>,
) {
    wire_canvas_drag(scope, canvas, state);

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

    let st_resize = Rc::clone(state);
    let cb_resize = Closure::<dyn FnMut(Event)>::new(move |_| {
        if let Ok(mut m) = st_resize.try_borrow_mut() {
            if m.canvas.is_connected() {
                m.render();
            }
        }
    });
    let _ = window.add_event_listener_with_callback("resize", cb_resize.as_ref().unchecked_ref());
    cb_resize.forget();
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

fn tick_raf_frame(state: &Rc<RefCell<MountedSim>>, ts: f64) -> Option<bool> {
    let Ok(mut m) = state.try_borrow_mut() else {
        return None;
    };
    if !m.canvas.is_connected() {
        return Some(false);
    }
    let dt = m.last_ts.map_or(0.016, |p| (ts - p) * 0.001);
    m.last_ts = Some(ts);
    if m.visible && m.ctrl.is_playing() {
        m.ctrl.advance_frame(dt);
    }
    if m.ctrl.should_render() {
        m.render();
        m.sync_ui(false, ts);
    }
    Some(true)
}

fn start_raf(state: Rc<RefCell<MountedSim>>) {
    let win = state.borrow().window.clone();
    let f: RafCb = Rc::new(RefCell::new(None));
    let g = Rc::clone(&f);
    let win_inner = win.clone();

    *g.borrow_mut() = Some(Closure::new(move |ts: f64| {
        if tick_raf_frame(&state, ts) == Some(false) {
            f.borrow_mut().take();
        } else if let Some(cb) = f.borrow().as_ref() {
            let _ = win_inner.request_animation_frame(cb.as_ref().unchecked_ref());
        }
    }));

    if let Some(cb) = g.borrow().as_ref() {
        let _ = win.request_animation_frame(cb.as_ref().unchecked_ref());
    };
}
