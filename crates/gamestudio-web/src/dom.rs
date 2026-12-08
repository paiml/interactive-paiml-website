//! Browser DOM mounting, dual-pane builder controls, scoped keyboard focus safety,
//! `.apr` SHA-256 fetching, live ES/SGD training, `Blob` export, and RAF loop (`wasm32` only).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use js_sys::{Array, Function, Promise, Reflect, Uint8Array};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{
    AddEventListenerOptions, Blob, BlobPropertyBag, Document, Element, Event, HtmlAnchorElement,
    HtmlCanvasElement, HtmlElement, HtmlInputElement, HtmlSelectElement, KeyboardEvent,
    PointerEvent, Response, Url, WheelEvent, Window,
};

use crate::apr_brain::{preset_brain, ImitationBuffer, PolicyMlp, IMITATION_CAP};
use crate::contracts::{evaluate_all, invariant_summary, to_pv_contract_yaml, ContractStatus};
use crate::engine::{
    train_evolution_strategies, ControlMode, DragDirs, DragTracker, Engine, HeldKeys, InputState,
    MutantKind, FIXED_DT,
};
use crate::fmt_util::{parse_f32_simple, push_f32_fixed, push_u32};
use crate::render::{resolve_palette, Renderer};
use crate::scene::{build_scene, CameraOffset, Palette, SceneBatch};
use crate::spec::{GameSpec, Physics, Projection, TemplateId, Topology};

type RafCb = Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>>;

struct UiRefs {
    poster: Option<Element>,
    toggle_btn: Option<Element>,
    scenario_btn: Option<Element>,
    fullscreen_btn: Option<Element>,
    steps_el: Option<Element>,
    inv_el: Option<Element>,
    metric_el: Option<Element>,
    tpl_sel: Option<HtmlSelectElement>,
    proj_sel: Option<HtmlSelectElement>,
    topo_sel: Option<HtmlSelectElement>,
    phys_sel: Option<HtmlSelectElement>,
    relics_in: Option<HtmlInputElement>,
    boss_in: Option<HtmlInputElement>,
    speed_in: Option<HtmlInputElement>,
    obs_in: Option<HtmlInputElement>,
    relics_val: Option<Element>,
    boss_val: Option<Element>,
    speed_val: Option<Element>,
    obs_val: Option<Element>,
    brain_sel: Option<HtmlSelectElement>,
    brain_sha: Option<Element>,
    brain_status: Option<Element>,
    preview: Option<Element>,
    mutant_btns: Vec<(MutantKind, Element)>,
    contract_rows: Vec<(MutantKind, Option<Element>, Option<Element>)>,
}

struct StudioState {
    window: Window,
    doc: Document,
    root: Element,
    canvas: HtmlCanvasElement,
    renderer: Renderer,
    pal: Palette,
    batch: SceneBatch,
    engine: Engine,
    brain: PolicyMlp,
    imitation: ImitationBuffer,
    keys: HeldKeys,
    drag_2d: DragTracker,
    touch_gen: Rc<Cell<u32>>,
    cam_off: CameraOffset,
    orbit_ptr: Option<i32>,
    last_ptr_x: f32,
    last_ptr_y: f32,
    last_ts: Option<f64>,
    accum_sec: f32,
    last_ui_ms: f64,
    ui: UiRefs,
}

impl StudioState {
    fn set_poster_visible(&self, show: bool) {
        if let Some(el) = &self.ui.poster {
            if show {
                let _ = el.remove_attribute("hidden");
                let _ = el.remove_attribute("style");
            } else {
                let _ = el.set_attribute("hidden", "");
                let _ = el.set_attribute("style", "display:none");
            }
        }
    }

    fn render(&mut self) {
        let rect = self.canvas.get_bounding_client_rect();
        let aspect = if rect.width() >= 32.0 && rect.height() >= 32.0 {
            (rect.width() / rect.height()) as f32
        } else {
            16.0 / 9.0
        };
        let dpr = self.window.device_pixel_ratio();
        build_scene(
            &self.engine,
            &self.pal,
            aspect,
            self.cam_off,
            &mut self.batch,
        );
        let ok = self
            .renderer
            .draw(&self.canvas, dpr, &self.pal, &self.batch);
        self.set_poster_visible(!ok);
    }

    fn sync_builder_controls(&self) {
        let s = &self.engine.spec;
        if let Some(el) = &self.ui.tpl_sel {
            el.set_value(s.template.as_str());
        }
        if let Some(el) = &self.ui.proj_sel {
            el.set_value(s.projection.as_str());
        }
        if let Some(el) = &self.ui.topo_sel {
            el.set_value(s.topology.as_str());
        }
        if let Some(el) = &self.ui.phys_sel {
            el.set_value(s.physics.as_str());
        }
        set_slider_u32(
            self.ui.relics_in.as_ref(),
            self.ui.relics_val.as_ref(),
            u32::from(s.relics_per_phase),
        );
        set_slider_u32(
            self.ui.boss_in.as_ref(),
            self.ui.boss_val.as_ref(),
            u32::from(s.boss_phases),
        );
        set_slider_u32(
            self.ui.speed_in.as_ref(),
            self.ui.speed_val.as_ref(),
            s.speed.round() as u32,
        );
        if let Some(inp) = &self.ui.obs_in {
            let mut txt = String::new();
            push_f32_fixed(&mut txt, s.obstacle_radius, 1);
            inp.set_value(&txt);
            if let Some(lbl) = &self.ui.obs_val {
                lbl.set_text_content(Some(&txt));
            }
        }
    }

    fn sync_readouts_and_contracts(&mut self, now_ms: f64, force: bool) {
        if !force && (now_ms - self.last_ui_ms) < 80.0 {
            return;
        }
        self.last_ui_ms = now_ms;

        if let Some(el) = &self.ui.steps_el {
            el.set_text_content(Some(&self.engine.steps_text()));
        }
        if let Some(el) = &self.ui.metric_el {
            el.set_text_content(Some(&self.engine.metric_text()));
        }
        self.sync_buttons_text();
        let results = evaluate_all(&self.engine);
        if let Some(el) = &self.ui.inv_el {
            el.set_text_content(Some(&invariant_summary(&results)));
        }
        self.sync_contract_rows(&results);
    }

    fn sync_buttons_text(&self) {
        sync_toggle_btn(
            self.ui.toggle_btn.as_ref(),
            self.engine.playing,
            "Pause",
            "Play",
        );
        sync_toggle_btn(
            self.ui.scenario_btn.as_ref(),
            matches!(self.engine.mode, ControlMode::Ai),
            "Mode: AI",
            "Mode: Human",
        );
    }

    fn sync_contract_rows(&self, results: &[crate::contracts::ContractResult; 6]) {
        for (i, r) in results.iter().enumerate() {
            let is_na = r.status == ContractStatus::NotApplicable;
            if let Some((_, btn)) = self.ui.mutant_btns.get(i) {
                let pressed = !is_na && self.engine.mutants[r.kind.mutant().index()];
                let _ = btn.set_attribute("aria-pressed", if pressed { "true" } else { "false" });
                if is_na {
                    let _ = btn.set_attribute("disabled", "");
                } else {
                    let _ = btn.remove_attribute("disabled");
                }
            }
            if let Some((_, st_el, det_el)) = self.ui.contract_rows.get(i) {
                if let Some(el) = st_el {
                    el.set_text_content(Some(r.status.as_str()));
                    let _ = el.set_attribute("data-status-state", r.status.as_str());
                }
                if let Some(el) = det_el {
                    el.set_text_content(Some(&r.detail));
                }
            }
        }
    }

    fn sync_brain_meta(&self, msg: &str) {
        if let Some(el) = &self.ui.brain_sha {
            el.set_text_content(Some(&self.brain.file_sha256_hex()));
        }
        if let Some(el) = &self.ui.brain_status {
            let mut full = String::with_capacity(64);
            full.push_str(msg);
            full.push_str(" | imitate=");
            push_u32(&mut full, self.imitation.len() as u32);
            full.push('/');
            push_u32(&mut full, IMITATION_CAP as u32);
            el.set_text_content(Some(&full));
        }
    }
}

fn set_slider_u32(inp: Option<&HtmlInputElement>, val: Option<&Element>, num: u32) {
    let mut txt = String::new();
    push_u32(&mut txt, num);
    if let Some(el) = inp {
        el.set_value(&txt);
    }
    if let Some(el) = val {
        el.set_text_content(Some(&txt));
    }
}

fn q(scope: &Element, sel: &str) -> Option<Element> {
    scope.query_selector(sel).ok().flatten()
}

fn q_select(scope: &Element, sel: &str) -> Option<HtmlSelectElement> {
    q(scope, sel).and_then(|e| e.dyn_into::<HtmlSelectElement>().ok())
}

fn q_input(scope: &Element, sel: &str) -> Option<HtmlInputElement> {
    q(scope, sel).and_then(|e| e.dyn_into::<HtmlInputElement>().ok())
}

fn prefers_reduced_motion(window: &Window) -> bool {
    window
        .match_media("(prefers-reduced-motion: reduce)")
        .ok()
        .flatten()
        .is_some_and(|m| m.matches())
}

/// Mount the Game Studio WASM runtime on all `[data-studio-app]` sections.
pub fn mount_all() {
    let Some(window) = web_sys::window() else {
        return;
    };
    let Some(doc) = window.document() else {
        return;
    };
    let Ok(apps) = doc.query_selector_all("[data-studio-app]") else {
        return;
    };
    let reduced = prefers_reduced_motion(&window);
    for i in 0..apps.length() {
        let Some(node) = apps.item(i) else {
            continue;
        };
        let Ok(app) = node.dyn_into::<Element>() else {
            continue;
        };
        mount_one(window.clone(), doc.clone(), app, reduced);
    }
}

fn mount_one(window: Window, doc: Document, app: Element, reduced: bool) {
    let Some(root) = q(&app, "[data-sim-root]") else {
        return;
    };
    if root.get_attribute("data-studio-mounted").as_deref() == Some("1") {
        return;
    }
    let Some(canvas) =
        q(&root, "canvas[data-sim-canvas]").and_then(|e| e.dyn_into::<HtmlCanvasElement>().ok())
    else {
        return;
    };
    let Some(renderer) = Renderer::mount(&canvas) else {
        return;
    };
    let _ = root.set_attribute("data-studio-mounted", "1");

    let pal = resolve_palette(&window, &root);
    let spec = GameSpec::from_template(TemplateId::PillarBoss3d);
    let engine = Engine::new(spec, reduced);
    let brain = preset_brain("game-hunter");

    let mutant_btns = MutantKind::ALL
        .iter()
        .filter_map(|&m| {
            let mut sel = String::from("button[data-studio-mutant=\"");
            sel.push_str(m.as_str());
            sel.push_str("\"]");
            q(&app, &sel).map(|el| (m, el))
        })
        .collect();

    let contract_rows = MutantKind::ALL
        .iter()
        .map(|&m| {
            let mut s1 = String::from("[data-contract-status=\"");
            s1.push_str(m.as_str());
            s1.push_str("\"]");
            let mut s2 = String::from("[data-contract-detail=\"");
            s2.push_str(m.as_str());
            s2.push_str("\"]");
            (m, q(&app, &s1), q(&app, &s2))
        })
        .collect();

    let ui = UiRefs {
        poster: q(&root, "[data-sim-poster]"),
        toggle_btn: q(&root, "[data-sim-toggle]"),
        scenario_btn: q(&root, "[data-sim-scenario]"),
        fullscreen_btn: q(&root, "[data-sim-fullscreen]"),
        steps_el: q(&root, "[data-sim-steps]"),
        inv_el: q(&root, "[data-sim-invariant]"),
        metric_el: q(&root, "[data-sim-metric]"),
        tpl_sel: q_select(&app, "[data-studio-template]"),
        proj_sel: q_select(&app, "[data-studio-proj]"),
        topo_sel: q_select(&app, "[data-studio-topo]"),
        phys_sel: q_select(&app, "[data-studio-phys]"),
        relics_in: q_input(&app, "[data-studio-relics]"),
        boss_in: q_input(&app, "[data-studio-boss]"),
        speed_in: q_input(&app, "[data-studio-speed]"),
        obs_in: q_input(&app, "[data-studio-obstacle]"),
        relics_val: q(&app, "[data-studio-val=\"relics\"]"),
        boss_val: q(&app, "[data-studio-val=\"boss\"]"),
        speed_val: q(&app, "[data-studio-val=\"speed\"]"),
        obs_val: q(&app, "[data-studio-val=\"obstacle\"]"),
        brain_sel: q_select(&app, "[data-studio-brain]"),
        brain_sha: q(&app, "[data-studio-brain-sha]"),
        brain_status: q(&app, "[data-studio-brain-status]"),
        preview: q(&app, "[data-studio-preview]"),
        mutant_btns,
        contract_rows,
    };

    let mut st = StudioState {
        window: window.clone(),
        doc: doc.clone(),
        root: root.clone(),
        canvas: canvas.clone(),
        renderer,
        pal,
        batch: SceneBatch::new(),
        engine,
        brain,
        imitation: ImitationBuffer::new(),
        keys: HeldKeys::default(),
        drag_2d: DragTracker::default(),
        touch_gen: Rc::new(Cell::new(0)),
        cam_off: CameraOffset::default(),
        orbit_ptr: None,
        last_ptr_x: 0.0,
        last_ptr_y: 0.0,
        last_ts: None,
        accum_sec: 0.0,
        last_ui_ms: -1000.0,
        ui,
    };
    st.sync_builder_controls();
    st.sync_brain_meta("APR1 loaded");
    st.render();
    st.sync_readouts_and_contracts(0.0, true);

    let state = Rc::new(RefCell::new(st));
    fetch_selected_brain(&state);
    wire_stage_controls(&state, &window, &doc, &root, &canvas);
    wire_builder_controls(&state, &app);
    wire_workbench_and_exports(&state, &app);
    start_raf(state);
}

fn wire_stage_controls(
    state: &Rc<RefCell<StudioState>>,
    window: &Window,
    doc: &Document,
    root: &Element,
    canvas: &HtmlCanvasElement,
) {
    if let Some(btn) = q(root, "[data-sim-toggle]") {
        on_event_fn(&btn, "click", state, |m, _| {
            m.engine.playing = !m.engine.playing;
            m.sync_readouts_and_contracts(0.0, true);
            m.render();
        });
    }
    if let Some(btn) = q(root, "[data-sim-reset]") {
        on_event_fn(&btn, "click", state, |m, _| {
            m.engine.reset();
            m.sync_readouts_and_contracts(0.0, true);
            m.render();
        });
    }
    if let Some(btn) = q(root, "[data-sim-scenario]") {
        on_event_fn(&btn, "click", state, |m, _| {
            m.engine.mode = match m.engine.mode {
                ControlMode::Ai => ControlMode::Human,
                ControlMode::Human => ControlMode::Ai,
            };
            m.sync_readouts_and_contracts(0.0, true);
        });
    }
    let gen = state.borrow().touch_gen.clone();
    wire_touch_pad(root, state, &gen);
    wire_fullscreen(doc, root, state);
    wire_keyboard_and_pointer(state, window, doc, root, canvas);
    wire_webgl_recovery(state, window, canvas);
}

fn activate_human_input(m: &mut StudioState) {
    m.engine.mode = ControlMode::Human;
    m.engine.playing = true;
    m.sync_readouts_and_contracts(0.0, true);
}

fn exit_fs_fallback(m: &mut StudioState) {
    if m.doc.fullscreen_element().is_none() && m.root.class_list().contains("is-fullscreen") {
        let _ = m.root.class_list().remove_1("is-fullscreen");
        sync_fullscreen_ui(&m.doc, &m.root, m.ui.fullscreen_btn.as_ref());
        m.render();
    }
}

fn handle_keydown(m: &mut StudioState, ev: &KeyboardEvent) {
    if ev.ctrl_key() || ev.meta_key() || ev.alt_key() || is_interactive_child(ev) {
        return;
    }
    let key = ev.key();
    let is_root_focused = m
        .doc
        .active_element()
        .is_some_and(|act| act == m.root || m.root.contains(Some(&act)));
    if is_root_focused
        && matches!(
            key.as_str(),
            "ArrowUp" | "ArrowDown" | "ArrowLeft" | "ArrowRight" | " "
        )
    {
        ev.prevent_default();
    }
    if handle_shortcut_key(m, key.as_str()) {
        return;
    }
    if m.keys.set_key(&key, true) {
        activate_human_input(m);
    }
}

fn handle_shortcut_key(m: &mut StudioState, key: &str) -> bool {
    match key {
        "Escape" => {
            exit_fs_fallback(m);
            clear_all_inputs(m);
            if let Some(h) = m.root.dyn_ref::<HtmlElement>() {
                let _ = h.blur();
            }
            true
        }
        "p" | "P" => {
            m.engine.playing = !m.engine.playing;
            m.sync_readouts_and_contracts(0.0, true);
            true
        }
        "r" | "R" => {
            m.engine.reset();
            m.sync_readouts_and_contracts(0.0, true);
            m.render();
            true
        }
        "m" | "M" => {
            m.engine.mode = match m.engine.mode {
                ControlMode::Ai => ControlMode::Human,
                ControlMode::Human => ControlMode::Ai,
            };
            m.sync_readouts_and_contracts(0.0, true);
            true
        }
        _ => false,
    }
}

fn wire_keyboard_and_pointer(
    state: &Rc<RefCell<StudioState>>,
    window: &Window,
    doc: &Document,
    root: &Element,
    canvas: &HtmlCanvasElement,
) {
    on_key_fn(root, "keydown", state, handle_keydown);
    on_key_fn(root, "keyup", state, |m, ev| {
        let _ = m.keys.set_key(&ev.key(), false);
    });
    on_target_fn(root, "blur", state, clear_all_inputs);
    on_target_fn(window.as_ref(), "blur", state, clear_all_inputs);
    on_target_fn(doc.as_ref(), "visibilitychange", state, clear_all_inputs);
    wire_pointer_events(state, canvas);
}

fn clear_canvas_drag(m: &mut StudioState) {
    if let Some(id) = m.drag_2d.clear() {
        let _ = m.canvas.release_pointer_capture(id);
    }
    if let Some(id) = m.orbit_ptr.take() {
        let _ = m.canvas.release_pointer_capture(id);
    }
    let _ = m.keys.apply_drag(DragDirs::default());
}

fn clear_all_inputs(m: &mut StudioState) {
    clear_canvas_drag(m);
    m.keys.clear();
    clear_touch_active(&m.root, &m.touch_gen);
}

fn clear_touch_active(root: &Element, touch_gen: &Rc<Cell<u32>>) {
    touch_gen.set(touch_gen.get().wrapping_add(1));
    if let Ok(nodes) = root.query_selector_all("[data-touch-key].is-active") {
        for i in 0..nodes.length() {
            if let Some(el) = nodes.item(i).and_then(|n| n.dyn_into::<Element>().ok()) {
                let _ = el.class_list().remove_1("is-active");
            }
        }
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

fn sync_toggle_btn(btn: Option<&Element>, pressed: bool, on_txt: &str, off_txt: &str) {
    if let Some(el) = btn {
        el.set_text_content(Some(if pressed { on_txt } else { off_txt }));
        let _ = el.set_attribute("aria-pressed", if pressed { "true" } else { "false" });
    }
}

fn sync_fullscreen_ui(doc: &Document, root: &Element, btn: Option<&Element>) {
    sync_toggle_btn(
        btn,
        is_fullscreen_active(doc, root),
        "Exit Fullscreen",
        "Fullscreen",
    );
}

fn handle_touch_down(
    ev: &PointerEvent,
    btn: &Element,
    active_ptr: &Cell<Option<(i32, u32)>>,
    cur_gen: u32,
    key: &str,
    state: &Rc<RefCell<StudioState>>,
) {
    ev.prevent_default();
    if active_ptr.get().is_some_and(|(_, g)| g == cur_gen) {
        return;
    }
    let id = ev.pointer_id();
    active_ptr.set(Some((id, cur_gen)));
    let _ = btn.set_pointer_capture(id);
    let _ = btn.class_list().add_1("is-active");
    if let Ok(mut m) = state.try_borrow_mut() {
        if m.keys.set_key(key, true) {
            activate_human_input(&mut m);
        }
    }
}

fn handle_touch_rel(
    ev: &PointerEvent,
    btn: &Element,
    active_ptr: &Cell<Option<(i32, u32)>>,
    cur_gen: u32,
    key: &str,
    state: &Rc<RefCell<StudioState>>,
) {
    let id = ev.pointer_id();
    let Some((pid, g)) = active_ptr.get() else {
        return;
    };
    if pid != id {
        return;
    }
    active_ptr.set(None);
    let _ = btn.release_pointer_capture(id);
    if g == cur_gen {
        ev.prevent_default();
        let _ = btn.class_list().remove_1("is-active");
        if let Ok(mut m) = state.try_borrow_mut() {
            let _ = m.keys.set_key(key, false);
        }
    }
}

fn wire_touch_button(
    btn: &Element,
    key_name: String,
    state: &Rc<RefCell<StudioState>>,
    touch_gen: &Rc<Cell<u32>>,
) {
    let active_ptr = Rc::new(Cell::new(None::<(i32, u32)>));

    let st_down = Rc::clone(state);
    let btn_down = btn.clone();
    let ptr_down = Rc::clone(&active_ptr);
    let gen_down = Rc::clone(touch_gen);
    let key_down = key_name.clone();
    let on_down = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
        handle_touch_down(
            &ev,
            &btn_down,
            &ptr_down,
            gen_down.get(),
            &key_down,
            &st_down,
        );
    });
    let _ = btn.add_event_listener_with_callback("pointerdown", on_down.as_ref().unchecked_ref());
    on_down.forget();

    let st_rel = Rc::clone(state);
    let btn_rel = btn.clone();
    let gen_rel = Rc::clone(touch_gen);
    let on_rel = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
        handle_touch_rel(
            &ev,
            &btn_rel,
            &active_ptr,
            gen_rel.get(),
            &key_name,
            &st_rel,
        );
    });
    for ev_name in ["pointerup", "pointercancel", "pointerleave"] {
        let _ = btn.add_event_listener_with_callback(ev_name, on_rel.as_ref().unchecked_ref());
    }
    on_rel.forget();
}

fn wire_touch_pad(root: &Element, state: &Rc<RefCell<StudioState>>, touch_gen: &Rc<Cell<u32>>) {
    let Ok(nodes) = root.query_selector_all("[data-touch-key]") else {
        return;
    };
    for i in 0..nodes.length() {
        let Some(btn) = nodes.item(i).and_then(|n| n.dyn_into::<Element>().ok()) else {
            continue;
        };
        let Some(key_name) = btn.get_attribute("data-touch-key") else {
            continue;
        };
        if !key_name.is_empty() {
            wire_touch_button(&btn, key_name, state, touch_gen);
        }
    }
}

fn wire_fullscreen_escape(doc: &Document, state: &Rc<RefCell<StudioState>>) {
    on_key_fn(doc.as_ref(), "keydown", state, |m, ev| {
        if ev.key() == "Escape" {
            exit_fs_fallback(m);
            clear_all_inputs(m);
        }
    });
}

fn toggle_fullscreen_mode(m: &mut StudioState, noop_cb: &Closure<dyn FnMut(JsValue)>) {
    if is_fullscreen_active(&m.doc, &m.root) {
        let _ = m.root.class_list().remove_1("is-fullscreen");
        if m.doc.fullscreen_element().is_some() {
            invoke_async_void(m.doc.as_ref(), "exitFullscreen", noop_cb);
        }
    } else {
        let _ = m.root.class_list().add_1("is-fullscreen");
        if m.doc.fullscreen_enabled() {
            invoke_async_void(m.root.as_ref(), "requestFullscreen", noop_cb);
        }
    }
    sync_fullscreen_ui(&m.doc, &m.root, m.ui.fullscreen_btn.as_ref());
    m.render();
}

fn on_fullscreen_change(m: &mut StudioState) {
    if m.doc.fullscreen_element().is_some_and(|el| el == m.root) {
        let _ = m.root.class_list().add_1("is-fullscreen");
    } else if m.doc.fullscreen_element().is_none() {
        let _ = m.root.class_list().remove_1("is-fullscreen");
    }
    sync_fullscreen_ui(&m.doc, &m.root, m.ui.fullscreen_btn.as_ref());
    m.render();
}

fn wire_fullscreen(doc: &Document, root: &Element, state: &Rc<RefCell<StudioState>>) {
    let noop_cb = Closure::<dyn FnMut(JsValue)>::new(|_: JsValue| {});

    if let Some(btn) = q(root, "[data-sim-fullscreen]") {
        let st = Rc::clone(state);
        let cb = Closure::<dyn FnMut(Event)>::new(move |_| {
            if let Ok(mut m) = st.try_borrow_mut() {
                toggle_fullscreen_mode(&mut m, &noop_cb);
            }
        });
        let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    on_target_fn(
        doc.as_ref(),
        "fullscreenchange",
        state,
        on_fullscreen_change,
    );
    wire_fullscreen_escape(doc, state);
}

fn handle_canvas_ptr_down(m: &mut StudioState, ev: &PointerEvent) {
    if ev.pointer_type() == "touch" {
        ev.prevent_default();
    }
    if let Some(h) = m.root.dyn_ref::<HtmlElement>() {
        let _ = h.focus();
    }
    let id = ev.pointer_id();
    let (x, y) = (ev.client_x() as f32, ev.client_y() as f32);
    if m.engine.spec.projection == Projection::Perspective3D {
        if m.orbit_ptr.is_none() {
            m.orbit_ptr = Some(id);
            m.last_ptr_x = x;
            m.last_ptr_y = y;
            let _ = m.canvas.set_pointer_capture(id);
        }
    } else if m.drag_2d.begin(id, x, y) {
        let _ = m.canvas.set_pointer_capture(id);
    }
}

fn handle_canvas_ptr_move(m: &mut StudioState, ev: &PointerEvent) {
    let id = ev.pointer_id();
    if m.engine.spec.projection == Projection::Perspective3D {
        if m.orbit_ptr != Some(id) {
            return;
        }
        let (x, y) = (ev.client_x() as f32, ev.client_y() as f32);
        let (dx, dy) = (x - m.last_ptr_x, y - m.last_ptr_y);
        m.last_ptr_x = x;
        m.last_ptr_y = y;
        m.cam_off.orbit(dx, dy);
        m.render();
    } else if let Some(dirs) = m
        .drag_2d
        .update(id, ev.client_x() as f32, ev.client_y() as f32)
    {
        ev.prevent_default();
        if m.keys.apply_drag(dirs) {
            activate_human_input(m);
        }
    }
}

fn handle_canvas_ptr_up(m: &mut StudioState, ev: &PointerEvent) {
    let id = ev.pointer_id();
    if m.orbit_ptr == Some(id) {
        m.orbit_ptr = None;
        let _ = m.canvas.release_pointer_capture(id);
    }
    if m.drag_2d.active_id() == Some(id) {
        let _ = m.canvas.release_pointer_capture(id);
        if m.drag_2d.end(id) {
            let _ = m.keys.apply_drag(DragDirs::default());
        }
    }
}

fn wire_pointer_events(state: &Rc<RefCell<StudioState>>, canvas: &HtmlCanvasElement) {
    on_ptr_fn(
        canvas.as_ref(),
        "pointerdown",
        state,
        handle_canvas_ptr_down,
    );
    on_ptr_fn(
        canvas.as_ref(),
        "pointermove",
        state,
        handle_canvas_ptr_move,
    );

    for kind in ["pointerup", "pointercancel"] {
        on_ptr_fn(canvas.as_ref(), kind, state, handle_canvas_ptr_up);
    }

    // Wheel zoom with explicit `{ passive: false }`
    let st_wh = Rc::clone(state);
    let wh = Closure::<dyn FnMut(WheelEvent)>::new(move |ev: WheelEvent| {
        let Ok(mut m) = st_wh.try_borrow_mut() else {
            return;
        };
        if m.engine.spec.projection == Projection::Perspective3D {
            ev.prevent_default();
            m.cam_off.zoom(ev.delta_y() as f32);
            m.render();
        }
    });
    let opts = AddEventListenerOptions::new();
    opts.set_passive(false);
    let _ = canvas.add_event_listener_with_callback_and_add_event_listener_options(
        "wheel",
        wh.as_ref().unchecked_ref(),
        &opts,
    );
    wh.forget();
}

fn wire_webgl_recovery(
    state: &Rc<RefCell<StudioState>>,
    window: &Window,
    canvas: &HtmlCanvasElement,
) {
    on_event_fn(canvas, "webglcontextlost", state, |m, ev| {
        ev.prevent_default();
        m.renderer.lose_webgl();
        m.set_poster_visible(true);
    });

    on_target_fn(canvas.as_ref(), "webglcontextrestored", state, |m| {
        if m.canvas.is_connected() {
            let canvas = m.canvas.clone();
            m.renderer.restore_webgl(&canvas);
            m.render();
        }
    });

    on_target_fn(window.as_ref(), "resize", state, |m| {
        if m.canvas.is_connected() {
            m.render();
        }
    });
}

fn wire_select(
    state: &Rc<RefCell<StudioState>>,
    app: &Element,
    selector: &str,
    apply: fn(&mut StudioState, &str) -> bool,
) {
    let Some(el) = q(app, selector) else {
        return;
    };
    let st = Rc::clone(state);
    let cb = Closure::<dyn FnMut(Event)>::new(move |ev: Event| {
        let Some(sel) = ev
            .target()
            .and_then(|t| t.dyn_into::<HtmlSelectElement>().ok())
        else {
            return;
        };
        if let Ok(mut m) = st.try_borrow_mut() {
            if apply(&mut m, &sel.value()) {
                m.sync_builder_controls();
                m.sync_readouts_and_contracts(0.0, true);
                m.render();
            }
        }
    });
    let _ = el.add_event_listener_with_callback("change", cb.as_ref().unchecked_ref());
    cb.forget();
}

fn wire_builder_controls(state: &Rc<RefCell<StudioState>>, app: &Element) {
    wire_select(state, app, "[data-studio-template]", |m, v| {
        let Some(tpl) = TemplateId::from_attr(v) else {
            return false;
        };
        clear_canvas_drag(m);
        m.engine.set_spec(GameSpec::from_template(tpl));
        m.cam_off = CameraOffset::default();
        true
    });
    wire_select(state, app, "[data-studio-proj]", |m, v| {
        let Some(p) = Projection::from_attr(v) else {
            return false;
        };
        clear_canvas_drag(m);
        let mut sp = m.engine.spec.clone();
        sp.projection = p;
        m.engine.set_spec(sp);
        true
    });
    wire_select(state, app, "[data-studio-topo]", |m, v| {
        let Some(t) = Topology::from_attr(v) else {
            return false;
        };
        let mut sp = m.engine.spec.clone();
        sp.topology = t;
        m.engine.set_spec(sp);
        true
    });
    wire_select(state, app, "[data-studio-phys]", |m, v| {
        let Some(ph) = Physics::from_attr(v) else {
            return false;
        };
        let mut sp = m.engine.spec.clone();
        sp.physics = ph;
        m.engine.set_spec(sp);
        true
    });

    wire_slider(state, app, "[data-studio-relics]", |sp, v| {
        sp.relics_per_phase = v as u8
    });
    wire_slider(state, app, "[data-studio-boss]", |sp, v| {
        sp.boss_phases = v as u8
    });
    wire_slider(state, app, "[data-studio-speed]", |sp, v| sp.speed = v);
    wire_slider(state, app, "[data-studio-obstacle]", |sp, v| {
        sp.obstacle_radius = v
    });
}

fn wire_slider(
    state: &Rc<RefCell<StudioState>>,
    app: &Element,
    selector: &str,
    apply: fn(&mut GameSpec, f32),
) {
    let Some(el) = q(app, selector) else {
        return;
    };
    let st = Rc::clone(state);
    let cb = Closure::<dyn FnMut(Event)>::new(move |ev: Event| {
        let Some(inp) = ev
            .target()
            .and_then(|t| t.dyn_into::<HtmlInputElement>().ok())
        else {
            return;
        };
        if let Some(v) = parse_f32_simple(&inp.value()) {
            if let Ok(mut m) = st.try_borrow_mut() {
                let mut sp = m.engine.spec.clone();
                apply(&mut sp, v);
                m.engine.set_spec(sp);
                m.sync_builder_controls();
                m.sync_readouts_and_contracts(0.0, true);
                m.render();
            }
        }
    });
    let _ = el.add_event_listener_with_callback("input", cb.as_ref().unchecked_ref());
    cb.forget();
}

fn wire_workbench_and_exports(state: &Rc<RefCell<StudioState>>, app: &Element) {
    if let Some(el) = q(app, "[data-studio-brain]") {
        let st = Rc::clone(state);
        let cb = Closure::<dyn FnMut(Event)>::new(move |_| {
            fetch_selected_brain(&st);
        });
        let _ = el.add_event_listener_with_callback("change", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    if let Some(el) = q(app, "[data-studio-train]") {
        on_event_fn(&el, "click", state, |m, _| {
            let t0 = now_perf_ms(&m.window);
            let spec = m.engine.spec.clone();
            let seed = spec.seed.wrapping_add(m.engine.steps);
            let _ = train_evolution_strategies(&mut m.brain, &spec, seed);
            let dt = (now_perf_ms(&m.window) - t0).max(0.0);
            let mut msg = String::from("ES +50 eps in ");
            push_f32_fixed(&mut msg, dt as f32, 1);
            msg.push_str(" ms");
            m.sync_brain_meta(&msg);
            m.engine.mode = ControlMode::Ai;
            m.engine.playing = true;
            m.sync_readouts_and_contracts(0.0, true);
        });
    }

    if let Some(el) = q(app, "[data-studio-imitate]") {
        on_event_fn(&el, "click", state, |m, _| {
            if m.imitation.is_empty() {
                m.sync_brain_meta("Play Human mode first");
                return;
            }
            let t0 = now_perf_ms(&m.window);
            let loss = m.imitation.train_sgd_epochs(&mut m.brain, 20, 0.5);
            let dt = (now_perf_ms(&m.window) - t0).max(0.0);
            let mut msg = String::from("SGD 20 epochs ");
            push_f32_fixed(&mut msg, dt as f32, 1);
            msg.push_str(" ms loss=");
            push_f32_fixed(&mut msg, loss, 3);
            m.sync_brain_meta(&msg);
            m.engine.mode = ControlMode::Ai;
            m.sync_readouts_and_contracts(0.0, true);
        });
    }

    let mutant_btns = state.borrow().ui.mutant_btns.clone();
    for (kind, btn) in mutant_btns {
        let cb_fn: fn(&mut StudioState, Event) = match kind {
            MutantKind::Bounds => |m, _| toggle_mutant_ui(m, MutantKind::Bounds),
            MutantKind::Pillar => |m, _| toggle_mutant_ui(m, MutantKind::Pillar),
            MutantKind::Swept => |m, _| toggle_mutant_ui(m, MutantKind::Swept),
            MutantKind::Speed => |m, _| toggle_mutant_ui(m, MutantKind::Speed),
            MutantKind::Relic => |m, _| toggle_mutant_ui(m, MutantKind::Relic),
            MutantKind::Los => |m, _| toggle_mutant_ui(m, MutantKind::Los),
        };
        on_event_fn(&btn, "click", state, cb_fn);
    }

    if let Some(el) = q(app, "[data-studio-export-spec]") {
        on_event_fn(&el, "click", state, |m, _| {
            let json = m.engine.spec.to_json();
            export_text_preview(m, "gamestudio-spec.json", "application/json", &json);
        });
    }
    if let Some(el) = q(app, "[data-studio-export-contract]") {
        on_event_fn(&el, "click", state, |m, _| {
            let res = evaluate_all(&m.engine);
            let yaml = to_pv_contract_yaml(&m.engine.spec, &res);
            export_text_preview(m, "gamestudio-contract.yaml", "text/yaml", &yaml);
        });
    }
    if let Some(el) = q(app, "[data-studio-export-apr]") {
        on_event_fn(&el, "click", state, |m, _| {
            let blob_bytes = m.brain.encode_apr();
            m.sync_brain_meta("Exported APR1 412B");
            trigger_download(
                &m.doc,
                "gamestudio-policy.apr",
                "application/octet-stream",
                &blob_bytes,
            );
        });
    }
}

fn export_text_preview(m: &StudioState, filename: &str, mime: &str, text: &str) {
    if let Some(p) = &m.ui.preview {
        p.set_text_content(Some(text));
    }
    trigger_download(&m.doc, filename, mime, text.as_bytes());
}

fn toggle_mutant_ui(m: &mut StudioState, kind: MutantKind) {
    if m.engine.toggle_mutant(kind) {
        m.engine.playing = true;
        m.sync_readouts_and_contracts(0.0, true);
        m.render();
    }
}

fn is_brain_selected(m: &StudioState, slug: &str) -> bool {
    m.ui.brain_sel.as_ref().is_some_and(|s| s.value() == slug)
}

fn apply_brain_fallback(state: &Rc<RefCell<StudioState>>, slug: &str, msg: &str) {
    if let Ok(mut m) = state.try_borrow_mut() {
        if is_brain_selected(&m, slug) {
            m.brain = preset_brain(slug);
            m.sync_brain_meta(msg);
        }
    }
}

fn selected_brain_meta(
    state: &Rc<RefCell<StudioState>>,
) -> Option<(Window, String, String, String)> {
    let m = state.try_borrow().ok()?;
    let sel = m.ui.brain_sel.as_ref()?;
    let slug = sel.value();
    let opts = sel.query_selector_all("option").ok()?;
    for i in 0..opts.length() {
        let Some(el) = opts.item(i).and_then(|n| n.dyn_into::<Element>().ok()) else {
            continue;
        };
        if el.get_attribute("value").as_deref() != Some(slug.as_str()) {
            continue;
        }
        let url = el.get_attribute("data-apr-url").unwrap_or_default();
        let sha = el.get_attribute("data-sha256").unwrap_or_default();
        if !url.is_empty() && !sha.is_empty() {
            return Some((m.window.clone(), url, sha, slug));
        }
    }
    None
}

fn decode_and_apply_brain(
    state: &Rc<RefCell<StudioState>>,
    slug: &str,
    expected_sha: &str,
    bytes: &[u8],
) {
    let Ok(mut m) = state.try_borrow_mut() else {
        return;
    };
    if !is_brain_selected(&m, slug) {
        return;
    }
    match PolicyMlp::decode_apr(bytes, Some(expected_sha)) {
        Ok(policy) => {
            m.brain = policy;
            let mut msg = String::from("APR1 verified: ");
            msg.push_str(slug);
            m.sync_brain_meta(&msg);
        }
        Err(err) => m.sync_brain_meta(err),
    }
}

fn fetch_selected_brain(state: &Rc<RefCell<StudioState>>) {
    let Some((window, url, expected_sha, slug)) = selected_brain_meta(state) else {
        return;
    };
    let st_ok = Rc::clone(state);
    let slug_ok = slug.clone();
    let on_buf = Closure::once(move |buf: JsValue| {
        let bytes = Uint8Array::new(&buf).to_vec();
        decode_and_apply_brain(&st_ok, &slug_ok, &expected_sha, &bytes);
    });
    let st_err = Rc::clone(state);
    let slug_err = slug.clone();
    let on_err = Closure::once(move |_: JsValue| {
        apply_brain_fallback(&st_err, &slug_err, "APR1 offline fallback");
    });
    let st_resp = Rc::clone(state);
    let slug_resp = slug.clone();
    let on_resp = Closure::once(move |val: JsValue| {
        let Ok(resp) = val.dyn_into::<Response>() else {
            return;
        };
        if !resp.ok() {
            apply_brain_fallback(&st_resp, &slug_resp, "APR1 HTTP fallback");
            return;
        }
        if let Ok(prom) = resp.array_buffer() {
            let _ = prom.then2(&on_buf, &on_err);
            on_buf.forget();
            on_err.forget();
        }
    });
    let st_fe = Rc::clone(state);
    let on_fe = Closure::once(move |_: JsValue| {
        apply_brain_fallback(&st_fe, &slug, "APR1 network fallback");
    });
    let _ = window.fetch_with_str(&url).then2(&on_resp, &on_fe);
    on_resp.forget();
    on_fe.forget();
}

fn trigger_download(doc: &Document, filename: &str, mime: &str, bytes: &[u8]) {
    let arr = Uint8Array::from(bytes);
    let parts = Array::of1(&arr.into());
    let bag = BlobPropertyBag::new();
    bag.set_type(mime);
    let Ok(blob) = Blob::new_with_u8_array_sequence_and_options(&parts, &bag) else {
        return;
    };
    let Ok(url) = Url::create_object_url_with_blob(&blob) else {
        return;
    };
    if let Ok(el) = doc.create_element("a") {
        if let Ok(a) = el.dyn_into::<HtmlAnchorElement>() {
            a.set_href(&url);
            a.set_download(filename);
            if let Some(body) = doc.body() {
                let _ = body.append_child(&a);
                a.click();
                let _ = body.remove_child(&a);
            }
        }
    }
    let _ = Url::revoke_object_url(&url);
}

fn now_perf_ms(window: &Window) -> f64 {
    window.performance().map_or(0.0, |p| p.now())
}

fn is_interactive_child(ev: &KeyboardEvent) -> bool {
    let Some(tgt) = ev.target() else {
        return false;
    };
    let Some(el) = tgt.dyn_ref::<Element>() else {
        return false;
    };
    el.closest("button, input, textarea, select, a, summary")
        .ok()
        .flatten()
        .is_some()
}

fn on_event_fn(
    el: &Element,
    kind: &str,
    state: &Rc<RefCell<StudioState>>,
    f: fn(&mut StudioState, Event),
) {
    let st = Rc::clone(state);
    let cb = Closure::<dyn FnMut(Event)>::new(move |ev: Event| {
        if let Ok(mut m) = st.try_borrow_mut() {
            f(&mut m, ev);
        }
    });
    let _ = el.add_event_listener_with_callback(kind, cb.as_ref().unchecked_ref());
    cb.forget();
}

fn on_target_fn(
    tgt: &web_sys::EventTarget,
    kind: &str,
    state: &Rc<RefCell<StudioState>>,
    f: fn(&mut StudioState),
) {
    let st = Rc::clone(state);
    let cb = Closure::<dyn FnMut(Event)>::new(move |_| {
        if let Ok(mut m) = st.try_borrow_mut() {
            f(&mut m);
        }
    });
    let _ = tgt.add_event_listener_with_callback(kind, cb.as_ref().unchecked_ref());
    cb.forget();
}

fn on_key_fn(
    tgt: &web_sys::EventTarget,
    kind: &str,
    state: &Rc<RefCell<StudioState>>,
    f: fn(&mut StudioState, &KeyboardEvent),
) {
    let st = Rc::clone(state);
    let cb = Closure::<dyn FnMut(KeyboardEvent)>::new(move |ev: KeyboardEvent| {
        if let Ok(mut m) = st.try_borrow_mut() {
            f(&mut m, &ev);
        }
    });
    let _ = tgt.add_event_listener_with_callback(kind, cb.as_ref().unchecked_ref());
    cb.forget();
}

fn on_ptr_fn(
    tgt: &web_sys::EventTarget,
    kind: &str,
    state: &Rc<RefCell<StudioState>>,
    f: fn(&mut StudioState, &PointerEvent),
) {
    let st = Rc::clone(state);
    let cb = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
        if let Ok(mut m) = st.try_borrow_mut() {
            f(&mut m, &ev);
        }
    });
    let _ = tgt.add_event_listener_with_callback(kind, cb.as_ref().unchecked_ref());
    cb.forget();
}

fn step_raf_frame(m: &mut StudioState, ts: f64) -> bool {
    if !m.canvas.is_connected() {
        return false;
    }
    let dt = m.last_ts.map_or(FIXED_DT, |prev| {
        (((ts - prev) * 0.001) as f32).clamp(0.0, 0.05)
    });
    m.last_ts = Some(ts);
    if m.engine.playing {
        m.accum_sec += dt;
        let mut ticks = 0u32;
        while m.accum_sec >= FIXED_DT && ticks < 4 {
            m.accum_sec -= FIXED_DT;
            ticks += 1;
            let human_in = m.keys.to_input();
            let obs = m.engine.observe();
            let phys = m.engine.spec.physics;
            if m.engine.mode == ControlMode::Human
                && (m.engine.steps.is_multiple_of(2) || human_in != InputState::default())
            {
                m.imitation.push(obs, human_in.to_action_4(phys));
            }
            let brain = m.brain.clone();
            m.engine.step_with_brain(&brain, human_in);
        }
        m.render();
        m.sync_readouts_and_contracts(ts, false);
    }
    true
}

fn start_raf(state: Rc<RefCell<StudioState>>) {
    let win = state.borrow().window.clone();
    let f: RafCb = Rc::new(RefCell::new(None));
    let g = Rc::clone(&f);
    let win_inner = win.clone();

    *g.borrow_mut() = Some(Closure::new(move |ts: f64| {
        let keep = match state.try_borrow_mut() {
            Ok(mut m) => step_raf_frame(&mut m, ts),
            Err(_) => {
                if let Some(cb) = f.borrow().as_ref() {
                    let _ = win_inner.request_animation_frame(cb.as_ref().unchecked_ref());
                }
                return;
            }
        };
        if keep {
            if let Some(cb) = f.borrow().as_ref() {
                let _ = win_inner.request_animation_frame(cb.as_ref().unchecked_ref());
            }
        } else {
            f.borrow_mut().take();
        }
    }));

    if let Some(cb) = g.borrow().as_ref() {
        let _ = win.request_animation_frame(cb.as_ref().unchecked_ref());
    };
}
