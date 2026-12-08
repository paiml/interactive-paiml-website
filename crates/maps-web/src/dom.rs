//! Browser DOM, 3-layer offscreen Canvas2D compositing (`ImageData` `putImageData`),
//! draw-on-demand loop, keyboard/pointer/slider/table wiring, non-fatal `history.replaceState`,
//! and loopback-only `?ws=` binary WebSocket client (`wasm32`).

use std::cell::RefCell;
use std::rc::Rc;

use js_sys::{ArrayBuffer, Uint8Array};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{Clamped, JsCast};
use web_sys::{
    BinaryType, CanvasRenderingContext2d, Document, Element, Event, HtmlCanvasElement,
    HtmlInputElement, HtmlSelectElement, ImageData, KeyboardEvent, MessageEvent, MouseEvent,
    WebSocket, WheelEvent, Window,
};

use crate::atlas_data::{AtlasController, LENSES, STATES};
use crate::live::{decode_delta_frame, validate_ws_url, FeedStatus, MAX_FRAME_BYTES};
use crate::raster::{Framebuffer, LAYER_MARGIN_PX};
use crate::table::TableColumn;

type RafCb = Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>>;
type SharedAtlas = Rc<RefCell<MountedAtlas>>;

struct OffscreenLayer {
    canvas: HtmlCanvasElement,
    ctx: CanvasRenderingContext2d,
}

impl OffscreenLayer {
    fn new(doc: &Document, w: u32, h: u32) -> Option<Self> {
        let canvas = doc
            .create_element("canvas")
            .ok()?
            .dyn_into::<HtmlCanvasElement>()
            .ok()?;
        canvas.set_width(w.max(1));
        canvas.set_height(h.max(1));
        let ctx = canvas
            .get_context("2d")
            .ok()??
            .dyn_into::<CanvasRenderingContext2d>()
            .ok()?;
        Some(Self { canvas, ctx })
    }

    fn upload(&self, fb: &Framebuffer) {
        if self.canvas.width() != fb.width {
            self.canvas.set_width(fb.width);
        }
        if self.canvas.height() != fb.height {
            self.canvas.set_height(fb.height);
        }
        if let Ok(img) =
            ImageData::new_with_u8_clamped_array_and_sh(Clamped(&fb.rgba), fb.width, fb.height)
        {
            let _ = self.ctx.put_image_data(&img, 0.0, 0.0);
        }
    }
}

struct MountedAtlas {
    window: Window,
    canvas: HtmlCanvasElement,
    ctx: CanvasRenderingContext2d,
    base_layer: OffscreenLayer,
    lens_layer: OffscreenLayer,
    overlay_layer: OffscreenLayer,
    ctrl: AtlasController,
    poster_el: Option<Element>,
    status_el: Option<Element>,
    year_label_el: Option<Element>,
    year_slider_el: Option<HtmlInputElement>,
    lens_select_el: Option<HtmlSelectElement>,
    play_btn_el: Option<Element>,
    stats_el: Option<Element>,
    table_body_el: Option<Element>,
    dragging: bool,
    last_x: f64,
    last_y: f64,
    last_step_ms: f64,
    _ws: Option<WebSocket>,
}

fn fmt_fixed2(val: f32, signed: bool) -> String {
    if !val.is_finite() {
        return "NA".to_string();
    }
    let scaled = (f64::from(val) * 100.0).round() as i64;
    let mut s = String::with_capacity(16);
    if scaled < 0 {
        s.push('-');
    } else if signed {
        s.push('+');
    }
    let abs = scaled.unsigned_abs();
    s.push_str(&(abs / 100).to_string());
    s.push('.');
    let frac = abs % 100;
    s.push(char::from(b'0' + (frac / 10) as u8));
    s.push(char::from(b'0' + (frac % 10) as u8));
    s
}

impl MountedAtlas {
    fn sync_hash(&self) {
        let hash = self.ctrl.hash_state().encode();
        if let Ok(history) = self.window.history() {
            let _ = history.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&hash));
        }
    }

    fn sync_stats(&self) {
        let Some(el) = &self.stats_el else {
            return;
        };
        let s = self.ctrl.summary_stats();
        let c = self.ctrl.correlation();
        let lens = self.ctrl.active_lens();
        let mut txt = String::with_capacity(128);
        txt.push_str(lens.label);
        txt.push_str(" | n=");
        txt.push_str(&s.n_valid.to_string());
        txt.push_str(" (NA=");
        txt.push_str(&s.n_missing.to_string());
        txt.push_str(") | med=");
        txt.push_str(&fmt_fixed2(s.median, false));
        txt.push(' ');
        txt.push_str(lens.unit);
        txt.push_str(" | IQR=");
        txt.push_str(&fmt_fixed2(s.iqr, false));
        txt.push_str(" | r=");
        txt.push_str(&fmt_fixed2(c.pearson_r, false));
        txt.push_str(" rho=");
        txt.push_str(&fmt_fixed2(c.spearman_rho, false));
        txt.push_str(" (N=");
        txt.push_str(&c.n_pairs.to_string());
        txt.push_str(") | zoom=");
        txt.push_str(&fmt_fixed2(self.ctrl.viewport.zoom as f32, false));
        txt.push_str("x pan=(");
        txt.push_str(&(self.ctrl.viewport.pan_x.round() as i64).to_string());
        txt.push(',');
        txt.push_str(&(self.ctrl.viewport.pan_y.round() as i64).to_string());
        txt.push(')');
        el.set_text_content(Some(&txt));
    }

    fn sync_table(&self) {
        let Some(tbody) = &self.table_body_el else {
            return;
        };
        let Some(doc) = self.window.document() else {
            return;
        };
        tbody.set_text_content(Some(""));
        for (rank, row) in self.ctrl.table.visible_rows() {
            let Ok(tr) = doc.create_element("tr") else {
                continue;
            };
            let cols = [
                rank.to_string(),
                row.abbr.to_string(),
                fmt_fixed2(row.value, false),
                fmt_fixed2(row.yoy_delta, true),
            ];
            for cell_txt in cols {
                if let Ok(td) = doc.create_element("td") {
                    td.set_text_content(Some(&cell_txt));
                    let _ = tr.append_child(&td);
                }
            }
            let _ = tbody.append_child(&tr);
        }
    }

    fn sync_ui(&self) {
        if let Some(el) = &self.status_el {
            el.set_text_content(Some(self.ctrl.live.status.label()));
        }
        if let Some(el) = &self.year_label_el {
            el.set_text_content(Some(&self.ctrl.live.year.to_string()));
        }
        if let Some(slider) = &self.year_slider_el {
            slider.set_value(&self.ctrl.live.year.to_string());
        }
        if let Some(sel) = &self.lens_select_el {
            sel.set_value(&self.ctrl.lens_id.to_string());
        }
        if let Some(btn) = &self.play_btn_el {
            let playing = self.ctrl.live.playing;
            btn.set_text_content(Some(if playing { "Pause" } else { "Play" }));
            let _ = btn.set_attribute("aria-pressed", if playing { "true" } else { "false" });
        }
        self.sync_stats();
        self.sync_table();
    }

    fn upload_dirty_layers(&mut self, base: bool, lens: bool, overlay: bool) {
        if base {
            self.base_layer.upload(&self.ctrl.layers.base);
        }
        if lens {
            self.lens_layer.upload(&self.ctrl.layers.lens);
        }
        if overlay {
            self.overlay_layer.upload(&self.ctrl.layers.overlay);
        }
    }

    fn sync_canvas_size(&self, w: u32, h: u32) {
        if self.canvas.width() != w {
            self.canvas.set_width(w);
        }
        if self.canvas.height() != h {
            self.canvas.set_height(h);
        }
    }

    fn render(&mut self) {
        let base_dirty = self.ctrl.layers.base_dirty;
        let lens_dirty = self.ctrl.layers.lens_dirty;
        let overlay_dirty = self.ctrl.layers.overlay_dirty;
        if !(base_dirty || lens_dirty || overlay_dirty) {
            return;
        }
        self.ctrl.render_dirty_layers();
        self.upload_dirty_layers(base_dirty, lens_dirty, overlay_dirty);
        self.sync_canvas_size(
            self.ctrl.layers.overlay.width,
            self.ctrl.layers.overlay.height,
        );
        let (bx, by) = self
            .ctrl
            .layers
            .blit_offset(self.ctrl.viewport.pan_x, self.ctrl.viewport.pan_y);
        let _ = self
            .ctx
            .draw_image_with_html_canvas_element(&self.base_layer.canvas, bx, by);
        let _ = self
            .ctx
            .draw_image_with_html_canvas_element(&self.lens_layer.canvas, bx, by);
        let _ = self
            .ctx
            .draw_image_with_html_canvas_element(&self.overlay_layer.canvas, 0.0, 0.0);
        if let Some(poster) = &self.poster_el {
            let _ = poster.set_attribute("hidden", "");
        }
    }
}

fn extract_ws_query_param(window: &Window) -> Option<String> {
    let search = window.location().search().ok()?;
    for pair in search.trim_start_matches('?').split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == "ws" && !v.is_empty() {
                return js_sys::decode_uri_component(v)
                    .ok()
                    .and_then(|s| s.as_string());
            }
        }
    }
    None
}

fn wire_ws_feed(window: &Window, state: &SharedAtlas) {
    let Some(raw_ws) = extract_ws_query_param(window) else {
        return;
    };
    let Ok(valid_url) = validate_ws_url(&raw_ws) else {
        state.borrow_mut().ctrl.live.status = FeedStatus::RejectedRemote;
        return;
    };
    let Ok(ws) = WebSocket::new(&valid_url) else {
        return;
    };
    ws.set_binary_type(BinaryType::Arraybuffer);
    state.borrow_mut().ctrl.live.status = FeedStatus::Connecting;

    let st_open = state.clone();
    let onopen = Closure::<dyn FnMut(Event)>::new(move |_e: Event| {
        let mut s = st_open.borrow_mut();
        s.ctrl.live.status = FeedStatus::ConnectedLoopback;
        s.sync_ui();
    });
    ws.set_onopen(Some(onopen.as_ref().unchecked_ref()));
    onopen.forget();

    let st_msg = state.clone();
    let onmsg = Closure::<dyn FnMut(MessageEvent)>::new(move |e: MessageEvent| {
        if let Ok(ab) = e.data().dyn_into::<ArrayBuffer>() {
            if (ab.byte_length() as usize) > MAX_FRAME_BYTES {
                return;
            }
            let bytes = Uint8Array::new(&ab).to_vec();
            if let Ok(frame) = decode_delta_frame(&bytes) {
                let mut s = st_msg.borrow_mut();
                if s.ctrl.apply_delta(&frame) > 0 {
                    s.render();
                    s.sync_ui();
                }
            }
        }
    });
    ws.set_onmessage(Some(onmsg.as_ref().unchecked_ref()));
    onmsg.forget();

    let st_err = state.clone();
    let onclose = Closure::<dyn FnMut(Event)>::new(move |_e: Event| {
        let mut s = st_err.borrow_mut();
        s.ctrl.live.status = FeedStatus::OfflineStatic;
        s.sync_ui();
    });
    ws.set_onclose(Some(onclose.as_ref().unchecked_ref()));
    ws.set_onerror(Some(onclose.as_ref().unchecked_ref()));
    onclose.forget();
    state.borrow_mut()._ws = Some(ws);
}

fn wire_controls(
    root: &Element,
    lens_select_el: Option<HtmlSelectElement>,
    year_slider_el: Option<HtmlInputElement>,
    play_btn_el: Option<Element>,
    state: &SharedAtlas,
) {
    if let Some(sel) = lens_select_el {
        let st = state.clone();
        let cb = Closure::<dyn FnMut(Event)>::new(move |_e: Event| {
            let mut s = st.borrow_mut();
            if let Some(id) = s
                .lens_select_el
                .as_ref()
                .and_then(|el| el.value().parse::<u8>().ok())
            {
                s.ctrl.set_lens(id);
                s.render();
                s.sync_ui();
                s.sync_hash();
            }
        });
        let _ = sel.add_event_listener_with_callback("change", cb.as_ref().unchecked_ref());
        cb.forget();
    }
    if let Some(slider) = year_slider_el {
        let st = state.clone();
        let cb = Closure::<dyn FnMut(Event)>::new(move |_e: Event| {
            let mut s = st.borrow_mut();
            if let Some(y) = s
                .year_slider_el
                .as_ref()
                .and_then(|el| el.value().parse::<u16>().ok())
            {
                s.ctrl.set_year(y);
                s.render();
                s.sync_ui();
                s.sync_hash();
            }
        });
        let _ = slider.add_event_listener_with_callback("input", cb.as_ref().unchecked_ref());
        cb.forget();
    }
    if let Some(btn) = play_btn_el {
        let st = state.clone();
        let cb = Closure::<dyn FnMut(Event)>::new(move |_e: Event| {
            let mut s = st.borrow_mut();
            s.ctrl.live.toggle_play();
            s.sync_ui();
        });
        let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
        cb.forget();
    }
    wire_zoom_buttons(root, state);
    wire_reset_button(root, state);
    wire_sort_headers(root, state);
}

fn wire_zoom_buttons(root: &Element, state: &SharedAtlas) {
    if let Ok(Some(btn)) = root.query_selector("[data-maps-zoom-in]") {
        let st = state.clone();
        let cb = Closure::<dyn FnMut(Event)>::new(move |_e: Event| {
            let mut s = st.borrow_mut();
            s.ctrl.zoom_in();
            s.render();
            s.sync_ui();
            s.sync_hash();
        });
        let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
        cb.forget();
    }
    if let Ok(Some(btn)) = root.query_selector("[data-maps-zoom-out]") {
        let st = state.clone();
        let cb = Closure::<dyn FnMut(Event)>::new(move |_e: Event| {
            let mut s = st.borrow_mut();
            s.ctrl.zoom_out();
            s.render();
            s.sync_ui();
            s.sync_hash();
        });
        let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
        cb.forget();
    }
}

fn wire_reset_button(root: &Element, state: &SharedAtlas) {
    let Ok(Some(btn)) = root.query_selector("[data-maps-reset]") else {
        return;
    };
    let st = state.clone();
    let cb = Closure::<dyn FnMut(Event)>::new(move |_e: Event| {
        let mut s = st.borrow_mut();
        s.ctrl.reset_all();
        s.render();
        s.sync_ui();
        s.sync_hash();
    });
    let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
    cb.forget();
}

fn canvas_dims_from_rect(canvas: &HtmlCanvasElement) -> (u32, u32) {
    let rect = canvas.get_bounding_client_rect();
    let w = (rect.width().round() as u32).clamp(240, 1600);
    let h = (rect.height().round() as u32).clamp(140, 1000);
    (w, h)
}

fn wire_resize(window: &Window, state: &SharedAtlas) {
    let st = state.clone();
    let cb = Closure::<dyn FnMut(Event)>::new(move |_e: Event| {
        let mut s = st.borrow_mut();
        let (w, h) = canvas_dims_from_rect(&s.canvas);
        if w != s.ctrl.layers.overlay.width || h != s.ctrl.layers.overlay.height {
            s.ctrl.resize(w, h);
            s.render();
        }
    });
    let _ = window.add_event_listener_with_callback("resize", cb.as_ref().unchecked_ref());
    cb.forget();
}

fn wire_sort_headers(root: &Element, state: &SharedAtlas) {
    let Ok(headers) = root.query_selector_all("[data-maps-sort]") else {
        return;
    };
    for i in 0..headers.length() {
        let Some(el) = headers.item(i).and_then(|n| n.dyn_into::<Element>().ok()) else {
            continue;
        };
        let col = match el.get_attribute("data-maps-sort").as_deref() {
            Some("state") => TableColumn::State,
            Some("yoy") => TableColumn::YoYDelta,
            Some("ratio") => TableColumn::NationalRatio,
            _ => TableColumn::Value,
        };
        let st = state.clone();
        let cb = Closure::<dyn FnMut(Event)>::new(move |_e: Event| {
            let mut s = st.borrow_mut();
            s.ctrl.table.toggle_sort(col);
            s.sync_ui();
        });
        let _ = el.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
        cb.forget();
    }
}

fn canvas_coords(canvas: &HtmlCanvasElement, e: &MouseEvent) -> (f64, f64) {
    let rect = canvas.get_bounding_client_rect();
    (
        f64::from(e.client_x()) - rect.left(),
        f64::from(e.client_y()) - rect.top(),
    )
}

fn wire_mouse_move(canvas: &HtmlCanvasElement, state: &SharedAtlas) {
    let st_move = state.clone();
    let on_move = Closure::<dyn FnMut(MouseEvent)>::new(move |e: MouseEvent| {
        let mut s = st_move.borrow_mut();
        let (x, y) = canvas_coords(&s.canvas, &e);
        if s.dragging {
            let (dx, dy) = (x - s.last_x, y - s.last_y);
            s.last_x = x;
            s.last_y = y;
            s.ctrl.pan_by(dx, dy);
            s.render();
            s.sync_stats();
        } else {
            let hit = s.ctrl.pick_screen(x, y);
            if hit != s.ctrl.hovered_cell {
                s.ctrl.hovered_cell = hit;
                s.ctrl.layers.overlay_dirty = true;
                s.render();
            }
        }
    });
    let _ = canvas.add_event_listener_with_callback("mousemove", on_move.as_ref().unchecked_ref());
    on_move.forget();
}

fn wire_mouse_down(canvas: &HtmlCanvasElement, state: &SharedAtlas) {
    let st_down = state.clone();
    let on_down = Closure::<dyn FnMut(MouseEvent)>::new(move |e: MouseEvent| {
        let mut s = st_down.borrow_mut();
        let (x, y) = canvas_coords(&s.canvas, &e);
        s.dragging = true;
        s.last_x = x;
        s.last_y = y;
        if let Some(cell_idx) = s.ctrl.pick_screen(x, y) {
            if e.shift_key() {
                s.ctrl.brush.toggle(cell_idx);
            } else {
                let st_idx = s.ctrl.cells[cell_idx].state_idx;
                s.ctrl.selected_state = (s.ctrl.selected_state != Some(st_idx)).then_some(st_idx);
            }
            s.ctrl.layers.overlay_dirty = true;
            s.render();
            s.sync_ui();
            s.sync_hash();
        }
    });
    let _ = canvas.add_event_listener_with_callback("mousedown", on_down.as_ref().unchecked_ref());
    on_down.forget();
}

fn wire_mouse_up_and_wheel(window: &Window, canvas: &HtmlCanvasElement, state: &SharedAtlas) {
    let st_up = state.clone();
    let on_up = Closure::<dyn FnMut(MouseEvent)>::new(move |_e: MouseEvent| {
        st_up.borrow_mut().dragging = false;
    });
    let _ = window.add_event_listener_with_callback("mouseup", on_up.as_ref().unchecked_ref());
    on_up.forget();

    let st_wheel = state.clone();
    let on_wheel = Closure::<dyn FnMut(WheelEvent)>::new(move |e: WheelEvent| {
        e.prevent_default();
        let mut s = st_wheel.borrow_mut();
        let factor = if e.delta_y() < 0.0 { 1.15 } else { 0.87 };
        let next_zoom = s.ctrl.viewport.zoom * factor;
        s.ctrl.set_zoom(next_zoom);
        s.render();
        s.sync_stats();
    });
    let _ = canvas.add_event_listener_with_callback("wheel", on_wheel.as_ref().unchecked_ref());
    on_wheel.forget();
}

fn wire_pointer_events(window: &Window, canvas: &HtmlCanvasElement, state: &SharedAtlas) {
    wire_mouse_move(canvas, state);
    wire_mouse_down(canvas, state);
    wire_mouse_up_and_wheel(window, canvas, state);
}

fn apply_lens_digit_key(s: &mut MountedAtlas, key: &str) -> bool {
    let bytes = key.as_bytes();
    if bytes.len() != 1 {
        return false;
    }
    let d = bytes[0];
    if !(b'1'..=b'8').contains(&d) || usize::from(d - b'1') >= LENSES.len() {
        return false;
    }
    s.ctrl.set_lens(d - b'1');
    true
}

fn apply_nav_key(s: &mut MountedAtlas, key: &str) -> bool {
    match key {
        "ArrowRight" => s.ctrl.set_year(s.ctrl.live.year + 1),
        "ArrowLeft" => s.ctrl.set_year(s.ctrl.live.year.saturating_sub(1)),
        "+" | "=" => s.ctrl.zoom_in(),
        "-" | "_" => s.ctrl.zoom_out(),
        "0" => s.ctrl.reset_view(),
        "Escape" => {
            s.ctrl.brush.clear_all();
            s.ctrl.selected_state = None;
            s.ctrl.layers.overlay_dirty = true;
        }
        _ => return apply_lens_digit_key(s, key),
    }
    true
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

fn wire_keyboard_events(root: &Element, state: &SharedAtlas) {
    let st = state.clone();
    let cb = Closure::<dyn FnMut(KeyboardEvent)>::new(move |e: KeyboardEvent| {
        if e.ctrl_key() || e.meta_key() || e.alt_key() || is_interactive_target(&e) {
            return;
        }
        let mut s = st.borrow_mut();
        let key = e.key();
        if key == " " {
            e.prevent_default();
            s.ctrl.live.toggle_play();
            s.sync_ui();
        } else if apply_nav_key(&mut s, key.as_str()) {
            s.render();
            s.sync_ui();
            s.sync_hash();
        }
        let _ = STATES.len();
    });
    let _ = root.add_event_listener_with_callback("keydown", cb.as_ref().unchecked_ref());
    cb.forget();
}

fn start_raf_loop(window: &Window, state: &SharedAtlas) {
    let raf_cb: RafCb = Rc::new(RefCell::new(None));
    let raf_cb_clone = raf_cb.clone();
    let st_raf = state.clone();
    let win_raf = window.clone();
    *raf_cb.borrow_mut() = Some(Closure::new(move |ts: f64| {
        {
            let mut s = st_raf.borrow_mut();
            if s.ctrl.live.playing && ts - s.last_step_ms >= 350.0 {
                s.last_step_ms = ts;
                s.ctrl.step_year();
                s.render();
                s.sync_ui();
                s.sync_hash();
            }
        }
        if let Some(ref cb) = *raf_cb_clone.borrow() {
            let _ = win_raf.request_animation_frame(cb.as_ref().unchecked_ref());
        }
    }));
    if let Some(ref cb) = *raf_cb.borrow() {
        let _ = window.request_animation_frame(cb.as_ref().unchecked_ref());
    };
}

pub fn mount_all() {
    let Some(window) = web_sys::window() else {
        return;
    };
    let Some(doc) = window.document() else {
        return;
    };
    let Ok(nodes) = doc.query_selector_all("[data-maps-atlas]") else {
        return;
    };
    for i in 0..nodes.length() {
        if let Some(root) = nodes.item(i).and_then(|n| n.dyn_into::<Element>().ok()) {
            mount_one(&window, &doc, &root);
        }
    }
}

fn mount_one(window: &Window, doc: &Document, root: &Element) {
    let Some(canvas) = root
        .query_selector("canvas")
        .ok()
        .flatten()
        .and_then(|e| e.dyn_into::<HtmlCanvasElement>().ok())
    else {
        return;
    };
    let Some(ctx) = canvas
        .get_context("2d")
        .ok()
        .flatten()
        .and_then(|o| o.dyn_into::<CanvasRenderingContext2d>().ok())
    else {
        return;
    };
    let (w, h) = canvas_dims_from_rect(&canvas);
    let pad = 2 * LAYER_MARGIN_PX as u32;
    let (Some(base_layer), Some(lens_layer), Some(overlay_layer)) = (
        OffscreenLayer::new(doc, w + pad, h + pad),
        OffscreenLayer::new(doc, w + pad, h + pad),
        OffscreenLayer::new(doc, w, h),
    ) else {
        return;
    };

    let mut ctrl = AtlasController::new(w, h);
    if let Ok(hash) = window.location().hash() {
        if !hash.is_empty() {
            ctrl.apply_hash(&hash);
        }
    }

    let year_slider_el = root
        .query_selector("[data-maps-year]")
        .ok()
        .flatten()
        .and_then(|e| e.dyn_into::<HtmlInputElement>().ok());
    let lens_select_el = root
        .query_selector("[data-maps-lens]")
        .ok()
        .flatten()
        .and_then(|e| e.dyn_into::<HtmlSelectElement>().ok());
    let play_btn_el = root.query_selector("[data-maps-play]").ok().flatten();

    let state = Rc::new(RefCell::new(MountedAtlas {
        window: window.clone(),
        canvas: canvas.clone(),
        ctx,
        base_layer,
        lens_layer,
        overlay_layer,
        ctrl,
        poster_el: root.query_selector("[data-maps-poster]").ok().flatten(),
        status_el: root.query_selector("[data-maps-status]").ok().flatten(),
        year_label_el: root.query_selector("[data-maps-year-label]").ok().flatten(),
        year_slider_el: year_slider_el.clone(),
        lens_select_el: lens_select_el.clone(),
        play_btn_el: play_btn_el.clone(),
        stats_el: root.query_selector("[data-maps-stats]").ok().flatten(),
        table_body_el: root.query_selector("[data-maps-table-body]").ok().flatten(),
        dragging: false,
        last_x: 0.0,
        last_y: 0.0,
        last_step_ms: 0.0,
        _ws: None,
    }));

    wire_ws_feed(window, &state);
    wire_controls(root, lens_select_el, year_slider_el, play_btn_el, &state);
    wire_pointer_events(window, &canvas, &state);
    wire_keyboard_events(root, &state);
    wire_resize(window, &state);
    {
        let mut s = state.borrow_mut();
        s.render();
        s.sync_ui();
    }
    start_raf_loop(window, &state);
}
