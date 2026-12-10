//! Deterministic virtual-clock headless-Chrome gameplay verification across all deployed games.

use crate::catalog::GameTarget;
use crate::cdp::CdpDriver;
use crate::clock::{
    flush_compositor_js, probe_canvas_js, reseed_js, step_frames_js, CanvasProbe, DEFAULT_DT_MS,
};
use crate::ctx_err;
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
    pub differential_input_ok: bool,
    pub pause_froze_steps: bool,
    pub resume_advanced_steps: bool,
    pub reset_clean: bool,
    pub resize_responsive: bool,
    pub deterministic_replay: bool,
    pub invariant_ok: bool,
    pub frame_hash_before: String,
    pub frame_hash_after: String,
    pub steps_before: u64,
    pub steps_after: u64,
    pub invariant_text: String,
    pub metric_text: String,
}

impl GameRunTelemetry {
    /// True iff every playability, rendering, input, resize, and error-free check passed.
    #[must_use]
    pub fn all_passed(&self) -> bool {
        self.failed_checks().is_empty()
    }

    /// The names of the checks that failed.
    pub(crate) fn failed_checks(&self) -> Vec<&'static str> {
        [
            ("wasm_compiled", self.wasm_compiled),
            ("console_error_count", self.console_error_count == 0),
            ("http_error_count", self.http_error_count == 0),
            ("poster_hidden", self.poster_hidden),
            ("canvas_non_blank", self.canvas_non_blank),
            ("canvas_animated", self.canvas_animated),
            ("steps_advanced", self.steps_advanced),
            ("steps_after", self.steps_after > self.steps_before),
            ("input_responded", self.input_responded),
            ("human_ai_toggled", self.human_ai_toggled),
            ("key_action_responded", self.key_action_responded),
            ("differential_input_ok", self.differential_input_ok),
            ("pause_froze_steps", self.pause_froze_steps),
            ("resume_advanced_steps", self.resume_advanced_steps),
            ("reset_clean", self.reset_clean),
            ("resize_responsive", self.resize_responsive),
            ("deterministic_replay", self.deterministic_replay),
            ("invariant_ok", self.invariant_ok),
        ]
        .into_iter()
        .filter(|&(_, ok)| !ok)
        .map(|(name, _)| name)
        .collect()
    }
}

#[derive(Deserialize)]
struct ClipRect {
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

const RESIZE_VIEWPORTS: &[(u32, u32)] = &[(1440, 900), (768, 1024), (375, 812)];

const SCROLL_CANVAS_JS: &str = r#"(() => {
  const c = document.querySelector('canvas[data-sim-canvas]');
  if (c) { c.scrollIntoView({ block: 'center', behavior: 'instant' }); }
  return Boolean(c);
})()"#;

const SCROLL_CONTROLS_JS: &str = r#"(() => {
  const el = document.querySelector('[data-sim-toggle]') || document.querySelector('canvas[data-sim-canvas]');
  if (el) { el.scrollIntoView({ block: 'center', behavior: 'instant' }); }
  return Boolean(el);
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
  const rect = canvas ? canvas.getBoundingClientRect() : { width: 0, height: 0 };
  const steps = stepsEl ? (parseInt((stepsEl.textContent || '0').trim(), 10) || 0) : 0;
  const mountedAttr = canvas ? canvas.getAttribute('data-games-mounted') === '1' : false;

  return {
    steps,
    poster_hidden: posterHidden,
    canvas_visible: canvasVisible,
    wasm_mounted: mountedAttr || Boolean(q('[data-studio-mounted="1"]')) || (posterHidden && steps > 0),
    scenario_text: scenBtn ? (scenBtn.textContent || '').trim() : '',
    invariant_text: invEl ? (invEl.textContent || '').trim() : '',
    metric_text: metEl ? (metEl.textContent || '').trim() : '',
    canvas_clip: { w: rect.width, h: rect.height },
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

fn step_virtual(driver: &mut dyn CdpDriver, frames: u32) -> Result<(), String> {
    let _ = driver.eval_json(&step_frames_js(frames, DEFAULT_DT_MS))?;
    Ok(())
}

fn flush_compositor(driver: &mut dyn CdpDriver, frames: u32) -> Result<(), String> {
    let _ = driver.eval_json(&flush_compositor_js(frames))?;
    Ok(())
}

fn read_snapshot(driver: &mut dyn CdpDriver) -> Result<DomSnapshot, String> {
    let val = driver.eval_json(READ_STATE_JS)?;
    ctx_err("decode DOM snapshot", serde_json::from_value(val))
}

fn capture_probe(driver: &mut dyn CdpDriver) -> Result<CanvasProbe, String> {
    let val = driver.eval_json(&probe_canvas_js("canvas[data-sim-canvas]"))?;
    ctx_err("decode canvas probe", serde_json::from_value(val))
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
    http_acc.extend(driver.take_network_errors());
    http_acc.extend(server.take_errors());
}

fn wait_for_boot(
    driver: &mut dyn CdpDriver,
    server: &StaticServer,
    route: &str,
) -> Result<DomSnapshot, String> {
    let _ = driver.eval_json(SCROLL_CANVAS_JS)?;
    let mut console_acc = Vec::new();
    let mut http_acc = Vec::new();
    for _ in 0..80 {
        flush_compositor(driver, 1)?;
        step_virtual(driver, 4)?;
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
    }
    Err(format!(
        "{route}: timed out waiting for WASM boot / poster hide / steps > 0 (console_errs={console_acc:?}, http_errs={http_acc:?})"
    ))
}

fn send_key_hold(
    driver: &mut dyn CdpDriver,
    key: &str,
    code: &str,
    vk: i64,
    hold_frames: u32,
) -> Result<(), String> {
    driver.key_event("rawKeyDown", key, code, vk)?;
    step_virtual(driver, hold_frames)?;
    driver.key_event("keyUp", key, code, vk)?;
    Ok(())
}

fn is_human_mode_label(text: &str) -> bool {
    text.contains("Mode: Human") || text.contains("(Human)")
}

fn wait_for_steps_advance(
    driver: &mut dyn CdpDriver,
    baseline_steps: u64,
) -> Result<Option<DomSnapshot>, String> {
    for _ in 0..16 {
        step_virtual(driver, 6)?;
        let snap = read_snapshot(driver)?;
        if snap.steps > baseline_steps {
            return Ok(Some(snap));
        }
    }
    Ok(None)
}

fn wait_for_steps_freeze(driver: &mut dyn CdpDriver) -> Result<bool, String> {
    step_virtual(driver, 16)?;
    let prev = read_snapshot(driver)?;
    step_virtual(driver, 16)?;
    let cur = read_snapshot(driver)?;
    Ok(cur.steps == prev.steps)
}

struct GameplayResult {
    human_ai_toggled: bool,
    key_responded: bool,
    differential_input_ok: bool,
    after_snap: DomSnapshot,
}

fn exercise_gameplay(
    driver: &mut dyn CdpDriver,
    boot_snap: &DomSnapshot,
) -> Result<GameplayResult, String> {
    let mode_before = boot_snap.scenario_text.clone();
    driver.click(boot_snap.scenario_btn.x, boot_snap.scenario_btn.y)?;
    step_virtual(driver, 6)?;
    let toggled1 = read_snapshot(driver)?;
    let human_ai_toggled = !mode_before.is_empty()
        && toggled1.scenario_text != mode_before
        && is_human_mode_label(&toggled1.scenario_text);

    driver.click(toggled1.scenario_btn.x, toggled1.scenario_btn.y)?;
    step_virtual(driver, 6)?;
    let ai_snap = read_snapshot(driver)?;
    let returned_to_ai = !is_human_mode_label(&ai_snap.scenario_text);
    let no_input_probe = capture_probe(driver)?;

    driver.click(ai_snap.canvas_center.x, ai_snap.canvas_center.y)?;
    step_virtual(driver, 2)?;
    send_key_hold(driver, " ", "Space", 32, 3)?;
    send_key_hold(driver, "ArrowLeft", "ArrowLeft", 37, 3)?;
    send_key_hold(driver, "ArrowUp", "ArrowUp", 38, 3)?;
    send_key_hold(driver, "ArrowRight", "ArrowRight", 39, 3)?;
    send_key_hold(driver, "w", "KeyW", 87, 3)?;

    let after_opt = wait_for_steps_advance(driver, ai_snap.steps)?;
    let steps_grew = after_opt.is_some();
    let after_snap = after_opt.unwrap_or(ai_snap);
    let after_probe = capture_probe(driver)?;
    send_key_hold(driver, "Escape", "Escape", 27, 2)?;

    let key_responded =
        returned_to_ai && is_human_mode_label(&after_snap.scenario_text) && steps_grew;
    let state_diverged = after_snap.scenario_text != mode_before
        || after_probe.frame_hash != no_input_probe.frame_hash;
    Ok(GameplayResult {
        human_ai_toggled,
        key_responded,
        differential_input_ok: key_responded && state_diverged,
        after_snap,
    })
}

fn exercise_resize(driver: &mut dyn CdpDriver) -> Result<bool, String> {
    let mut all_ok = true;
    for &(w, h) in RESIZE_VIEWPORTS {
        driver.set_viewport(w, h, 1.0)?;
        let _ = driver.eval_json(SCROLL_CANVAS_JS)?;
        flush_compositor(driver, 2)?;
        step_virtual(driver, 4)?;
        let probe = capture_probe(driver)?;
        if !probe.is_non_blank() {
            all_ok = false;
        }
    }
    driver.set_viewport(1280, 900, 1.0)?;
    let _ = driver.eval_json(SCROLL_CONTROLS_JS)?;
    flush_compositor(driver, 1)?;
    Ok(all_ok)
}

fn exercise_pause_resume(
    driver: &mut dyn CdpDriver,
    snap: &DomSnapshot,
) -> Result<(bool, bool, DomSnapshot), String> {
    driver.click(snap.toggle_btn.x, snap.toggle_btn.y)?;
    let pause_froze = wait_for_steps_freeze(driver)?;
    let paused_snap = read_snapshot(driver)?;

    driver.click(paused_snap.toggle_btn.x, paused_snap.toggle_btn.y)?;
    let resumed_opt = wait_for_steps_advance(driver, paused_snap.steps)?;
    let resume_advanced = resumed_opt.is_some();
    let resumed = resumed_opt.unwrap_or(paused_snap);
    Ok((pause_froze, resume_advanced, resumed))
}

fn exercise_reset(
    driver: &mut dyn CdpDriver,
    post_input: &DomSnapshot,
) -> Result<(bool, DomSnapshot), String> {
    driver.click(post_input.toggle_btn.x, post_input.toggle_btn.y)?;
    let _ = wait_for_steps_freeze(driver)?;
    let frozen = read_snapshot(driver)?;
    let pre_reset_probe = capture_probe(driver)?;

    driver.click(frozen.reset_btn.x, frozen.reset_btn.y)?;
    step_virtual(driver, 6)?;
    let post1 = read_snapshot(driver)?;
    let post_reset_probe = capture_probe(driver)?;
    let reset_mutated =
        post1.steps < frozen.steps || post_reset_probe.frame_hash != pre_reset_probe.frame_hash;

    driver.click(post1.toggle_btn.x, post1.toggle_btn.y)?;
    let post2_opt = wait_for_steps_advance(driver, post1.steps)?;
    let post_advanced = post2_opt.is_some();
    let post2 = post2_opt.unwrap_or(post1);
    let post_probe = capture_probe(driver)?;
    let clean = reset_mutated
        && post_probe.is_non_blank()
        && is_invariant_healthy(&post2.invariant_text)
        && post_advanced;
    Ok((clean, post2))
}

/// Real frames to wait for a page to mount before a replay load gives up.
const REPLAY_MOUNT_POLLS: u32 = 300;

/// Real frames a mounted page gets to finish loading its brain and layout. The virtual
/// clock stands still meanwhile, but the wait is fixed: a page that loads more slowly than
/// this can still replay differently because of its load speed.
const REPLAY_SETTLE_FRAMES: u32 = 30;

/// Keys pressed, in order, in each replay: key, code, virtual key code.
const REPLAY_KEYS: &[(&str, &str, i64)] = &[
    (" ", "Space", 32),
    ("ArrowLeft", "ArrowLeft", 37),
    ("ArrowUp", "ArrowUp", 38),
    ("ArrowRight", "ArrowRight", 39),
    ("w", "KeyW", 87),
];

/// What a game shows at one point of a replay.
#[derive(Debug, PartialEq, Eq)]
struct ReplayPoint {
    steps: u64,
    scenario_text: String,
    invariant_text: String,
    metric_text: String,
    frame_hash: String,
}

fn replay_point(driver: &mut dyn CdpDriver) -> Result<ReplayPoint, String> {
    let snap = read_snapshot(driver)?;
    let probe = capture_probe(driver)?;
    Ok(ReplayPoint {
        steps: snap.steps,
        scenario_text: snap.scenario_text,
        invariant_text: snap.invariant_text,
        metric_text: snap.metric_text,
        frame_hash: probe.frame_hash,
    })
}

/// Wait in real time, without stepping the virtual clock, until the game has mounted.
fn wait_for_mount(driver: &mut dyn CdpDriver) -> Result<bool, String> {
    for _ in 0..REPLAY_MOUNT_POLLS {
        flush_compositor(driver, 1)?;
        if read_snapshot(driver)?.wasm_mounted {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Load the game afresh, seed it, play a fixed script for a fixed number of frames, and
/// record what it shows along the way. Empty if the game never mounts.
fn replay_trace(
    driver: &mut dyn CdpDriver,
    url: &str,
    seed: u64,
) -> Result<Vec<ReplayPoint>, String> {
    driver.navigate(url)?;
    let _ = driver.eval_json(SCROLL_CANVAS_JS)?;
    if !wait_for_mount(driver)? {
        return Ok(Vec::new());
    }
    let _ = driver.eval_json(SCROLL_CANVAS_JS)?;
    flush_compositor(driver, REPLAY_SETTLE_FRAMES)?;
    let _ = driver.eval_json(&reseed_js(seed))?;

    step_virtual(driver, 60)?;
    let mut trace = vec![replay_point(driver)?];
    let snap = read_snapshot(driver)?;
    driver.click(snap.scenario_btn.x, snap.scenario_btn.y)?;
    step_virtual(driver, 12)?;
    trace.push(replay_point(driver)?);
    driver.click(snap.canvas_center.x, snap.canvas_center.y)?;
    for &(key, code, vk) in REPLAY_KEYS {
        send_key_hold(driver, key, code, vk, 6)?;
        trace.push(replay_point(driver)?);
    }
    step_virtual(driver, 60)?;
    trace.push(replay_point(driver)?);
    Ok(trace)
}

/// True iff two recordings match point for point and show a game that moves.
fn traces_match(slug: &str, first: &[ReplayPoint], second: &[ReplayPoint]) -> bool {
    if let Some((i, (a, b))) = first
        .iter()
        .zip(second)
        .enumerate()
        .find(|(_, (a, b))| a != b)
    {
        eprintln!("{slug}: replay differs at point {i}: {a:?} vs {b:?}");
    }
    first == second && first.windows(2).any(|w| w[0].frame_hash != w[1].frame_hash)
}

/// Play the game twice from a fresh load with the same seed, inputs and frame count, and
/// report whether both plays showed the same thing. `between` runs before the second load.
fn measure_replay(
    driver: &mut dyn CdpDriver,
    url: &str,
    game: &GameTarget,
    between: &mut dyn FnMut() -> Result<(), String>,
) -> Result<bool, String> {
    let first = replay_trace(driver, url, game.seed)?;
    between()?;
    let second = replay_trace(driver, url, game.seed)?;
    Ok(traces_match(&game.slug, &first, &second))
}

/// Drive a complete deterministic virtual-clock gameplay test on one `/games/<slug>/` route.
pub fn verify_game_with_driver(
    driver: &mut dyn CdpDriver,
    server: &StaticServer,
    game: &GameTarget,
) -> Result<GameRunTelemetry, String> {
    verify_game_changing(driver, server, game, &mut || Ok(()))
}

/// Like [`verify_game_with_driver`], but runs `between_replays` before the second replay
/// load, so the self-test can serve a page that does not replay.
pub(crate) fn verify_game_changing(
    driver: &mut dyn CdpDriver,
    server: &StaticServer,
    game: &GameTarget,
    between_replays: &mut dyn FnMut() -> Result<(), String>,
) -> Result<GameRunTelemetry, String> {
    server.take_errors();
    driver.take_console_errors();
    driver.take_network_errors();
    driver.set_emulated_media("no-preference")?;
    driver.set_viewport(1280, 900, 1.0)?;
    driver.navigate(&server.url(&game.route))?;
    let _ = driver.eval_json(&reseed_js(game.seed))?;

    let boot_snap = wait_for_boot(driver, server, &game.route)?;
    let frame_a = capture_probe(driver)?;
    let boot_wasm_mounted = boot_snap.wasm_mounted;
    let boot_poster_hidden = boot_snap.poster_hidden;
    let steps_before = boot_snap.steps;

    let step_snap_opt = wait_for_steps_advance(driver, steps_before)?;
    let steps_advanced = step_snap_opt.is_some();
    let step_snap = step_snap_opt.unwrap_or(boot_snap);

    let gp = exercise_gameplay(driver, &step_snap)?;
    let frame_b = capture_probe(driver)?;
    let canvas_non_blank = frame_a.is_non_blank() && frame_b.is_non_blank();
    let canvas_animated = frame_a.frame_hash != frame_b.frame_hash;

    let resize_responsive = exercise_resize(driver)?;
    let post_resize_snap = read_snapshot(driver)?;
    let (reset_clean, reset_snap) = exercise_reset(driver, &post_resize_snap)?;
    let (pause_froze_steps, resume_advanced_steps, final_snap) =
        exercise_pause_resume(driver, &reset_snap)?;
    let deterministic_replay =
        measure_replay(driver, &server.url(&game.route), game, between_replays)?;

    let console_errs = driver.take_console_errors();
    let net_errs = driver.take_network_errors();
    let srv_errs = server.take_errors();
    let http_error_count = net_errs.len() + srv_errs.len();
    let invariant_ok = is_invariant_healthy(&final_snap.invariant_text);
    let input_responded = [
        gp.human_ai_toggled,
        gp.key_responded,
        gp.differential_input_ok,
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
        http_error_count,
        poster_hidden: boot_poster_hidden,
        canvas_non_blank,
        canvas_animated,
        steps_advanced,
        input_responded,
        human_ai_toggled: gp.human_ai_toggled,
        key_action_responded: gp.key_responded,
        differential_input_ok: gp.differential_input_ok,
        pause_froze_steps,
        resume_advanced_steps,
        reset_clean,
        resize_responsive,
        deterministic_replay,
        invariant_ok,
        frame_hash_before: frame_a.frame_hash,
        frame_hash_after: frame_b.frame_hash,
        steps_before,
        steps_after: gp.after_snap.steps,
        invariant_text: final_snap.invariant_text,
        metric_text: final_snap.metric_text,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::cell::Cell;

    struct MockDriver {
        steps: u64,
        paused: bool,
        human: bool,
        frame_seq: Cell<u8>,
        boot_ready_after: u32,
        eval_calls: u32,
        invariant_override: Option<String>,
        console_errs: Vec<String>,
        net_errs: Vec<String>,
        blank_on_mobile: bool,
        viewport_w: u32,
        drifts: bool,
    }

    impl MockDriver {
        fn probe_json(&self) -> serde_json::Value {
            let v = self.frame_seq.get();
            self.frame_seq.set(v.wrapping_add(1));
            let distinct = if self.blank_on_mobile && self.viewport_w < 500 {
                1
            } else {
                12
            };
            let hash = format!("{v:02x}").repeat(32);
            json!({
                "ok": true,
                "width": f64::from(self.viewport_w.min(640)),
                "height": 240.0,
                "backing_width": self.viewport_w.min(640),
                "backing_height": 240,
                "distinct_colors": distinct,
                "non_bg_pixels": 400,
                "frame_hash": hash
            })
        }
    }

    impl CdpDriver for MockDriver {
        fn navigate(&mut self, _url: &str) -> Result<(), String> {
            self.steps = 0;
            self.paused = false;
            self.human = false;
            self.eval_calls = 0;
            // A game that carries something over from one load to the next can't replay.
            if !self.drifts {
                self.frame_seq.set(0);
            }
            Ok(())
        }
        fn eval_json(&mut self, expr: &str) -> Result<serde_json::Value, String> {
            if expr == SCROLL_CANVAS_JS
                || expr == SCROLL_CONTROLS_JS
                || expr.contains("__studioClock.reseed")
            {
                return Ok(json!(true));
            }
            if expr.contains("__studioClock.stepFrames")
                || expr.contains("__studioClock.flushCompositorFrames")
            {
                if self.eval_calls >= self.boot_ready_after && !self.paused {
                    self.steps += 5;
                }
                return Ok(json!(1016.6667));
            }
            if expr.contains("__studioClock.probeCanvas") {
                return Ok(self.probe_json());
            }
            self.eval_calls += 1;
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
                "canvas_clip": { "w": 200.0, "h": 120.0 },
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
            Ok(Vec::new())
        }
        fn add_init_script(&mut self, _source: &str) -> Result<(), String> {
            Ok(())
        }
        fn set_emulated_media(&mut self, _reduced_motion: &str) -> Result<(), String> {
            Ok(())
        }
        fn set_viewport(&mut self, width: u32, _height: u32, _dpr: f64) -> Result<(), String> {
            self.viewport_w = width;
            Ok(())
        }
        fn grant_clipboard_permission(&mut self, _origin: &str) -> Result<(), String> {
            Ok(())
        }
        fn set_download_dir(&mut self, _dir: &std::path::Path) -> Result<(), String> {
            Ok(())
        }
        fn take_console_errors(&mut self) -> Vec<String> {
            std::mem::take(&mut self.console_errs)
        }
        fn take_network_errors(&mut self) -> Vec<String> {
            std::mem::take(&mut self.net_errs)
        }
    }

    #[test]
    fn verifies_game_lifecycle_resize_differential_input_and_boot_timeout() {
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
            net_errs: Vec::new(),
            blank_on_mobile: false,
            viewport_w: 1280,
            drifts: false,
        };
        let res = verify_game_with_driver(&mut mock, &srv, &target).expect("run");
        assert!(res.all_passed(), "{res:?}");
        assert!(!wait_for_steps_freeze(&mut mock).unwrap());
        assert!(mock
            .capture_clip_png(0.0, 0.0, 1.0, 1.0)
            .unwrap()
            .is_empty());
        mock.add_init_script("").unwrap();
        mock.grant_clipboard_permission("http://127.0.0.1").unwrap();
        mock.set_download_dir(std::path::Path::new("/tmp")).unwrap();

        let mut bad_resize = MockDriver {
            steps: 0,
            paused: false,
            human: false,
            frame_seq: Cell::new(0),
            boot_ready_after: 1,
            eval_calls: 0,
            invariant_override: None,
            console_errs: Vec::new(),
            net_errs: Vec::new(),
            blank_on_mobile: true,
            viewport_w: 1280,
            drifts: false,
        };
        let r_bad = verify_game_with_driver(&mut bad_resize, &srv, &target).expect("bad resize");
        assert!(!r_bad.resize_responsive);
        assert!(!r_bad.all_passed());

        let mut drifting = MockDriver {
            steps: 0,
            paused: false,
            human: false,
            frame_seq: Cell::new(0),
            boot_ready_after: 1,
            eval_calls: 0,
            invariant_override: None,
            console_errs: Vec::new(),
            net_errs: Vec::new(),
            blank_on_mobile: false,
            viewport_w: 1280,
            drifts: true,
        };
        let drift = verify_game_with_driver(&mut drifting, &srv, &target).expect("drifting");
        assert!(!drift.deterministic_replay);
        assert!(!drift.all_passed());
        // Replay is the only thing wrong with it, so nothing else fails the run.
        let replayed = GameRunTelemetry {
            deterministic_replay: true,
            ..drift
        };
        assert!(replayed.all_passed(), "{replayed:?}");

        assert!(is_human_mode_label("Mode: Human (Switch)"));
        assert!(is_human_mode_label("Human / AI (Human)"));
        assert!(!is_human_mode_label("Mode: AI (Switch)"));

        let mut stuck_err = MockDriver {
            steps: 0,
            paused: false,
            human: false,
            frame_seq: Cell::new(0),
            boot_ready_after: 999,
            eval_calls: 0,
            invariant_override: Some("FAIL".into()),
            console_errs: vec!["err".into()],
            net_errs: Vec::new(),
            blank_on_mobile: false,
            viewport_w: 1280,
            drifts: false,
        };
        assert!(wait_for_boot(&mut stuck_err, &srv, "/games/pong/").is_err());

        let mut stuck_timeout = MockDriver {
            steps: 0,
            paused: false,
            human: false,
            frame_seq: Cell::new(0),
            boot_ready_after: 999,
            eval_calls: 0,
            invariant_override: Some("FAIL".into()),
            console_errs: Vec::new(),
            net_errs: Vec::new(),
            blank_on_mobile: false,
            viewport_w: 1280,
            drifts: false,
        };
        assert!(verify_game_with_driver(&mut stuck_timeout, &srv, &target).is_err());
        assert!(wait_for_steps_advance(&mut stuck_timeout, 100)
            .unwrap()
            .is_none());
        // A game that never mounts, or never moves, shows no replay.
        let replay = measure_replay(&mut stuck_timeout, "/games/pong/", &target, &mut || Ok(()));
        assert_eq!(replay, Ok(false));

        drop(srv);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_still_game_shows_no_replay() {
        let still = || ReplayPoint {
            steps: 0,
            scenario_text: String::new(),
            invariant_text: String::new(),
            metric_text: String::new(),
            frame_hash: "aa".into(),
        };
        assert!(!traces_match(
            "pong",
            &[still(), still()],
            &[still(), still()]
        ));
    }
}
