//! Live headless-Chrome gameplay mechanics verification across all deployed games.

use crate::catalog::GameTarget;
use crate::cdp::CdpDriver;
use crate::ctx_err;
use crate::pixel::{analyze_png, CanvasAnalysis};
use crate::server::StaticServer;
use serde::Deserialize;

/// Full per-game E2E verification telemetry exported to `game-played.nt` and printed as a table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameRunTelemetry {
    pub slug: String,
    pub game_id: String,
    pub bundle: String,
    pub wasm_compiled: bool,
    pub console_error_count: usize,
    pub http_error_count: usize,
    pub poster_hidden: bool,
    pub canvas_non_blank: bool,
    pub canvas_animated: bool,
    pub steps_advanced: bool,
    pub input_responded: bool,
    pub human_ai_toggled: bool,
    pub key_action_responded: bool,
    pub pause_froze_steps: bool,
    pub resume_advanced_steps: bool,
    pub reset_clean: bool,
    pub invariant_ok: bool,
    pub frame_hash_before: String,
    pub frame_hash_after: String,
    pub steps_before: u64,
    pub steps_after: u64,
    pub invariant_text: String,
    pub metric_text: String,
}

impl GameRunTelemetry {
    /// True iff every playability, rendering, input, and error-free check passed.
    #[must_use]
    pub fn all_passed(&self) -> bool {
        [
            self.wasm_compiled,
            self.console_error_count == 0,
            self.http_error_count == 0,
            self.poster_hidden,
            self.canvas_non_blank,
            self.canvas_animated,
            self.steps_advanced,
            self.steps_after > self.steps_before,
            self.input_responded,
            self.human_ai_toggled,
            self.key_action_responded,
            self.pause_froze_steps,
            self.resume_advanced_steps,
            self.reset_clean,
            self.invariant_ok,
        ]
        .into_iter()
        .all(|ok| ok)
    }
}

#[derive(Deserialize)]
struct ClipRect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

#[derive(Deserialize)]
struct Point2d {
    x: f64,
    y: f64,
}

#[derive(Deserialize)]
struct DomSnapshot {
    steps: u64,
    poster_hidden: bool,
    canvas_visible: bool,
    wasm_mounted: bool,
    scenario_text: String,
    invariant_text: String,
    metric_text: String,
    canvas_clip: ClipRect,
    canvas_center: Point2d,
    scenario_btn: Point2d,
    toggle_btn: Point2d,
    reset_btn: Point2d,
}

const SCROLL_CANVAS_JS: &str = r#"(() => {
  const c = document.querySelector('canvas[data-sim-canvas]');
  if (c) { c.scrollIntoView({ block: 'center', behavior: 'instant' }); }
  return Boolean(c);
})()"#;

const READ_STATE_JS: &str = r#"(() => {
  const q = (s) => document.querySelector(s);
  const center = (el) => {
    if (!el) return { x: 0, y: 0 };
    const r = el.getBoundingClientRect();
    return { x: r.left + r.width * 0.5, y: r.top + r.height * 0.5 };
  };
  const canvas = q('canvas[data-sim-canvas]');
  const poster = q('[data-sim-poster]');
  const stepsEl = q('[data-sim-steps]');
  const invEl = q('[data-sim-invariant]');
  const metEl = q('[data-sim-metric]');
  const scenBtn = q('button[data-sim-scenario]');
  const togBtn = q('[data-sim-toggle]');
  const rstBtn = q('[data-sim-reset]');

  const pStyle = poster ? getComputedStyle(poster).display : 'none';
  const posterHidden = !poster || pStyle === 'none' || poster.hasAttribute('hidden');
  const cStyle = canvas ? getComputedStyle(canvas).visibility : 'hidden';
  const canvasVisible = Boolean(canvas) && cStyle !== 'hidden';
  const rect = canvas ? canvas.getBoundingClientRect() : { left: 0, top: 0, width: 0, height: 0 };
  const steps = stepsEl ? (parseInt((stepsEl.textContent || '0').trim(), 10) || 0) : 0;
  const mountedAttr = canvas ? canvas.getAttribute('data-games-mounted') === '1' : false;

  return {
    steps,
    poster_hidden: posterHidden,
    canvas_visible: canvasVisible,
    wasm_mounted: mountedAttr || (posterHidden && steps > 0),
    scenario_text: scenBtn ? (scenBtn.textContent || '').trim() : '',
    invariant_text: invEl ? (invEl.textContent || '').trim() : '',
    metric_text: metEl ? (metEl.textContent || '').trim() : '',
    canvas_clip: {
      x: rect.left + window.scrollX,
      y: rect.top + window.scrollY,
      w: rect.width,
      h: rect.height
    },
    canvas_center: center(canvas),
    scenario_btn: center(scenBtn),
    toggle_btn: center(togBtn),
    reset_btn: center(rstBtn)
  };
})()"#;

/// Check `[data-sim-invariant]` text across all 2D, 3D, Dracula3D, and Studio games.
#[must_use]
pub fn is_invariant_healthy(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() || !trimmed.is_ascii() || trimmed.eq_ignore_ascii_case("OK") {
        return false;
    }
    let mut saw_ok = false;
    for raw_tok in trimmed.split(|c: char| !c.is_ascii_alphanumeric()) {
        if raw_tok.is_empty() {
            continue;
        }
        let tok = raw_tok.to_ascii_uppercase();
        if matches!(
            tok.as_str(),
            "FAIL"
                | "FAILED"
                | "VIOLATION"
                | "VIOLATED"
                | "ERROR"
                | "BROKEN"
                | "INVALID"
                | "NAN"
                | "INF"
                | "CRASH"
                | "PANIC"
        ) {
            return false;
        }
        if matches!(tok.as_str(), "OK" | "PASS") {
            saw_ok = true;
        }
    }
    saw_ok || (trimmed.starts_with("Z_16 ") && trimmed.contains("z_range=[0,1]"))
}

fn read_snapshot(driver: &mut dyn CdpDriver) -> Result<DomSnapshot, String> {
    let val = driver.eval_json(READ_STATE_JS)?;
    ctx_err("decode DOM snapshot", serde_json::from_value(val))
}

fn is_boot_ready(snap: &DomSnapshot) -> bool {
    snap.wasm_mounted
        && snap.poster_hidden
        && snap.canvas_visible
        && snap.steps > 0
        && snap.canvas_clip.w > 100.0
        && snap.canvas_clip.h > 50.0
}

fn drain_boot_errors(
    driver: &mut dyn CdpDriver,
    server: &StaticServer,
    console_acc: &mut Vec<String>,
    http_acc: &mut Vec<String>,
) {
    console_acc.extend(driver.take_console_errors());
    http_acc.extend(server.take_errors());
}

fn wait_for_boot(
    driver: &mut dyn CdpDriver,
    server: &StaticServer,
    route: &str,
    sleep_ms: &dyn Fn(u64),
) -> Result<DomSnapshot, String> {
    let _ = driver.eval_json(SCROLL_CANVAS_JS)?;
    let mut console_acc = Vec::new();
    let mut http_acc = Vec::new();
    for _ in 0..80 {
        drain_boot_errors(driver, server, &mut console_acc, &mut http_acc);
        if !console_acc.is_empty() || !http_acc.is_empty() {
            return Err(format!(
                "{route}: boot failed with console_errs={console_acc:?}, http_errs={http_acc:?}"
            ));
        }
        let snap = read_snapshot(driver)?;
        if is_boot_ready(&snap) {
            return Ok(snap);
        }
        sleep_ms(100);
    }
    Err(format!(
        "{route}: timed out waiting for WASM boot / poster hide / steps > 0 (console_errs={console_acc:?}, http_errs={http_acc:?})"
    ))
}

fn capture_canvas(
    driver: &mut dyn CdpDriver,
    snap: &DomSnapshot,
) -> Result<CanvasAnalysis, String> {
    let png = driver.capture_clip_png(
        snap.canvas_clip.x,
        snap.canvas_clip.y,
        snap.canvas_clip.w,
        snap.canvas_clip.h,
    )?;
    analyze_png(&png)
}

fn send_key_tap(
    driver: &mut dyn CdpDriver,
    key: &str,
    code: &str,
    vk: i64,
    hold_ms: u64,
    sleep_ms: &dyn Fn(u64),
) -> Result<(), String> {
    driver.key_event("rawKeyDown", key, code, vk)?;
    sleep_ms(hold_ms);
    driver.key_event("keyUp", key, code, vk)?;
    Ok(())
}

fn is_human_mode_label(text: &str) -> bool {
    text.contains("Mode: Human") || text.contains("(Human)")
}

fn exercise_gameplay(
    driver: &mut dyn CdpDriver,
    boot_snap: &DomSnapshot,
    sleep_ms: &dyn Fn(u64),
) -> Result<(bool, bool, DomSnapshot), String> {
    let mode_before = boot_snap.scenario_text.clone();
    driver.click(boot_snap.scenario_btn.x, boot_snap.scenario_btn.y)?;
    sleep_ms(140);
    let toggled1 = read_snapshot(driver)?;
    let human_ai_toggled = !mode_before.is_empty()
        && toggled1.scenario_text != mode_before
        && is_human_mode_label(&toggled1.scenario_text);

    driver.click(toggled1.scenario_btn.x, toggled1.scenario_btn.y)?;
    sleep_ms(140);
    let ai_snap = read_snapshot(driver)?;
    let returned_to_ai = !is_human_mode_label(&ai_snap.scenario_text);

    driver.click(ai_snap.canvas_center.x, ai_snap.canvas_center.y)?;
    sleep_ms(40);
    send_key_tap(driver, " ", "Space", 32, 60, sleep_ms)?;
    send_key_tap(driver, "ArrowLeft", "ArrowLeft", 37, 60, sleep_ms)?;
    send_key_tap(driver, "ArrowUp", "ArrowUp", 38, 60, sleep_ms)?;
    send_key_tap(driver, "ArrowRight", "ArrowRight", 39, 60, sleep_ms)?;
    send_key_tap(driver, "w", "KeyW", 87, 60, sleep_ms)?;

    let after_opt = wait_for_steps_advance(driver, ai_snap.steps, sleep_ms)?;
    let steps_grew = after_opt.is_some();
    let after_snap = after_opt.unwrap_or(ai_snap);
    send_key_tap(driver, "Escape", "Escape", 27, 40, sleep_ms)?;
    let key_responded =
        returned_to_ai && is_human_mode_label(&after_snap.scenario_text) && steps_grew;
    Ok((human_ai_toggled, key_responded, after_snap))
}

fn wait_for_steps_advance(
    driver: &mut dyn CdpDriver,
    baseline_steps: u64,
    sleep_ms: &dyn Fn(u64),
) -> Result<Option<DomSnapshot>, String> {
    for _ in 0..40 {
        sleep_ms(100);
        let snap = read_snapshot(driver)?;
        if snap.steps > baseline_steps {
            return Ok(Some(snap));
        }
    }
    Ok(None)
}

fn wait_for_steps_freeze(
    driver: &mut dyn CdpDriver,
    sleep_ms: &dyn Fn(u64),
) -> Result<bool, String> {
    sleep_ms(380);
    let mut prev = read_snapshot(driver)?;
    for _ in 0..3 {
        sleep_ms(350);
        let cur = read_snapshot(driver)?;
        if cur.steps == prev.steps {
            return Ok(true);
        }
        prev = cur;
    }
    Ok(false)
}

fn exercise_pause_resume(
    driver: &mut dyn CdpDriver,
    snap: &DomSnapshot,
    sleep_ms: &dyn Fn(u64),
) -> Result<(bool, bool, DomSnapshot), String> {
    driver.click(snap.toggle_btn.x, snap.toggle_btn.y)?;
    let pause_froze = wait_for_steps_freeze(driver, sleep_ms)?;
    let paused_snap = read_snapshot(driver)?;

    driver.click(paused_snap.toggle_btn.x, paused_snap.toggle_btn.y)?;
    let resumed_opt = wait_for_steps_advance(driver, paused_snap.steps, sleep_ms)?;
    let resume_advanced = resumed_opt.is_some();
    let resumed = resumed_opt.unwrap_or(paused_snap);
    Ok((pause_froze, resume_advanced, resumed))
}

fn exercise_reset(
    driver: &mut dyn CdpDriver,
    post_input: &DomSnapshot,
    sleep_ms: &dyn Fn(u64),
) -> Result<(bool, DomSnapshot), String> {
    driver.click(post_input.toggle_btn.x, post_input.toggle_btn.y)?;
    let _ = wait_for_steps_freeze(driver, sleep_ms)?;
    let frozen = read_snapshot(driver)?;
    let pre_reset_img = capture_canvas(driver, &frozen)?;

    driver.click(frozen.reset_btn.x, frozen.reset_btn.y)?;
    sleep_ms(80);
    let post1 = read_snapshot(driver)?;
    let post_reset_img = capture_canvas(driver, &post1)?;
    let reset_mutated = post1.steps < frozen.steps || post_reset_img.sha256 != pre_reset_img.sha256;

    driver.click(post1.toggle_btn.x, post1.toggle_btn.y)?;
    let post2_opt = wait_for_steps_advance(driver, post1.steps, sleep_ms)?;
    let post_advanced = post2_opt.is_some();
    let post2 = post2_opt.unwrap_or(post1);
    let post_img = capture_canvas(driver, &post2)?;
    let clean = reset_mutated
        && post_img.is_non_blank
        && is_invariant_healthy(&post2.invariant_text)
        && post_advanced;
    Ok((clean, post2))
}

/// Drive a complete real-browser gameplay test on one `/games/<slug>/` route.
pub fn verify_game_with_driver(
    driver: &mut dyn CdpDriver,
    server: &StaticServer,
    game: &GameTarget,
    sleep_ms: &dyn Fn(u64),
) -> Result<GameRunTelemetry, String> {
    server.take_errors();
    driver.take_console_errors();
    driver.navigate(&server.url(&game.route))?;

    let boot_snap = wait_for_boot(driver, server, &game.route, sleep_ms)?;
    let frame_a = capture_canvas(driver, &boot_snap)?;
    let boot_wasm_mounted = boot_snap.wasm_mounted;
    let boot_poster_hidden = boot_snap.poster_hidden;
    let steps_before = boot_snap.steps;

    let step_snap_opt = wait_for_steps_advance(driver, steps_before, sleep_ms)?;
    let steps_advanced = step_snap_opt.is_some();
    let step_snap = step_snap_opt.unwrap_or(boot_snap);

    let (human_ai_toggled, key_action_responded, post_input_snap) =
        exercise_gameplay(driver, &step_snap, sleep_ms)?;
    let frame_b = capture_canvas(driver, &post_input_snap)?;
    let canvas_non_blank = frame_a.is_non_blank && frame_b.is_non_blank;
    let canvas_animated = frame_a.sha256 != frame_b.sha256;

    let (reset_clean, reset_snap) = exercise_reset(driver, &post_input_snap, sleep_ms)?;
    let (pause_froze_steps, resume_advanced_steps, final_snap) =
        exercise_pause_resume(driver, &reset_snap, sleep_ms)?;

    let console_errs = driver.take_console_errors();
    let http_errs = server.take_errors();
    let invariant_ok = is_invariant_healthy(&final_snap.invariant_text);
    let input_responded = [
        human_ai_toggled,
        key_action_responded,
        pause_froze_steps,
        resume_advanced_steps,
        reset_clean,
    ]
    .into_iter()
    .all(|ok| ok);

    Ok(GameRunTelemetry {
        slug: game.slug.clone(),
        game_id: game.game_id.clone(),
        bundle: game.bundle.clone(),
        wasm_compiled: boot_wasm_mounted && console_errs.is_empty(),
        console_error_count: console_errs.len(),
        http_error_count: http_errs.len(),
        poster_hidden: boot_poster_hidden,
        canvas_non_blank,
        canvas_animated,
        steps_advanced,
        input_responded,
        human_ai_toggled,
        key_action_responded,
        pause_froze_steps,
        resume_advanced_steps,
        reset_clean,
        invariant_ok,
        frame_hash_before: frame_a.sha256,
        frame_hash_after: frame_b.sha256,
        steps_before,
        steps_after: post_input_snap.steps,
        invariant_text: final_snap.invariant_text,
        metric_text: final_snap.metric_text,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::engine::general_purpose::STANDARD;
    use base64::Engine as _;
    use serde_json::json;
    use std::cell::Cell;

    fn encode_rich_png(variant: u8) -> Vec<u8> {
        let mut rgba = vec![0u8; 120 * 60 * 4];
        for y in 0..24 {
            for x in 0..120 {
                let idx = (y * 120 + x) * 4;
                let s = (((x / 2) + usize::from(variant)) % 8) as u8;
                rgba[idx] = 20 + s * 30;
                rgba[idx + 1] = 40 + s * 25;
                rgba[idx + 2] = 70 + s * 20;
                rgba[idx + 3] = 255;
            }
        }
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, 120, 60);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(&rgba).unwrap();
        }
        out
    }

    struct MockDriver {
        steps: u64,
        paused: bool,
        human: bool,
        frame_seq: Cell<u8>,
        boot_ready_after: u32,
        eval_calls: u32,
        invariant_override: Option<String>,
        console_errs: Vec<String>,
    }

    impl CdpDriver for MockDriver {
        fn navigate(&mut self, _url: &str) -> Result<(), String> {
            Ok(())
        }
        fn eval_json(&mut self, expr: &str) -> Result<serde_json::Value, String> {
            if expr == SCROLL_CANVAS_JS {
                return Ok(json!(true));
            }
            self.eval_calls += 1;
            if self.eval_calls > self.boot_ready_after && !self.paused {
                self.steps += 5;
            }
            let ready = self.eval_calls > self.boot_ready_after;
            let inv = self
                .invariant_override
                .clone()
                .unwrap_or_else(|| "game-pong-v1 OK".to_string());
            let scen = if self.human {
                "Mode: Human (Switch)"
            } else {
                "Mode: AI (Switch)"
            };
            Ok(json!({
                "steps": if ready { self.steps } else { 0 },
                "poster_hidden": ready,
                "canvas_visible": ready,
                "wasm_mounted": ready,
                "scenario_text": scen,
                "invariant_text": inv,
                "metric_text": "SCORE 1-0",
                "canvas_clip": { "x": 10.0, "y": 10.0, "w": 200.0, "h": 120.0 },
                "canvas_center": { "x": 110.0, "y": 70.0 },
                "scenario_btn": { "x": 100.0, "y": 200.0 },
                "toggle_btn": { "x": 50.0, "y": 200.0 },
                "reset_btn": { "x": 150.0, "y": 200.0 }
            }))
        }
        fn click(&mut self, x: f64, _y: f64) -> Result<(), String> {
            if (x - 100.0).abs() < 1.0 {
                self.human = !self.human;
            } else if (x - 50.0).abs() < 1.0 {
                self.paused = !self.paused;
            } else if (x - 150.0).abs() < 1.0 {
                self.steps = 0;
            }
            Ok(())
        }
        fn key_event(
            &mut self,
            _kind: &str,
            key: &str,
            _code: &str,
            _vk: i64,
        ) -> Result<(), String> {
            if key == "ArrowLeft" {
                self.human = true;
                self.steps += 3;
            }
            Ok(())
        }
        fn capture_clip_png(
            &mut self,
            _x: f64,
            _y: f64,
            _w: f64,
            _h: f64,
        ) -> Result<Vec<u8>, String> {
            let v = self.frame_seq.get();
            self.frame_seq.set(v.wrapping_add(1));
            let _ = STANDARD.encode([]);
            Ok(encode_rich_png(v))
        }
        fn take_console_errors(&mut self) -> Vec<String> {
            std::mem::take(&mut self.console_errs)
        }
    }

    #[test]
    fn verifies_game_lifecycle_invariant_checks_and_boot_timeout() {
        assert!(is_invariant_healthy("game-pong-v1 OK | |vx|=300"));
        assert!(is_invariant_healthy("SE(2) clear=1.2m near_clip=ok"));
        assert!(is_invariant_healthy("OK (5/5 PASS)"));
        assert!(is_invariant_healthy(
            "Z_16 lane=4 z_range=[0,1] zap=0/1 hits=2"
        ));
        assert!(!is_invariant_healthy(""));
        assert!(!is_invariant_healthy("OK"));
        assert!(!is_invariant_healthy("BROKEN"));
        assert!(!is_invariant_healthy("SMOKE TEST"));
        assert!(!is_invariant_healthy("non-ascii \u{0394}"));
        assert!(!is_invariant_healthy("game-pong-v1 FAIL"));
        assert!(!is_invariant_healthy("VIOLATION studio-los-v1"));

        let dir = std::env::temp_dir().join(format!("ipaiml-run-srv-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let srv = StaticServer::start(dir.clone()).unwrap();
        let target = GameTarget {
            slug: "pong".into(),
            game_id: "GAME-2D-001".into(),
            title: "Pong".into(),
            bundle: "games2d".into(),
            preset: "pong".into(),
            seed: 8001,
            route: "/games/pong/".into(),
            is_studio: false,
        };

        let mut mock = MockDriver {
            steps: 0,
            paused: false,
            human: false,
            frame_seq: Cell::new(0),
            boot_ready_after: 1,
            eval_calls: 0,
            invariant_override: None,
            console_errs: Vec::new(),
        };
        let noop_sleep = |_ms: u64| {};
        let res = verify_game_with_driver(&mut mock, &srv, &target, &noop_sleep).expect("run");
        assert!(res.all_passed(), "{res:?}");
        assert!(!wait_for_steps_freeze(&mut mock, &noop_sleep).unwrap());

        assert!(is_human_mode_label("Mode: Human (Switch)"));
        assert!(is_human_mode_label("Human / AI (Human)"));
        assert!(is_human_mode_label("Mode: Human"));
        assert!(!is_human_mode_label("Mode: AI (Switch)"));
        assert!(!is_human_mode_label("Human / AI (AI)"));
        assert!(!is_human_mode_label("Mode: AI"));

        let mut stuck_err = MockDriver {
            steps: 0,
            paused: false,
            human: false,
            frame_seq: Cell::new(0),
            boot_ready_after: 999,
            eval_calls: 0,
            invariant_override: Some("FAIL".into()),
            console_errs: vec!["err".into()],
        };
        assert!(wait_for_boot(&mut stuck_err, &srv, "/games/pong/", &noop_sleep).is_err());

        let mut stuck_timeout = MockDriver {
            steps: 0,
            paused: false,
            human: false,
            frame_seq: Cell::new(0),
            boot_ready_after: 999,
            eval_calls: 0,
            invariant_override: Some("FAIL".into()),
            console_errs: Vec::new(),
        };
        assert!(verify_game_with_driver(&mut stuck_timeout, &srv, &target, &noop_sleep).is_err());
        assert!(wait_for_steps_advance(&mut stuck_timeout, 100, &noop_sleep)
            .unwrap()
            .is_none());

        drop(srv);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
