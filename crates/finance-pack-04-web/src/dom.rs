//! Browser DOM, getComputedStyle palette, regime selector, continuous parameter sliders, fullscreen, apr-editor & share URL host (`wasm32`).
//! Strictly zero inline `style="..."` attributes (CSP `style-src 'self'`).

use std::cell::RefCell;
use std::rc::Rc;

use js_sys::{Function, Promise, Reflect};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{
    Document, Element, Event, HtmlCanvasElement, HtmlInputElement, HtmlOptionElement,
    HtmlSelectElement, HtmlTextAreaElement, IntersectionObserver, IntersectionObserverEntry,
    KeyboardEvent, Window,
};

use crate::common::{fmt_fixed2, parse_css_color, parse_f64_decimal, Palette, SimPreset};
use crate::housing_hpi::ALL_HOUSING_REGIMES;
use crate::render::Canvas2dRenderer;
use crate::sim::FinancePack04Controller;
use crate::taylor_rule::ALL_REGIMES;

type RafCb = Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>>;

struct SliderBinding {
    key: &'static str,
    is_int: bool,
    input: HtmlInputElement,
    value_el: Element,
}

struct MountedSim {
    window: Window,
    doc: Document,
    scope: Element,
    canvas: HtmlCanvasElement,
    ctrl: FinancePack04Controller,
    renderer: Canvas2dRenderer,
    poster_el: Option<Element>,
    toggle_btn: Option<Element>,
    scenario_btn: Option<Element>,
    fullscreen_btn: Option<Element>,
    regime_sel: Option<HtmlSelectElement>,
    zlb_sel: Option<HtmlSelectElement>,
    sliders: Vec<SliderBinding>,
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
        if let Some(sel) = &self.regime_sel {
            sel.set_value(&self.ctrl.option_index().to_string());
        }
        if let Some(sel) = &self.zlb_sel {
            let zlb = self.ctrl.param_value("zlb_floor").round() as i32;
            sel.set_value(&zlb.to_string());
        }
        self.sync_sliders();
        if let Some(btn) = &self.toggle_btn {
            let playing = self.ctrl.is_playing();
            btn.set_text_content(Some(if playing { "Pause" } else { "Play" }));
            let _ = btn.set_attribute("aria-pressed", if playing { "true" } else { "false" });
        }
    }

    fn sync_sliders(&self) {
        for b in &self.sliders {
            let v = self.ctrl.param_value(b.key);
            let s = if b.is_int {
                (v.round() as i32).to_string()
            } else {
                fmt_fixed2(v)
            };
            b.input.set_value(&s);
            b.value_el.set_text_content(Some(&s));
        }
    }

    fn sync_share_url(&self, spec: &str) {
        let hash = FinancePack04Controller::encode_share_hash(spec);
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
        let Some(node) = nodes.item(i) else {
            continue;
        };
        let Ok(canvas) = node.dyn_into::<HtmlCanvasElement>() else {
            continue;
        };
        if canvas.get_attribute("data-sim-mounted").as_deref() == Some("1") {
            continue;
        }
        let Some(attr) = canvas.get_attribute("data-sim-preset") else {
            continue;
        };
        let Some(preset) = SimPreset::from_attr(&attr) else {
            continue;
        };
        let _ = canvas.set_attribute("data-sim-mounted", "1");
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

fn append_select_options(doc: &Document, sel_el: &Element, labels: &[&str]) {
    for (idx, lbl) in labels.iter().enumerate() {
        if let Ok(opt_el) = doc.create_element("option") {
            if let Ok(opt) = opt_el.dyn_into::<HtmlOptionElement>() {
                opt.set_value(&idx.to_string());
                opt.set_text(lbl);
                let _ = sel_el.append_child(&opt);
            }
        }
    }
}

fn build_preset_select(
    doc: &Document,
    scope: &Element,
    preset: SimPreset,
) -> Option<HtmlSelectElement> {
    let controls = q_sel(scope, ".sim-controls")?;
    let sel_el = doc.create_element("select").ok()?;
    let (sel_id, aria, attr, labels): (&str, &str, &str, Vec<&str>) = match preset {
        SimPreset::TaylorRuleFedFunds => (
            "f07-regime-select",
            "Historical Monetary Regime Preset",
            "data-taylor-regime",
            ALL_REGIMES.iter().map(|r| r.label()).collect(),
        ),
        SimPreset::HousingPriceIndexFhfa => (
            "f08-regime-select",
            "Historical Housing Regime Preset",
            "data-hpi-regime",
            ALL_HOUSING_REGIMES.iter().map(|r| r.label()).collect(),
        ),
    };
    let lbl = doc.create_element("label").ok()?;
    let _ = lbl.set_attribute("for", sel_id);
    lbl.set_text_content(Some("Preset"));
    let _ = sel_el.set_attribute("id", sel_id);
    let _ = sel_el.set_attribute("aria-label", aria);
    let _ = sel_el.set_attribute(attr, "");
    append_select_options(doc, &sel_el, &labels);
    let _ = controls.append_child(&lbl);
    let _ = controls.append_child(&sel_el);
    sel_el.dyn_into::<HtmlSelectElement>().ok()
}

fn append_value_options(doc: &Document, sel_el: &Element, items: &[(&str, &str)]) {
    for &(val, lbl) in items {
        if let Ok(opt_el) = doc.create_element("option") {
            if let Ok(opt) = opt_el.dyn_into::<HtmlOptionElement>() {
                opt.set_value(val);
                opt.set_text(lbl);
                let _ = sel_el.append_child(&opt);
            }
        }
    }
}

fn build_zlb_select(
    doc: &Document,
    scope: &Element,
    preset: SimPreset,
) -> Option<HtmlSelectElement> {
    if preset != SimPreset::TaylorRuleFedFunds {
        return None;
    }
    let controls = q_sel(scope, ".sim-controls")?;
    let lbl = doc.create_element("label").ok()?;
    let _ = lbl.set_attribute("for", "f07-zlb-select");
    lbl.set_text_content(Some("ZLB"));
    let sel_el = doc.create_element("select").ok()?;
    let _ = sel_el.set_attribute("id", "f07-zlb-select");
    let _ = sel_el.set_attribute("aria-label", "Zero Lower Bound Floor");
    let _ = sel_el.set_attribute("data-taylor-zlb", "");
    append_value_options(
        doc,
        &sel_el,
        &[
            ("1", "ZLB Floor (0% min)"),
            ("0", "Unconstrained Shadow Rate"),
        ],
    );
    let _ = controls.append_child(&lbl);
    let _ = controls.append_child(&sel_el);
    sel_el.dyn_into::<HtmlSelectElement>().ok()
}

fn build_one_slider(
    doc: &Document,
    grid: &Element,
    prefix: &str,
    spec: SliderSpec,
) -> Option<SliderBinding> {
    let (key, label, is_int, bounds) = spec;
    let input_id = format!("{prefix}-{key}");
    let wrap = doc.create_element("div").ok()?;
    let _ = wrap.set_attribute("class", "studio-field");
    let lbl = doc.create_element("label").ok()?;
    let _ = lbl.set_attribute("for", &input_id);
    lbl.set_text_content(Some(&format!("{label}: ")));
    let val_span = doc.create_element("span").ok()?;
    let _ = lbl.append_child(&val_span);
    let inp_el = doc.create_element("input").ok()?;
    let _ = inp_el.set_attribute("id", &input_id);
    let _ = inp_el.set_attribute("type", "range");
    let _ = inp_el.set_attribute("class", "studio-slider");
    let _ = inp_el.set_attribute("min", bounds.0);
    let _ = inp_el.set_attribute("max", bounds.1);
    let _ = inp_el.set_attribute("step", bounds.2);
    let _ = inp_el.set_attribute("aria-label", label);
    let _ = wrap.append_child(&lbl);
    let _ = wrap.append_child(&inp_el);
    let _ = grid.append_child(&wrap);
    let input = inp_el.dyn_into::<HtmlInputElement>().ok()?;
    Some(SliderBinding {
        key,
        is_int,
        input,
        value_el: val_span,
    })
}

type SliderSpec = (
    &'static str,
    &'static str,
    bool,
    (&'static str, &'static str, &'static str),
);

const F07_SLIDERS: [SliderSpec; 4] = [
    ("r_star", "Neutral r* (%)", false, ("-2.00", "8.00", "0.25")),
    (
        "pi_star",
        "Target pi* (%)",
        false,
        ("0.00", "10.00", "0.25"),
    ),
    (
        "w_pi",
        "Inflation Weight w_pi",
        false,
        ("0.00", "3.00", "0.10"),
    ),
    (
        "w_y",
        "Output Gap Weight w_y",
        false,
        ("0.00", "3.00", "0.10"),
    ),
];

const F08_SLIDERS: [SliderSpec; 4] = [
    (
        "down_pct",
        "Down Payment (%)",
        false,
        ("0.00", "80.00", "1.00"),
    ),
    (
        "rate_pct",
        "Mortgage Rate (%)",
        false,
        ("0.50", "20.00", "0.10"),
    ),
    ("term_years", "Loan Term (yr)", true, ("5", "40", "1")),
    (
        "base_year",
        "Real HPI Base Year",
        true,
        ("1975", "2024", "1"),
    ),
];

fn build_preset_sliders(doc: &Document, scope: &Element, preset: SimPreset) -> Vec<SliderBinding> {
    let Some(controls) = q_sel(scope, ".sim-controls") else {
        return Vec::new();
    };
    let Ok(grid) = doc.create_element("div") else {
        return Vec::new();
    };
    let _ = grid.set_attribute("class", "studio-sliders");
    let (prefix, attr, specs): (&str, &str, &[SliderSpec]) = match preset {
        SimPreset::TaylorRuleFedFunds => ("f07", "data-taylor-sliders", &F07_SLIDERS),
        SimPreset::HousingPriceIndexFhfa => ("f08", "data-hpi-sliders", &F08_SLIDERS),
    };
    let _ = grid.set_attribute(attr, "");
    let mut out = Vec::new();
    for &spec in specs {
        if let Some(b) = build_one_slider(doc, &grid, prefix, spec) {
            out.push(b);
        }
    }
    if let Some(parent) = controls.parent_node() {
        let _ = parent.insert_before(&grid, controls.next_sibling().as_ref());
    }
    out
}

fn mount_one(
    window: &Window,
    doc: &Document,
    canvas: HtmlCanvasElement,
    preset: SimPreset,
    reduced: bool,
) {
    let scope = find_scope(&canvas, doc);
    let pal = resolve_palette(window, doc, &scope);
    let Ok(renderer) = Canvas2dRenderer::new(&canvas, pal) else {
        return;
    };
    let spec_el = q_sel(&scope, "[data-apr-spec]").and_then(|e| e.dyn_into().ok());
    let share_el = q_sel(&scope, "[data-apr-share-url]").and_then(|e| e.dyn_into().ok());
    let regime_sel = build_preset_select(doc, &scope, preset);
    let zlb_sel = build_zlb_select(doc, &scope, preset);
    let sliders = build_preset_sliders(doc, &scope, preset);

    let mut mounted = MountedSim {
        window: window.clone(),
        doc: doc.clone(),
        scope: scope.clone(),
        poster_el: find_poster(&canvas, &scope),
        canvas: canvas.clone(),
        ctrl: FinancePack04Controller::new(preset, reduced),
        renderer,
        toggle_btn: q_sel(&scope, "[data-sim-toggle]"),
        scenario_btn: q_sel(&scope, "[data-sim-scenario]"),
        fullscreen_btn: q_sel(&scope, "[data-sim-fullscreen]"),
        regime_sel,
        zlb_sel,
        sliders,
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
    bind_buttons(&scope, &state);
    bind_pack_controls(&state);
    bind_zlb_select(&state);
    bind_apr_editor(&scope, &state);
    wire_fullscreen(doc, &scope, &state);
    wire_resize(window, &state);
    observe_visibility(&canvas, &state);
    start_raf(state);
}

fn bind_pack_controls(state: &Rc<RefCell<MountedSim>>) {
    let (sel_opt, slider_refs): (
        Option<HtmlSelectElement>,
        Vec<(&'static str, HtmlInputElement)>,
    ) = {
        let m = state.borrow();
        let s = m.regime_sel.clone();
        let v = m.sliders.iter().map(|b| (b.key, b.input.clone())).collect();
        (s, v)
    };
    if let Some(sel) = sel_opt {
        let st = Rc::clone(state);
        let sel_c = sel.clone();
        let on_change = Closure::<dyn FnMut(Event)>::new(move |_| {
            let idx = sel_c.value().parse::<usize>().unwrap_or(0);
            if let Ok(mut m) = st.try_borrow_mut() {
                m.ctrl.select_option(idx);
                sync_spec_after_ctrl_op(&mut m);
                m.render();
                m.sync_ui(true, 0.0);
            }
        });
        let _ = sel.add_event_listener_with_callback("change", on_change.as_ref().unchecked_ref());
        on_change.forget();
    }
    for (key, inp) in slider_refs {
        let st = Rc::clone(state);
        let inp_c = inp.clone();
        let on_inp = Closure::<dyn FnMut(Event)>::new(move |_| {
            let Some(val) = parse_f64_decimal(&inp_c.value()) else {
                return;
            };
            if let Ok(mut m) = st.try_borrow_mut() {
                m.ctrl.set_param(key, val);
                sync_spec_after_ctrl_op(&mut m);
                m.render();
                m.sync_ui(true, 0.0);
            }
        });
        let _ = inp.add_event_listener_with_callback("input", on_inp.as_ref().unchecked_ref());
        on_inp.forget();
    }
}

fn bind_zlb_select(state: &Rc<RefCell<MountedSim>>) {
    let sel_opt = state.borrow().zlb_sel.clone();
    let Some(sel) = sel_opt else {
        return;
    };
    let st = Rc::clone(state);
    let sel_c = sel.clone();
    let on_change = Closure::<dyn FnMut(Event)>::new(move |_| {
        let Some(val) = parse_f64_decimal(&sel_c.value()) else {
            return;
        };
        if let Ok(mut m) = st.try_borrow_mut() {
            m.ctrl.set_param("zlb_floor", val);
            sync_spec_after_ctrl_op(&mut m);
            m.render();
            m.sync_ui(true, 0.0);
        }
    });
    let _ = sel.add_event_listener_with_callback("change", on_change.as_ref().unchecked_ref());
    on_change.forget();
}

fn init_spec_from_url_or_dom(m: &mut MountedSim) -> String {
    let from_hash = m
        .window
        .location()
        .hash()
        .ok()
        .and_then(|h| FinancePack04Controller::decode_share_hash(&h));
    if let Some(decoded) = from_hash {
        let normalized = if m.ctrl.apply_shared_spec(&decoded) {
            m.ctrl.spec_text()
        } else {
            decoded
        };
        if let Some(ta) = &m.spec_el {
            ta.set_value(&normalized);
        }
        return normalized;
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

fn set_opt_text(el: &Option<Element>, text: &str) {
    if let Some(node) = el {
        node.set_text_content(Some(text));
    }
}

fn sync_spec_after_ctrl_op(m: &mut MountedSim) {
    let spec = m.ctrl.spec_text();
    if let Some(ta) = &m.spec_el {
        ta.set_value(&spec);
    }
    m.sync_share_url(&spec);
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
        sync_spec_after_ctrl_op(m);
    });
    bind_click_action(scope, "[data-sim-scenario]", state, |m| {
        m.ctrl.cycle_scenario();
        sync_spec_after_ctrl_op(m);
    });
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
    let on_esc = Closure::<dyn FnMut(KeyboardEvent)>::new(move |ev: KeyboardEvent| {
        if ev.key() == "Escape" {
            if let Ok(mut m) = st_esc.try_borrow_mut() {
                if is_fullscreen_active(&m.doc, &m.scope) {
                    exit_fullscreen_now(&m.doc, &m.scope, &noop_cb);
                    sync_fullscreen_ui(&m.doc, &m.scope, m.fullscreen_btn.as_ref());
                    m.render();
                    m.sync_ui(true, 0.0);
                }
            }
        }
    });
    let _ = doc.add_event_listener_with_callback("keydown", on_esc.as_ref().unchecked_ref());
    on_esc.forget();
}

fn wire_resize(window: &Window, state: &Rc<RefCell<MountedSim>>) {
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
