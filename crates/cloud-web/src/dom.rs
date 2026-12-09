//! DOM mounting, `?canvas_only=1` 1080p cinema stage, synchronized 2D diegetic
//! overlay rendering, and `window.__paimlSim` deterministic choreography bridge.

#![cfg(target_arch = "wasm32")]

use crate::geometry::SceneGeometry;
use crate::math3d::OrbitCamera;
use crate::overlay::{build_overlay_layout, DiegeticPill, OverlayLayout, OverlayStyle};
use crate::renderer::WebGlRenderer;
use crate::sim::{AzHealth, LoadBalancerSim};
use crate::skin::{ChampionPromotion, StageSkin, StageSkinId};
use js_sys::{Object, Reflect};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{
    CanvasRenderingContext2d, Document, Element, Event, HtmlCanvasElement, HtmlElement,
    PointerEvent, WheelEvent, Window,
};

const DEFAULT_SEED: u64 = 0xC10D_2026;
const FAILOVER_AZ_INDEX: usize = 2;

const SEL_TOGGLE: &str = "button[data-sim-toggle], button[data-sim-action='toggle-play']";
const SEL_RESET: &str = "button[data-sim-reset], button[data-sim-action='reset']";
const SEL_FAILOVER: &str = "button[data-sim-failover]";
const SEL_STEPS: &str = "[data-sim-steps], [data-sim-readout='sim-days']";
const SEL_INVARIANT: &str = "[data-sim-invariant], [data-sim-readout='energy-drift']";
const SEL_METRIC: &str = "[data-sim-metric], [data-sim-readout='angular-momentum-drift']";
const SEL_POSTER: &str = "[data-sim-poster]";

struct QueryConfig {
    canvas_only: bool,
    manual_step: bool,
    width: u32,
    height: u32,
    seed: u64,
    skin: StageSkin,
}

impl QueryConfig {
    fn from_page(window: &Window, canvas: &HtmlCanvasElement) -> Self {
        let search = window.location().search().unwrap_or_default();
        let mut cfg = Self {
            canvas_only: false,
            manual_step: false,
            width: 1920,
            height: 1080,
            // The page prints this seed, so the simulation must run on it.
            seed: canvas
                .get_attribute("data-sim-seed")
                .and_then(|v| v.parse().ok())
                .unwrap_or(DEFAULT_SEED),
            skin: StageSkin::default(),
        };
        for pair in search.trim_start_matches('?').split('&') {
            cfg.apply_pair(pair);
        }
        cfg
    }

    fn apply_pair(&mut self, pair: &str) {
        if pair.is_empty() {
            return;
        }
        let (k, v) = pair.split_once('=').unwrap_or((pair, "1"));
        self.apply_kv(k, v);
    }

    fn apply_kv(&mut self, k: &str, v: &str) {
        if k == "canvas_only" {
            self.canvas_only = is_truthy(v);
        } else if k == "manual_step" {
            self.manual_step = is_truthy(v);
        } else if k == "w" || k == "width" {
            self.width = parse_clamped(v, self.width, 640, 3840);
        } else if k == "h" || k == "height" {
            self.height = parse_clamped(v, self.height, 360, 2160);
        } else if k == "seed" {
            self.seed = v.parse::<u64>().unwrap_or(self.seed);
        } else if k == "skin" {
            self.skin = StageSkin::from_query(v);
        }
    }
}

fn is_truthy(v: &str) -> bool {
    v == "1" || v.eq_ignore_ascii_case("true")
}

fn parse_clamped(raw: &str, fallback: u32, min: u32, max: u32) -> u32 {
    raw.parse::<u32>().map_or(fallback, |v| v.clamp(min, max))
}

struct AppState {
    sim: LoadBalancerSim,
    camera: OrbitCamera,
    geom: SceneGeometry,
    renderer: WebGlRenderer,
    canvas: HtmlCanvasElement,
    overlay_canvas: Option<HtmlCanvasElement>,
    overlay_ctx: Option<CanvasRenderingContext2d>,
    skin: StageSkin,
    promo: ChampionPromotion,
    cinema_only: bool,
    manual_step: bool,
    locked_size: (u32, u32),
    seed: u64,
    running: bool,
    dragging: bool,
    last_x: f32,
    last_y: f32,
    last_timestamp_ms: Option<f64>,
    frame_counter: u32,
    steps_el: Option<Element>,
    invariant_el: Option<Element>,
    metric_el: Option<Element>,
}

impl AppState {
    fn apply_skin(&mut self, skin: StageSkin) {
        self.skin = skin;
        self.sim.arrival_rate = skin.arrival_rate;
        self.sim.service_rate_per_target = skin.service_rate_per_target;
        self.promo = ChampionPromotion::new();
        if skin.id == StageSkinId::UcModelRegistry {
            self.sim.preferred_az = Some(self.promo.target_az);
        } else {
            self.sim.preferred_az = None;
        }
    }

    fn device_pixel_ratio(&self) -> f64 {
        web_sys::window()
            .map_or(1.0, |w| w.device_pixel_ratio())
            .clamp(1.0, 2.0)
    }

    fn sync_canvas_size(&self) -> (i32, i32) {
        let (w, h) = if self.cinema_only {
            self.locked_size
        } else {
            let dpr = self.device_pixel_ratio();
            let rect = self.canvas.get_bounding_client_rect();
            (
                ((rect.width().max(300.0)) * dpr) as u32,
                ((rect.height().max(220.0)) * dpr) as u32,
            )
        };
        if self.canvas.width() != w || self.canvas.height() != h {
            self.canvas.set_width(w);
            self.canvas.set_height(h);
        }
        if let Some(ov) = &self.overlay_canvas {
            if ov.width() != w || ov.height() != h {
                ov.set_width(w);
                ov.set_height(h);
            }
        }
        (w as i32, h as i32)
    }

    fn update_readouts(&self) {
        if let Some(el) = &self.steps_el {
            el.set_text_content(Some(&self.sim.steps.to_string()));
        }
        if let Some(el) = &self.invariant_el {
            let err = self.sim.littles_law_abs_error();
            let res = self.sim.littles_law_residual() * 100.0;
            let text = format!("|L - λW| = {err:.3} ({res:.1}%)");
            el.set_text_content(Some(&text));
        }
        if let Some(el) = &self.metric_el {
            let healthy = self.sim.healthy_az_count();
            let rps = self.sim.throughput_lambda();
            let p99 = self.sim.p99_ms();
            let text = format!("AZs {healthy}/3 · {rps:.1} req/s · p99 {p99:.0} ms");
            el.set_text_content(Some(&text));
        }
    }

    fn render_frame(&mut self) {
        let (w, h) = self.sync_canvas_size();
        let aspect = (w as f32) / (h.max(1) as f32);
        let eye = self.camera.eye();
        let mvp = self.camera.view_projection(aspect);
        self.geom
            .build_cinema(&self.sim, &self.skin, eye, &self.promo);
        self.renderer.render(
            w,
            h,
            &mvp,
            eye,
            self.skin.rim_tint,
            self.sim.sim_time as f32,
            &self.geom,
        );
        if let Some(ctx) = &self.overlay_ctx {
            let style = if self.cinema_only {
                OverlayStyle::cinema(h as f32)
            } else {
                OverlayStyle::interactive(w as f32, h as f32, self.device_pixel_ratio() as f32)
            };
            let layout = build_overlay_layout(
                &self.sim,
                &self.skin,
                &self.promo,
                &mvp,
                (w as f32, h as f32),
                style,
            );
            draw_overlay_2d(ctx, w as f64, h as f64, &layout);
        }
    }

    fn step_deterministic(&mut self, dt_s: f64) {
        let clamped = dt_s.clamp(0.001, 0.05);
        self.sim.step(clamped);
        self.promo.step(clamped as f32);
        if self.skin.id == StageSkinId::UcModelRegistry && self.promo.progress >= 0.5 {
            self.sim.preferred_az = Some(self.promo.target_az);
        }
        self.camera.tick(clamped as f32, self.dragging);
        self.render_frame();
        self.frame_counter = self.frame_counter.wrapping_add(1);
        if self.frame_counter.is_multiple_of(6) {
            self.update_readouts();
        }
    }

    fn cinema_tween(&mut self, yaw: f32, pitch: f32, dist: f32, dur_s: f32) {
        if self.cinema_only {
            self.camera.animate_to(yaw, pitch, dist, dur_s);
        }
    }

    fn reset_scene(&mut self) {
        self.sim.reset(self.seed);
        let cur_skin = self.skin;
        self.apply_skin(cur_skin);
        self.camera = if self.cinema_only {
            OrbitCamera::cinema()
        } else {
            OrbitCamera::new()
        };
    }

    fn trigger_event(&mut self, name: &str) {
        let key = name.trim().to_ascii_lowercase();
        self.dispatch_event(&key);
        self.render_frame();
        self.update_readouts();
    }

    fn dispatch_event(&mut self, key: &str) {
        match key {
            "failover_az2" | "failover" => self.apply_failover(AzHealth::Tripped),
            "recover" | "recover_az2" => self.apply_failover(AzHealth::Healthy),
            "promote_champion" | "promote" => {
                self.promo.trigger_promote();
                self.cinema_tween(0.20, 0.41, 13.6, 0.70);
            }
            "traffic_spike" | "spike" => self.sim.arrival_rate = self.skin.arrival_rate * 1.85,
            "reset" => self.reset_scene(),
            _ => {}
        }
    }

    fn apply_failover(&mut self, health: AzHealth) {
        self.sim.set_az_health(FAILOVER_AZ_INDEX, health);
        if health == AzHealth::Tripped {
            self.cinema_tween(0.34, 0.44, 13.4, 0.75);
        } else {
            self.cinema_tween(0.26, 0.42, 14.4, 0.80);
        }
    }

    fn tick(&mut self, timestamp_ms: f64) {
        if !timestamp_ms.is_finite() {
            return;
        }
        let dt = match self.last_timestamp_ms {
            Some(prev) if prev.is_finite() => {
                let raw = (timestamp_ms - prev) * 0.001;
                if raw.is_finite() && raw > 0.0 {
                    raw.clamp(0.001, 0.05)
                } else {
                    1.0 / 60.0
                }
            }
            _ => 1.0 / 60.0,
        };
        self.last_timestamp_ms = Some(timestamp_ms);

        if self.running && !self.manual_step {
            self.step_deterministic(dt);
        } else {
            self.camera.tick(dt as f32, self.dragging);
            self.render_frame();
        }
    }
}

/// Mounts the 3D Router/Fleet WebGL2 Cinema Stage onto all matching canvases.
pub fn mount_all() {
    let Some(window) = web_sys::window() else {
        return;
    };
    let Some(document) = window.document() else {
        return;
    };
    let Ok(nodes) = document.query_selector_all("canvas[data-sim-preset='aws_load_balancer']")
    else {
        return;
    };

    for idx in 0..nodes.length() {
        let Some(node) = nodes.item(idx) else {
            continue;
        };
        let Ok(canvas) = node.dyn_into::<HtmlCanvasElement>() else {
            continue;
        };
        mount_canvas(&window, &document, canvas);
    }
}

fn find_scoped(scope: &Option<Element>, document: &Document, selector: &str) -> Option<Element> {
    if let Some(root) = scope {
        if let Ok(Some(found)) = root.query_selector(selector) {
            return Some(found);
        }
    }
    document.query_selector(selector).ok().flatten()
}

fn hide_poster(canvas: &HtmlCanvasElement, scope: &Option<Element>, document: &Document) {
    let stage = canvas.closest(".sim-stage").ok().flatten();
    let poster = stage
        .as_ref()
        .and_then(|el| el.query_selector(SEL_POSTER).ok().flatten())
        .or_else(|| find_scoped(scope, document, SEL_POSTER));
    if let Some(el) = poster {
        let _ = el.set_attribute("hidden", "");
        if let Ok(html) = el.dyn_into::<HtmlElement>() {
            let _ = html.style().set_property("display", "none");
        }
    }
}

/// Strips 100% of website chrome in `?canvas_only=1` mode so the 3D WebGL2 canvas
/// + synchronized 2D overlay fill exact `1920x1080` edge-to-edge.
fn apply_canvas_only_chrome(
    document: &Document,
    canvas: &HtmlCanvasElement,
    overlay: &Option<HtmlCanvasElement>,
) {
    if let Some(body) = document.body() {
        let _ = body.style().set_property("margin", "0");
        let _ = body.style().set_property("padding", "0");
        let _ = body.style().set_property("overflow", "hidden");
        let _ = body.style().set_property("background", "#0a0a0a");
    }
    let hide_sel = "header, nav, footer, .sim-controls, .sim-export-bar, .sim-readouts, \
                    .meta-grid, .math-box, .actions, .eyebrow, .share-brand, h1, h2, p";
    if let Ok(list) = document.query_selector_all(hide_sel) {
        for i in 0..list.length() {
            if let Some(el) = list.item(i).and_then(|n| n.dyn_into::<HtmlElement>().ok()) {
                let _ = el.style().set_property("display", "none");
            }
        }
    }
    if let Ok(Some(stage)) = canvas.closest(".sim-stage") {
        if let Ok(html) = stage.dyn_into::<HtmlElement>() {
            let _ = html.style().set_property("position", "fixed");
            let _ = html.style().set_property("inset", "0");
            let _ = html.style().set_property("width", "100vw");
            let _ = html.style().set_property("height", "100vh");
            let _ = html.style().set_property("margin", "0");
            let _ = html.style().set_property("padding", "0");
            let _ = html.style().set_property("border", "none");
            let _ = html.style().set_property("border-radius", "0");
            let _ = html.style().set_property("background", "#0a0a0a");
            let _ = html.style().set_property("z-index", "9999");
        }
    }
    style_fullscreen_layer(canvas, "1");
    if let Some(ov) = overlay {
        style_fullscreen_layer(ov, "2");
        let _ = ov.style().set_property("pointer-events", "none");
    }
}

fn style_fullscreen_layer(canvas: &HtmlCanvasElement, z: &str) {
    let s = canvas.style();
    let _ = s.set_property("position", "absolute");
    let _ = s.set_property("inset", "0");
    let _ = s.set_property("width", "100%");
    let _ = s.set_property("height", "100%");
    let _ = s.set_property("display", "block");
    let _ = s.set_property("z-index", z);
}

fn create_overlay_canvas(
    document: &Document,
    webgl_canvas: &HtmlCanvasElement,
    cinema_only: bool,
) -> (Option<HtmlCanvasElement>, Option<CanvasRenderingContext2d>) {
    let Ok(el) = document.create_element("canvas") else {
        return (None, None);
    };
    let Ok(ov) = el.dyn_into::<HtmlCanvasElement>() else {
        return (None, None);
    };
    let _ = ov.set_attribute("data-sim-overlay", "diegetic");
    let _ = ov.set_attribute("aria-hidden", "true");
    let s = ov.style();
    let _ = s.set_property("position", "absolute");
    let _ = s.set_property("inset", "0");
    let _ = s.set_property("width", "100%");
    let _ = s.set_property("height", "100%");
    // The site gives every stage canvas an opaque ground, which would hide the scene below.
    let _ = s.set_property("background", "transparent");
    let _ = s.set_property("pointer-events", "none");
    let _ = s.set_property("z-index", "2");

    if let Some(parent) = webgl_canvas.parent_element() {
        if !cinema_only {
            if let Ok(p_html) = parent.clone().dyn_into::<HtmlElement>() {
                let _ = p_html.style().set_property("position", "relative");
            }
        }
        let _ = parent.append_child(&ov);
    }

    let ctx = ov
        .get_context("2d")
        .ok()
        .flatten()
        .and_then(|c| c.dyn_into::<CanvasRenderingContext2d>().ok());
    (Some(ov), ctx)
}

fn draw_overlay_2d(ctx: &CanvasRenderingContext2d, w: f64, h: f64, layout: &OverlayLayout) {
    ctx.clear_rect(0.0, 0.0, w, h);
    let scale = f64::from(layout.scale);

    // Top-left Lesson Beat Title (Obsidian alabaster #ebe7dd, crisp drop shadow)
    ctx.save();
    ctx.set_font(&format!(
        "600 {:.0}px 'IBM Plex Sans', 'Inter', system-ui, sans-serif",
        layout.title_px
    ));
    ctx.set_fill_style_str("#ebe7dd");
    ctx.set_text_baseline("alphabetic");
    ctx.set_shadow_color("rgba(0,0,0,0.75)");
    ctx.set_shadow_blur(8.0 * scale);
    let _ = ctx.fill_text(layout.title, layout.title_x as f64, layout.title_y as f64);
    ctx.restore();

    for pill in &layout.pills {
        draw_pill(ctx, pill, scale);
    }
}

fn draw_pill(ctx: &CanvasRenderingContext2d, pill: &DiegeticPill, scale: f64) {
    ctx.save();
    ctx.set_global_alpha(pill.opacity as f64);

    // Angled 2px leader line + 4px anchor dot connecting pill to 3D world anchor
    if pill.draw_leader {
        let edge_x = if pill.box_x > pill.anchor_x {
            pill.box_x as f64
        } else {
            (pill.box_x + pill.box_w) as f64
        };
        let edge_y = (pill.box_y + pill.box_h * 0.5) as f64;
        ctx.begin_path();
        ctx.move_to(pill.anchor_x as f64, pill.anchor_y as f64);
        ctx.line_to(edge_x, edge_y);
        ctx.set_stroke_style_str(pill.border_hex);
        ctx.set_line_width(2.0 * scale);
        ctx.stroke();

        ctx.begin_path();
        let _ = ctx.arc(
            pill.anchor_x as f64,
            pill.anchor_y as f64,
            4.5 * scale,
            0.0,
            std::f64::consts::TAU,
        );
        ctx.set_fill_style_str(pill.border_hex);
        ctx.fill();
    }

    // Obsidian glass rounded pill body
    let x = pill.box_x as f64;
    let y = pill.box_y as f64;
    let w = pill.box_w as f64;
    let h = pill.box_h as f64;
    let r = (10.0 * scale).min(h * 0.45);
    rounded_rect_path(ctx, x, y, w, h, r);
    ctx.set_fill_style_str("rgba(16, 15, 13, 0.88)");
    ctx.fill();
    ctx.set_stroke_style_str(pill.border_hex);
    ctx.set_line_width(2.0 * scale);
    ctx.stroke();

    // Crisp monospace/sans label text
    ctx.set_font(&format!(
        "600 {:.0}px 'JetBrains Mono', 'Noto Sans Mono', monospace",
        pill.font_px
    ));
    ctx.set_fill_style_str("#ebe7dd");
    ctx.set_text_baseline("middle");
    let _ = ctx.fill_text(&pill.text, x + 20.0 * scale, y + h * 0.52);
    ctx.restore();
}

fn rounded_rect_path(ctx: &CanvasRenderingContext2d, x: f64, y: f64, w: f64, h: f64, r: f64) {
    ctx.begin_path();
    ctx.move_to(x + r, y);
    ctx.line_to(x + w - r, y);
    ctx.quadratic_curve_to(x + w, y, x + w, y + r);
    ctx.line_to(x + w, y + h - r);
    ctx.quadratic_curve_to(x + w, y + h, x + w - r, y + h);
    ctx.line_to(x + r, y + h);
    ctx.quadratic_curve_to(x, y + h, x, y + h - r);
    ctx.line_to(x, y + r);
    ctx.quadratic_curve_to(x, y, x + r, y);
    ctx.close_path();
}

fn mount_canvas(window: &Window, document: &Document, canvas: HtmlCanvasElement) {
    let cfg = QueryConfig::from_page(window, &canvas);
    let Ok(renderer) = WebGlRenderer::new(&canvas) else {
        return;
    };
    let scope = canvas
        .closest("[data-sim-container], .sim-stage, section, article, main")
        .ok()
        .flatten();
    let (overlay_canvas, overlay_ctx) = create_overlay_canvas(document, &canvas, cfg.canvas_only);
    if cfg.canvas_only {
        apply_canvas_only_chrome(document, &canvas, &overlay_canvas);
    }

    let mut app = AppState {
        sim: LoadBalancerSim::new(cfg.seed),
        camera: if cfg.canvas_only {
            OrbitCamera::cinema()
        } else {
            OrbitCamera::new()
        },
        geom: SceneGeometry::new(),
        renderer,
        canvas: canvas.clone(),
        overlay_canvas,
        overlay_ctx,
        skin: cfg.skin,
        promo: ChampionPromotion::new(),
        cinema_only: cfg.canvas_only,
        manual_step: cfg.manual_step,
        locked_size: (cfg.width, cfg.height),
        seed: cfg.seed,
        running: !cfg.manual_step,
        dragging: false,
        last_x: 0.0,
        last_y: 0.0,
        last_timestamp_ms: None,
        frame_counter: 0,
        steps_el: find_scoped(&scope, document, SEL_STEPS),
        invariant_el: find_scoped(&scope, document, SEL_INVARIANT),
        metric_el: find_scoped(&scope, document, SEL_METRIC),
    };
    app.apply_skin(cfg.skin);

    // Pre-warm 60 steps in cinema mode so frame 0 opens with live in-flight packets!
    if cfg.canvas_only {
        for _ in 0..60 {
            app.sim.step(1.0 / 30.0);
        }
    }

    app.render_frame();
    app.update_readouts();
    hide_poster(&canvas, &scope, document);

    let state = Rc::new(RefCell::new(app));
    install_paiml_sim_bridge(window, &state);
    if !cfg.canvas_only {
        wire_pointer_controls(&canvas, &state);
        wire_button_controls(&scope, document, &state);
    }
    start_raf_loop(window, state);
}

/// Exposes deterministic `window.__paimlSim` choreography API for `VIDEO-EXPORT-001`
/// and headless 1080p lesson rendering (`step`, `setSkin`, `triggerEvent`, `setCamera`, `getState`).
fn install_paiml_sim_bridge(window: &Window, state: &Rc<RefCell<AppState>>) {
    let api = Object::new();

    let st_step = Rc::clone(state);
    let step_fn = Closure::<dyn FnMut(f64)>::new(move |dt_ms: f64| {
        if let Ok(mut s) = st_step.try_borrow_mut() {
            s.step_deterministic(dt_ms * 0.001);
        }
    });
    let _ = Reflect::set(&api, &JsValue::from_str("step"), step_fn.as_ref());
    step_fn.forget();

    let st_skin = Rc::clone(state);
    let skin_fn = Closure::<dyn FnMut(String)>::new(move |skin_id: String| {
        if let Ok(mut s) = st_skin.try_borrow_mut() {
            s.apply_skin(StageSkin::from_query(&skin_id));
            s.render_frame();
        }
    });
    let _ = Reflect::set(&api, &JsValue::from_str("setSkin"), skin_fn.as_ref());
    skin_fn.forget();

    let st_ev = Rc::clone(state);
    let ev_fn = Closure::<dyn FnMut(String)>::new(move |ev_name: String| {
        if let Ok(mut s) = st_ev.try_borrow_mut() {
            s.trigger_event(&ev_name);
        }
    });
    let _ = Reflect::set(&api, &JsValue::from_str("triggerEvent"), ev_fn.as_ref());
    ev_fn.forget();

    let st_cam = Rc::clone(state);
    let cam_fn = Closure::<dyn FnMut(f64, f64, f64, f64)>::new(
        move |yaw: f64, pitch: f64, dist: f64, dur_ms: f64| {
            if let Ok(mut s) = st_cam.try_borrow_mut() {
                s.camera.animate_to(
                    yaw as f32,
                    pitch as f32,
                    dist as f32,
                    (dur_ms * 0.001) as f32,
                );
                s.render_frame();
            }
        },
    );
    let _ = Reflect::set(&api, &JsValue::from_str("setCamera"), cam_fn.as_ref());
    cam_fn.forget();

    let st_info = Rc::clone(state);
    let info_fn = Closure::<dyn FnMut() -> String>::new(move || {
        if let Ok(s) = st_info.try_borrow() {
            format!(
                "{{\"skin\":\"{}\",\"steps\":{},\"packets\":{},\"healthy_azs\":{},\"p99_ms\":{:.1}}}",
                s.skin.slug,
                s.sim.steps,
                s.sim.packets.len(),
                s.sim.healthy_az_count(),
                s.sim.p99_ms()
            )
        } else {
            "{}".to_string()
        }
    });
    let _ = Reflect::set(&api, &JsValue::from_str("getState"), info_fn.as_ref());
    info_fn.forget();

    let _ = Reflect::set(window, &JsValue::from_str("__paimlSim"), &api);
}

fn wire_pointer_controls(canvas: &HtmlCanvasElement, state: &Rc<RefCell<AppState>>) {
    wire_pointer_down(canvas, state);
    wire_pointer_move(canvas, state);
    wire_pointer_release(canvas, state);
    wire_wheel_zoom(canvas, state);
}

fn wire_pointer_down(canvas: &HtmlCanvasElement, state: &Rc<RefCell<AppState>>) {
    let st_down = Rc::clone(state);
    let canvas_down = canvas.clone();
    let on_down = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
        if ev.button() != 0 {
            return;
        }
        let _ = canvas_down.set_pointer_capture(ev.pointer_id());
        if let Ok(mut s) = st_down.try_borrow_mut() {
            s.dragging = true;
            s.last_x = ev.client_x() as f32;
            s.last_y = ev.client_y() as f32;
        }
    });
    let _ =
        canvas.add_event_listener_with_callback("pointerdown", on_down.as_ref().unchecked_ref());
    on_down.forget();
}

fn wire_pointer_move(canvas: &HtmlCanvasElement, state: &Rc<RefCell<AppState>>) {
    let st_move = Rc::clone(state);
    let on_move = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
        if let Ok(mut s) = st_move.try_borrow_mut() {
            if !s.dragging {
                return;
            }
            let x = ev.client_x() as f32;
            let y = ev.client_y() as f32;
            let dx = x - s.last_x;
            let dy = y - s.last_y;
            s.last_x = x;
            s.last_y = y;
            s.camera.drag(dx, dy);
        }
    });
    let _ =
        canvas.add_event_listener_with_callback("pointermove", on_move.as_ref().unchecked_ref());
    on_move.forget();
}

fn wire_pointer_release(canvas: &HtmlCanvasElement, state: &Rc<RefCell<AppState>>) {
    for event_name in ["pointerup", "pointercancel", "pointerleave"] {
        let st_up = Rc::clone(state);
        let on_up = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
            if let Ok(mut s) = st_up.try_borrow_mut() {
                s.dragging = false;
            }
        });
        let _ = canvas.add_event_listener_with_callback(event_name, on_up.as_ref().unchecked_ref());
        on_up.forget();
    }
}

fn wire_wheel_zoom(canvas: &HtmlCanvasElement, state: &Rc<RefCell<AppState>>) {
    let st_wheel = Rc::clone(state);
    let on_wheel = Closure::<dyn FnMut(WheelEvent)>::new(move |ev: WheelEvent| {
        ev.prevent_default();
        if let Ok(mut s) = st_wheel.try_borrow_mut() {
            s.camera.zoom(ev.delta_y() as f32);
        }
    });
    let _ = canvas.add_event_listener_with_callback("wheel", on_wheel.as_ref().unchecked_ref());
    on_wheel.forget();
}

fn wire_button_controls(
    scope: &Option<Element>,
    document: &Document,
    state: &Rc<RefCell<AppState>>,
) {
    let toggle_btn = find_scoped(scope, document, SEL_TOGGLE);
    let failover_btn = find_scoped(scope, document, SEL_FAILOVER);
    if let Some(btn) = &toggle_btn {
        wire_toggle_button(btn, state);
    }
    if let Some(btn) = &failover_btn {
        wire_failover_button(btn, state);
    }
    if let Some(btn) = find_scoped(scope, document, SEL_RESET) {
        wire_reset_button(&btn, state, toggle_btn, failover_btn);
    }
}

fn wire_toggle_button(btn: &Element, state: &Rc<RefCell<AppState>>) {
    let st = Rc::clone(state);
    let btn_clone = btn.clone();
    let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
        if let Ok(mut s) = st.try_borrow_mut() {
            s.running = !s.running;
            btn_clone.set_text_content(Some(if s.running { "Pause" } else { "Play" }));
            let _ =
                btn_clone.set_attribute("aria-pressed", if s.running { "false" } else { "true" });
        }
    });
    let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
    cb.forget();
}

fn wire_failover_button(btn: &Element, state: &Rc<RefCell<AppState>>) {
    let st = Rc::clone(state);
    let btn_clone = btn.clone();
    let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
        if let Ok(mut s) = st.try_borrow_mut() {
            let health = s.sim.toggle_az_failover(FAILOVER_AZ_INDEX);
            let (label, pressed) = match health {
                AzHealth::Tripped => ("Recover AZ-1c", "true"),
                AzHealth::Healthy => ("Trip AZ-1c Failover", "false"),
            };
            btn_clone.set_text_content(Some(label));
            let _ = btn_clone.set_attribute("aria-pressed", pressed);
            s.update_readouts();
        }
    });
    let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
    cb.forget();
}

fn wire_reset_button(
    btn: &Element,
    state: &Rc<RefCell<AppState>>,
    toggle_reset: Option<Element>,
    failover_reset: Option<Element>,
) {
    let st = Rc::clone(state);
    let cb = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
        if let Ok(mut s) = st.try_borrow_mut() {
            s.trigger_event("reset");
            s.running = true;
            s.last_timestamp_ms = None;
        }
        if let Some(t_btn) = &toggle_reset {
            t_btn.set_text_content(Some("Pause"));
            let _ = t_btn.set_attribute("aria-pressed", "false");
        }
        if let Some(f_btn) = &failover_reset {
            f_btn.set_text_content(Some("Trip AZ-1c Failover"));
            let _ = f_btn.set_attribute("aria-pressed", "false");
        }
    });
    let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
    cb.forget();
}

type RafSlot = Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>>;

fn start_raf_loop(window: &Window, state: Rc<RefCell<AppState>>) {
    let slot: RafSlot = Rc::new(RefCell::new(None));
    let slot_inner = Rc::clone(&slot);
    let win_inner = window.clone();

    *slot.borrow_mut() = Some(Closure::new(move |ts: f64| {
        let connected = if let Ok(mut s) = state.try_borrow_mut() {
            if !s.canvas.is_connected() {
                false
            } else {
                s.tick(ts);
                true
            }
        } else {
            true
        };
        if !connected {
            *slot_inner.borrow_mut() = None;
            return;
        }
        if let Some(cb) = slot_inner.borrow().as_ref() {
            let _ = win_inner.request_animation_frame(cb.as_ref().unchecked_ref());
        }
    }));

    let guard = slot.borrow();
    if let Some(cb) = guard.as_ref() {
        let _ = window.request_animation_frame(cb.as_ref().unchecked_ref());
    }
}
