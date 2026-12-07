//! Browser DOM, getComputedStyle palette, scoped focus/keyboard lifecycle, and RAF host (`wasm32`).

use std::cell::RefCell;
use std::rc::Rc;

use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use web_sys::{
    Document, Element, Event, HtmlCanvasElement, HtmlElement, IntersectionObserver,
    IntersectionObserverEntry, KeyboardEvent, Window,
};

use crate::common::{parse_css_color, GamePreset, Palette};
use crate::render::Canvas2dRenderer;
use crate::sim::GamesController;

type RafCb = Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>>;

struct MountedSim {
    window: Window,
    canvas: HtmlCanvasElement,
    ctrl: GamesController,
    renderer: Canvas2dRenderer,
    poster_el: Option<Element>,
    toggle_btn: Option<Element>,
    scenario_btn: Option<Element>,
    steps_el: Option<Element>,
    inv_el: Option<Element>,
    metric_el: Option<Element>,
    visible: bool,
    last_ts: Option<f64>,
}

impl MountedSim {
    fn sync_ui(&mut self, force: bool, now_ms: f64) {
        if !force && !self.ctrl.should_update_readout(now_ms) {
            return;
        }
        if let Some(el) = &self.steps_el {
            el.set_text_content(Some(&self.ctrl.game.steps().to_string()));
        }
        if let Some(el) = &self.inv_el {
            el.set_text_content(Some(&self.ctrl.game.invariant_text()));
        }
        if let Some(el) = &self.metric_el {
            el.set_text_content(Some(&self.ctrl.game.metric_text(self.ctrl.ai_mode)));
        }
        if let Some(btn) = &self.toggle_btn {
            let playing = self.ctrl.is_playing();
            btn.set_text_content(Some(if playing { "Pause" } else { "Play" }));
            let _ = btn.set_attribute("aria-pressed", if playing { "true" } else { "false" });
        }
        if let Some(btn) = &self.scenario_btn {
            btn.set_text_content(Some(self.ctrl.scenario_label()));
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
    let mut mounted = MountedSim {
        window: window.clone(),
        poster_el: find_poster(&canvas, &scope),
        canvas: canvas.clone(),
        ctrl: GamesController::new(preset, reduced),
        renderer,
        toggle_btn: q_sel(&scope, "[data-sim-toggle]"),
        scenario_btn: q_sel(&scope, "[data-sim-scenario]"),
        steps_el: q_sel(&scope, "[data-sim-steps]"),
        inv_el: q_sel(&scope, "[data-sim-invariant]"),
        metric_el: q_sel(&scope, "[data-sim-metric]"),
        visible: true,
        last_ts: None,
    };
    mounted.render();
    mounted.sync_ui(true, 0.0);

    let state = Rc::new(RefCell::new(mounted));
    bind_buttons(&scope, &state);
    bind_keyboard_and_lifecycle(window, doc, &scope, &canvas, &state);
    observe_visibility(&canvas, &state);
    start_raf(state);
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

fn bind_canvas_focus(scope: &Element, canvas: &HtmlCanvasElement) {
    let root_el = scope.clone();
    let cb = Closure::<dyn FnMut(Event)>::new(move |_| {
        if let Ok(html_el) = root_el.clone().dyn_into::<HtmlElement>() {
            let _ = html_el.focus();
        }
    });
    let _ = canvas.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
    cb.forget();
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
    bind_canvas_focus(scope, canvas);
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
                m.ctrl.release_capture();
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

fn start_raf(state: Rc<RefCell<MountedSim>>) {
    let win = state.borrow().window.clone();
    let f: RafCb = Rc::new(RefCell::new(None));
    let g = Rc::clone(&f);
    let win_inner = win.clone();

    *g.borrow_mut() = Some(Closure::new(move |ts: f64| {
        let keep = {
            let Ok(mut m) = state.try_borrow_mut() else {
                if let Some(cb) = f.borrow().as_ref() {
                    let _ = win_inner.request_animation_frame(cb.as_ref().unchecked_ref());
                }
                return;
            };
            if !m.canvas.is_connected() {
                false
            } else {
                let dt = m.last_ts.map_or(0.016, |p| (ts - p) * 0.001);
                m.last_ts = Some(ts);
                if m.visible && m.ctrl.is_playing() {
                    m.ctrl.advance_frame(dt);
                }
                if m.ctrl.should_render() {
                    m.render();
                    m.sync_ui(false, ts);
                }
                true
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
