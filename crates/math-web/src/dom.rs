//! Browser DOM mount, `IntersectionObserver`, `try_borrow_mut()` guards, and
//! `is_connected()`-bounded RAF loop (`wasm32` only).

use std::cell::RefCell;
use std::rc::Rc;

use wasm_bindgen::closure::Closure;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{
    Element, Event, HtmlCanvasElement, HtmlElement, IntersectionObserver,
    IntersectionObserverEntry, IntersectionObserverInit, Window,
};

use crate::math_core::{MathController, MathPreset};
use crate::render2d::Canvas2dRenderer;

type RafSlot = Rc<RefCell<Option<Closure<dyn FnMut()>>>>;

struct MathMount {
    window: Window,
    root: Element,
    canvas: HtmlCanvasElement,
    controller: MathController,
    renderer: Option<Canvas2dRenderer>,
    poster_hidden: bool,
    raf_running: bool,
}

impl MathMount {
    fn now_ms(&self) -> f64 {
        self.window.performance().map_or(0.0, |p| p.now())
    }

    fn set_poster_visible(&mut self, visible: bool) {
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
        self.poster_hidden = !visible;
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
        self.set_text("[data-sim-steps]", &self.controller.steps_text());
        self.set_text("[data-sim-invariant]", self.controller.invariant_text());
        self.set_text("[data-sim-metric]", &self.controller.metric_text());
    }

    fn init_renderer(&mut self) {
        if self.renderer.is_some() {
            return;
        }
        if let Ok(renderer) = Canvas2dRenderer::new(&self.canvas) {
            let dpr = self.window.device_pixel_ratio();
            renderer.render(&self.canvas, dpr, &self.controller);
            self.controller.mark_frame_rendered();
            self.renderer = Some(renderer);
            // Hide poster strictly after first frame has been drawn.
            self.set_poster_visible(false);
            self.sync_toggle_button();
            self.update_readouts();
        } else {
            self.controller.pause();
            self.set_poster_visible(true);
            self.sync_toggle_button();
        }
    }

    /// Returns `false` if the canvas was detached from the DOM (stopping RAF).
    fn tick(&mut self) -> bool {
        if !self.canvas.is_connected() {
            self.raf_running = false;
            return false;
        }
        let now = self.now_ms();
        self.controller.advance_frame();

        if self.controller.should_render_frame() {
            if let Some(renderer) = self.renderer.as_ref() {
                let dpr = self.window.device_pixel_ratio();
                renderer.render(&self.canvas, dpr, &self.controller);
                self.controller.mark_frame_rendered();
                if !self.poster_hidden {
                    self.set_poster_visible(false);
                }
            }
        }

        if self.controller.should_update_readout(now) {
            self.update_readouts();
            self.sync_toggle_button();
        }
        true
    }
}

/// Automatically executed when `math_boot.js` calls `init()`.
#[wasm_bindgen(start)]
pub fn start() {
    let Some(window) = web_sys::window() else {
        return;
    };
    let Some(document) = window.document() else {
        return;
    };
    let selector = "canvas[data-sim-preset]";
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
            .as_deref()
            .and_then(MathPreset::from_name)
        else {
            continue;
        };
        mount_canvas(&window, &canvas, preset, reduced);
    }
}

fn mount_canvas(
    window: &Window,
    canvas: &HtmlCanvasElement,
    preset: MathPreset,
    reduced_motion: bool,
) {
    let _ = canvas.set_attribute("role", "img");
    let _ = canvas.remove_attribute("tabindex");
    if canvas.get_attribute("aria-label").is_none()
        && canvas.get_attribute("aria-labelledby").is_none()
    {
        let _ = canvas.set_attribute("aria-label", "Interactive mathematical visual proof");
    }

    let root = canvas
        .closest("[data-sim-root]")
        .ok()
        .flatten()
        .or_else(|| canvas.parent_element())
        .unwrap_or_else(|| canvas.clone().into());

    let mount = Rc::new(RefCell::new(MathMount {
        window: window.clone(),
        root: root.clone(),
        canvas: canvas.clone(),
        controller: MathController::new(preset, reduced_motion),
        renderer: None,
        poster_hidden: false,
        raf_running: false,
    }));

    if let Ok(m) = mount.try_borrow() {
        m.sync_toggle_button();
        m.update_readouts();
    }

    wire_reduced_motion(window, &mount);
    wire_controls(&root, &mount);
    observe_intersection(canvas, &mount);
}

fn wire_reduced_motion(window: &Window, mount: &Rc<RefCell<MathMount>>) {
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

fn wire_controls(root: &Element, mount: &Rc<RefCell<MathMount>>) {
    if let Ok(Some(btn)) = root.query_selector("[data-sim-toggle]") {
        let m = Rc::clone(mount);
        let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            if let Ok(mut inner) = m.try_borrow_mut() {
                inner.controller.toggle_play();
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
                inner.sync_toggle_button();
                inner.update_readouts();
            }
        });
        let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    if let Ok(Some(btn)) = root.query_selector("[data-sim-step-mode]") {
        let m = Rc::clone(mount);
        let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            if let Ok(mut inner) = m.try_borrow_mut() {
                inner.controller.cycle_mode();
                inner.update_readouts();
            }
        });
        let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
        cb.forget();
    }
}

fn observe_intersection(canvas: &HtmlCanvasElement, mount: &Rc<RefCell<MathMount>>) {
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

fn start_raf_loop(mount: &Rc<RefCell<MathMount>>) {
    {
        let Ok(mut m) = mount.try_borrow_mut() else {
            return;
        };
        if m.raf_running || m.renderer.is_none() || !m.canvas.is_connected() {
            return;
        }
        m.raf_running = true;
    }

    let slot: RafSlot = Rc::new(RefCell::new(None));
    let slot_inner = Rc::clone(&slot);
    let mount_inner = Rc::clone(mount);

    *slot.borrow_mut() = Some(Closure::new(move || {
        let keep_going = mount_inner
            .try_borrow_mut()
            .map_or(true, |mut inner| inner.tick());
        if keep_going {
            if let Ok(inner) = mount_inner.try_borrow() {
                let win = inner.window.clone();
                if let Ok(cb_ref) = slot_inner.try_borrow() {
                    if let Some(cb) = cb_ref.as_ref() {
                        let _ = win.request_animation_frame(cb.as_ref().unchecked_ref());
                    }
                }
            }
        } else if let Ok(mut cb_slot) = slot_inner.try_borrow_mut() {
            *cb_slot = None;
        }
    }));

    if let Ok(inner) = mount.try_borrow() {
        let win = inner.window.clone();
        if let Ok(cb_ref) = slot.try_borrow() {
            if let Some(cb) = cb_ref.as_ref() {
                let _ = win.request_animation_frame(cb.as_ref().unchecked_ref());
            }
        }
    }
}
