//! Browser DOM mounting, dual-pane builder controls, scoped keyboard focus safety,
//! `.apr` SHA-256 fetching, live ES/SGD training, `Blob` export, and RAF loop (`wasm32` only).

use std::cell::RefCell;
use std::rc::Rc;

use js_sys::{Array, Uint8Array};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{
    AddEventListenerOptions, Blob, BlobPropertyBag, Document, Element, Event, HtmlAnchorElement,
    HtmlCanvasElement, HtmlElement, HtmlInputElement, HtmlSelectElement, KeyboardEvent,
    PointerEvent, Response, Url, WebGlContextEvent, WheelEvent, Window,
};

use crate::apr_brain::{preset_brain, ImitationBuffer, PolicyMlp, IMITATION_CAP};
use crate::contracts::{evaluate_all, invariant_summary, to_pv_contract_yaml, ContractStatus};
use crate::engine::{
    train_evolution_strategies, ControlMode, Engine, InputState, MutantKind, FIXED_DT,
};
use crate::fmt_util::{parse_f32_simple, push_f32_fixed, push_u32};
use crate::render::{resolve_palette, Renderer};
use crate::scene::{build_scene, CameraOffset, Palette, SceneBatch};
use crate::spec::{GameSpec, Physics, Projection, TemplateId, Topology};

type RafCb = Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>>;

#[derive(Clone, Copy, Default)]
struct HeldKeys {
    w: bool,
    s: bool,
    a: bool,
    d: bool,
    up: bool,
    down: bool,
    left: bool,
    right: bool,
    space: bool,
}

impl HeldKeys {
    fn clear(&mut self) {
        *self = Self::default();
    }

    fn set_key(&mut self, key: &str, down: bool) -> bool {
        match key {
            "w" | "W" => {
                self.w = down;
                true
            }
            "s" | "S" => {
                self.s = down;
                true
            }
            "a" | "A" => {
                self.a = down;
                true
            }
            "d" | "D" => {
                self.d = down;
                true
            }
            "ArrowUp" => {
                self.up = down;
                true
            }
            "ArrowDown" => {
                self.down = down;
                true
            }
            "ArrowLeft" => {
                self.left = down;
                true
            }
            "ArrowRight" => {
                self.right = down;
                true
            }
            " " | "Spacebar" => {
                self.space = down;
                true
            }
            _ => false,
        }
    }

    fn to_input(self) -> InputState {
        InputState {
            forward: self.w || self.up,
            backward: self.s || self.down,
            left: self.a || self.left,
            right: self.d || self.right,
            fire: self.space,
        }
    }
}

struct UiRefs {
    poster: Option<Element>,
    toggle_btn: Option<Element>,
    scenario_btn: Option<Element>,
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
    cam_off: CameraOffset,
    dragging: bool,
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
        if let Some(btn) = &self.ui.toggle_btn {
            let p = self.engine.playing;
            btn.set_text_content(Some(if p { "Pause" } else { "Play" }));
            let _ = btn.set_attribute("aria-pressed", if p { "true" } else { "false" });
        }
        if let Some(btn) = &self.ui.scenario_btn {
            let ai = matches!(self.engine.mode, ControlMode::Ai);
            btn.set_text_content(Some(if ai { "Mode: AI" } else { "Mode: Human" }));
            let _ = btn.set_attribute("aria-pressed", if ai { "true" } else { "false" });
        }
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
        cam_off: CameraOffset::default(),
        dragging: false,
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
    wire_keyboard_and_pointer(state, window, doc, root, canvas);
    wire_webgl_recovery(state, window, canvas);
}

fn handle_keydown(state: &Rc<RefCell<StudioState>>, ev: &KeyboardEvent) {
    if ev.ctrl_key() || ev.meta_key() || ev.alt_key() || is_interactive_child(ev) {
        return;
    }
    let key = ev.key();
    let Ok(mut m) = state.try_borrow_mut() else {
        return;
    };
    let is_root_focused = m.doc.active_element().is_some_and(|act| act == m.root);
    if is_root_focused
        && matches!(
            key.as_str(),
            "ArrowUp" | "ArrowDown" | "ArrowLeft" | "ArrowRight" | " "
        )
    {
        ev.prevent_default();
    }
    if handle_shortcut_key(&mut m, key.as_str()) {
        return;
    }
    if m.keys.set_key(&key, true) {
        m.engine.mode = ControlMode::Human;
        m.engine.playing = true;
        m.sync_readouts_and_contracts(0.0, true);
    }
}

fn handle_shortcut_key(m: &mut StudioState, key: &str) -> bool {
    match key {
        "Escape" => {
            m.keys.clear();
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
    let st_kd = Rc::clone(state);
    let kd = Closure::<dyn FnMut(KeyboardEvent)>::new(move |ev: KeyboardEvent| {
        handle_keydown(&st_kd, &ev);
    });
    let _ = root.add_event_listener_with_callback("keydown", kd.as_ref().unchecked_ref());
    kd.forget();

    let st_ku = Rc::clone(state);
    let ku = Closure::<dyn FnMut(KeyboardEvent)>::new(move |ev: KeyboardEvent| {
        if let Ok(mut m) = st_ku.try_borrow_mut() {
            let _ = m.keys.set_key(&ev.key(), false);
        }
    });
    let _ = root.add_event_listener_with_callback("keyup", ku.as_ref().unchecked_ref());
    ku.forget();

    on_target_fn(root, "blur", state, |m| m.keys.clear());
    on_target_fn(window.as_ref(), "blur", state, |m| m.keys.clear());
    on_target_fn(doc.as_ref(), "visibilitychange", state, |m| m.keys.clear());
    wire_pointer_events(state, canvas);
}

fn wire_pointer_events(state: &Rc<RefCell<StudioState>>, canvas: &HtmlCanvasElement) {
    let st_pd = Rc::clone(state);
    let pd = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
        let Ok(mut m) = st_pd.try_borrow_mut() else {
            return;
        };
        if let Some(h) = m.root.dyn_ref::<HtmlElement>() {
            let _ = h.focus();
        }
        if m.engine.spec.projection == Projection::Perspective3D {
            m.dragging = true;
            m.last_ptr_x = ev.client_x() as f32;
            m.last_ptr_y = ev.client_y() as f32;
            let _ = m.canvas.set_pointer_capture(ev.pointer_id());
        }
    });
    let _ = canvas.add_event_listener_with_callback("pointerdown", pd.as_ref().unchecked_ref());
    pd.forget();

    let st_pm = Rc::clone(state);
    let pm = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
        let Ok(mut m) = st_pm.try_borrow_mut() else {
            return;
        };
        if !m.dragging {
            return;
        }
        let (x, y) = (ev.client_x() as f32, ev.client_y() as f32);
        let (dx, dy) = (x - m.last_ptr_x, y - m.last_ptr_y);
        m.last_ptr_x = x;
        m.last_ptr_y = y;
        m.cam_off.orbit(dx, dy);
        m.render();
    });
    let _ = canvas.add_event_listener_with_callback("pointermove", pm.as_ref().unchecked_ref());
    pm.forget();

    for kind in ["pointerup", "pointercancel"] {
        let st_pu = Rc::clone(state);
        let pu = Closure::<dyn FnMut(PointerEvent)>::new(move |_| {
            if let Ok(mut m) = st_pu.try_borrow_mut() {
                m.dragging = false;
            }
        });
        let _ = canvas.add_event_listener_with_callback(kind, pu.as_ref().unchecked_ref());
        pu.forget();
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
    let st_lost = Rc::clone(state);
    let lost = Closure::<dyn FnMut(WebGlContextEvent)>::new(move |ev: WebGlContextEvent| {
        ev.prevent_default();
        if let Ok(mut m) = st_lost.try_borrow_mut() {
            m.renderer.lose_webgl();
            m.set_poster_visible(true);
        }
    });
    let _ =
        canvas.add_event_listener_with_callback("webglcontextlost", lost.as_ref().unchecked_ref());
    lost.forget();

    let st_rest = Rc::clone(state);
    let rest = Closure::<dyn FnMut(Event)>::new(move |_| {
        if let Ok(mut m) = st_rest.try_borrow_mut() {
            if m.canvas.is_connected() {
                let canvas = m.canvas.clone();
                m.renderer.restore_webgl(&canvas);
                m.render();
            }
        }
    });
    let _ = canvas
        .add_event_listener_with_callback("webglcontextrestored", rest.as_ref().unchecked_ref());
    rest.forget();

    on_target_fn(window.as_ref(), "resize", state, |m| {
        if m.canvas.is_connected() {
            m.render();
        }
    });
}

fn wire_builder_controls(state: &Rc<RefCell<StudioState>>, app: &Element) {
    if let Some(el) = q(app, "[data-studio-template]") {
        on_event_fn(&el, "change", state, |m, ev| {
            let Some(sel) = ev
                .target()
                .and_then(|t| t.dyn_into::<HtmlSelectElement>().ok())
            else {
                return;
            };
            if let Some(tpl) = TemplateId::from_attr(&sel.value()) {
                m.engine.set_spec(GameSpec::from_template(tpl));
                m.cam_off = CameraOffset::default();
                m.sync_builder_controls();
                m.sync_readouts_and_contracts(0.0, true);
                m.render();
            }
        });
    }
    if let Some(el) = q(app, "[data-studio-proj]") {
        on_event_fn(&el, "change", state, |m, ev| {
            let Some(sel) = ev
                .target()
                .and_then(|t| t.dyn_into::<HtmlSelectElement>().ok())
            else {
                return;
            };
            if let Some(p) = Projection::from_attr(&sel.value()) {
                let mut sp = m.engine.spec.clone();
                sp.projection = p;
                m.engine.set_spec(sp);
                m.sync_builder_controls();
                m.sync_readouts_and_contracts(0.0, true);
                m.render();
            }
        });
    }
    if let Some(el) = q(app, "[data-studio-topo]") {
        on_event_fn(&el, "change", state, |m, ev| {
            let Some(sel) = ev
                .target()
                .and_then(|t| t.dyn_into::<HtmlSelectElement>().ok())
            else {
                return;
            };
            if let Some(t) = Topology::from_attr(&sel.value()) {
                let mut sp = m.engine.spec.clone();
                sp.topology = t;
                m.engine.set_spec(sp);
                m.sync_builder_controls();
                m.sync_readouts_and_contracts(0.0, true);
                m.render();
            }
        });
    }
    if let Some(el) = q(app, "[data-studio-phys]") {
        on_event_fn(&el, "change", state, |m, ev| {
            let Some(sel) = ev
                .target()
                .and_then(|t| t.dyn_into::<HtmlSelectElement>().ok())
            else {
                return;
            };
            if let Some(ph) = Physics::from_attr(&sel.value()) {
                let mut sp = m.engine.spec.clone();
                sp.physics = ph;
                m.engine.set_spec(sp);
                m.sync_builder_controls();
                m.sync_readouts_and_contracts(0.0, true);
                m.render();
            }
        });
    }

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

    for &kind in &MutantKind::ALL {
        let mut sel = String::from("button[data-studio-mutant=\"");
        sel.push_str(kind.as_str());
        sel.push_str("\"]");
        if let Some(btn) = q(app, &sel) {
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
    }

    if let Some(el) = q(app, "[data-studio-export-spec]") {
        on_event_fn(&el, "click", state, |m, _| {
            let json = m.engine.spec.to_json();
            if let Some(p) = &m.ui.preview {
                p.set_text_content(Some(&json));
            }
            trigger_download(
                &m.doc,
                "gamestudio-spec.json",
                "application/json",
                json.as_bytes(),
            );
        });
    }
    if let Some(el) = q(app, "[data-studio-export-contract]") {
        on_event_fn(&el, "click", state, |m, _| {
            let res = evaluate_all(&m.engine);
            let yaml = to_pv_contract_yaml(&m.engine.spec, &res);
            if let Some(p) = &m.ui.preview {
                p.set_text_content(Some(&yaml));
            }
            trigger_download(
                &m.doc,
                "gamestudio-contract.yaml",
                "text/yaml",
                yaml.as_bytes(),
            );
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
