//! Browser DOM mount for `[data-bashrs-playground]` (zero `inner_html`, `try_borrow_mut()` everywhere).

use std::cell::RefCell;
use std::rc::Rc;

use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use web_sys::{Element, Event, HtmlTextAreaElement};

use crate::linter::{auto_fix, lint};
use crate::presets::{find_preset, PRESETS};

struct PlaygroundState {
    input: HtmlTextAreaElement,
    output: Option<Element>,
    status: Option<Element>,
    receipt: Option<Element>,
    reset_source: String,
}

impl PlaygroundState {
    fn evaluate(&self) {
        let code = self.input.value();
        let report = lint(&code);
        if let Some(el) = &self.output {
            el.set_text_content(Some(&report.format_output()));
        }
        if let Some(el) = &self.status {
            el.set_text_content(Some(&report.format_status()));
        }
        if let Some(el) = &self.receipt {
            el.set_text_content(Some(&report.receipt));
        }
    }

    fn load_code(&mut self, code: &str, update_reset: bool) {
        if update_reset {
            self.reset_source = code.to_string();
        }
        self.input.set_value(code);
        self.evaluate();
    }
}

/// Mount all `[data-bashrs-playground]` containers in the document.
pub fn mount_all() {
    let Some(window) = web_sys::window() else {
        return;
    };
    let Some(doc) = window.document() else {
        return;
    };
    let Ok(list) = doc.query_selector_all("[data-bashrs-playground]") else {
        return;
    };

    for i in 0..list.length() {
        let Some(node) = list.item(i) else {
            continue;
        };
        let Ok(root) = node.dyn_into::<Element>() else {
            continue;
        };
        mount_one(&root);
    }
}

fn mount_one(root: &Element) {
    if root.get_attribute("data-bashrs-mounted").as_deref() == Some("1") {
        return;
    }
    let Ok(Some(input_el)) = root.query_selector("textarea[data-bashrs-input]") else {
        return;
    };
    let Ok(input) = input_el.dyn_into::<HtmlTextAreaElement>() else {
        return;
    };

    let _ = root.set_attribute("data-bashrs-mounted", "1");

    let initial_code = if input.value().trim().is_empty() {
        let code = PRESETS[0].before_code.to_string();
        input.set_value(&code);
        code
    } else {
        input.value()
    };

    let state = Rc::new(RefCell::new(PlaygroundState {
        input: input.clone(),
        output: root.query_selector("[data-bashrs-output]").ok().flatten(),
        status: root.query_selector("[data-bashrs-status]").ok().flatten(),
        receipt: root.query_selector("[data-bashrs-receipt]").ok().flatten(),
        reset_source: initial_code,
    }));

    if let Ok(st) = state.try_borrow() {
        st.evaluate();
    }

    wire_input(&input, Rc::clone(&state));
    wire_presets(root, Rc::clone(&state));
    wire_autofix(root, Rc::clone(&state));
    wire_reset(root, state);
}

fn wire_input(input: &HtmlTextAreaElement, state: Rc<RefCell<PlaygroundState>>) {
    let cb = Closure::<dyn FnMut(Event)>::new(move |_: Event| {
        if let Ok(st) = state.try_borrow_mut() {
            st.evaluate();
        }
    });
    let _ = input.add_event_listener_with_callback("input", cb.as_ref().unchecked_ref());
    cb.forget();
}

fn wire_presets(root: &Element, state: Rc<RefCell<PlaygroundState>>) {
    let Ok(btns) = root.query_selector_all("button[data-bashrs-preset]") else {
        return;
    };
    for i in 0..btns.length() {
        let Some(node) = btns.item(i) else {
            continue;
        };
        let Ok(btn) = node.dyn_into::<Element>() else {
            continue;
        };
        let Some(preset_id) = btn.get_attribute("data-bashrs-preset") else {
            continue;
        };
        let Some(preset) = find_preset(&preset_id) else {
            continue;
        };
        let st_ref = Rc::clone(&state);
        let cb = Closure::<dyn FnMut(Event)>::new(move |_: Event| {
            if let Ok(mut st) = st_ref.try_borrow_mut() {
                st.load_code(preset.before_code, true);
            }
        });
        let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
        cb.forget();
    }
}

fn wire_autofix(root: &Element, state: Rc<RefCell<PlaygroundState>>) {
    let Ok(Some(btn)) = root.query_selector("button[data-bashrs-autofix]") else {
        return;
    };
    let cb = Closure::<dyn FnMut(Event)>::new(move |_: Event| {
        if let Ok(mut st) = state.try_borrow_mut() {
            let fixed = auto_fix(&st.input.value());
            st.load_code(&fixed, false);
        }
    });
    let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
    cb.forget();
}

fn wire_reset(root: &Element, state: Rc<RefCell<PlaygroundState>>) {
    let Ok(Some(btn)) = root.query_selector("button[data-bashrs-reset]") else {
        return;
    };
    let cb = Closure::<dyn FnMut(Event)>::new(move |_: Event| {
        if let Ok(mut st) = state.try_borrow_mut() {
            let original = st.reset_source.clone();
            st.load_code(&original, false);
        }
    });
    let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
    cb.forget();
}
