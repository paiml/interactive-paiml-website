//! Playback adapters for `.apr` Models (`/models/<slug>/`), Math (`/math/<slug>/`),
//! and DOM-only Bashrs CI Lab (`/solutions/bashrs-strict-ci-gate/`).

use super::common::{
    click_selector, drain_http_errors, exercise_apr_editor, flush_compositor, open_surface_route,
    probe_canvas, read_invariant_text, step_frames, verify_dom_three_viewport_resize,
    verify_three_viewport_resize, wait_canvas_boot,
};
use super::{PlaybackRunKind, PlaybackRunTelemetry, SurfaceTarget};
use crate::cdp::CdpDriver;
use crate::runner::is_invariant_healthy;
use crate::server::StaticServer;

const MODEL_SLIDER_JS: &str =
    "(() => { const sl = document.querySelectorAll('input[data-apr-slider]'); \
     let n = 0; \
     sl.forEach((el) => { \
       const lo = parseFloat(el.min || '0'); const hi = parseFloat(el.max || '1'); \
       const cur = parseFloat(el.value || '0'); \
       el.value = String(Math.abs(cur - hi) < 0.01 ? lo : hi); \
       el.dispatchEvent(new Event('input', { bubbles: true })); \
       el.dispatchEvent(new Event('change', { bubbles: true })); n++; \
     }); return n > 0; })()";

fn exercise_model_controls(driver: &mut dyn CdpDriver) -> Result<bool, String> {
    let qry = click_selector(driver, "button[data-apr-query]")?;
    let chal = click_selector(driver, "button[data-apr-challenge]")?;
    let _ = click_selector(driver, "canvas")?;
    let val = driver.eval_json(MODEL_SLIDER_JS)?;
    let slider_ok = val.as_bool().unwrap_or(false);
    flush_compositor(driver, 1)?;
    step_frames(driver, 4)?;
    let _ = driver.eval_json("window.scrollTo(0, document.body.scrollHeight)")?;
    flush_compositor(driver, 1)?;
    let tab_clicked = click_selector(driver, "label[for=\"use-tab-rust\"]")?;
    flush_compositor(driver, 1)?;
    let chk_val = driver.eval_json("Boolean(document.querySelector('#use-tab-rust:checked'))")?;
    let tab_ok = !tab_clicked || chk_val.as_bool().unwrap_or(false);
    Ok((slider_ok || chal || qry) && tab_ok)
}

/// Verify a `/models/<slug>/` route with sliders, challenge/worked-query, `.apr-editor`, zero-JS tabs, and resize.
pub fn verify_model(
    driver: &mut dyn CdpDriver,
    server: &StaticServer,
    target: &SurfaceTarget,
) -> Result<PlaybackRunTelemetry, String> {
    open_surface_route(driver, server, &target.route, target.seed)?;
    let frame_a = wait_canvas_boot(driver, server, &target.route, "canvas")?;
    let controls_ok = exercise_model_controls(driver)?;
    step_frames(driver, 4)?;
    let frame_b = probe_canvas(driver, "canvas")?;
    let editor_ok = exercise_apr_editor(driver)?;
    let inv_text = read_invariant_text(driver)?;
    let resize_ok = verify_three_viewport_resize(driver, "canvas")?;

    let console_errs = driver.take_console_errors();
    let http_errs = drain_http_errors(driver, server);
    let non_blank = frame_a.is_non_blank() && frame_b.is_non_blank();
    let diff_ok = controls_ok && frame_a.frame_hash != frame_b.frame_hash;
    let inv_ok = editor_ok && is_invariant_healthy(&inv_text) && non_blank;

    Ok(PlaybackRunTelemetry {
        kind: PlaybackRunKind::Canvas,
        slug: target.slug.clone(),
        surface: "models".into(),
        bundle: target.bundle.clone(),
        console_error_count: console_errs.len(),
        http_error_count: http_errs.len(),
        canvas_non_blank: non_blank,
        differential_input_ok: diff_ok,
        resize_responsive: resize_ok,
        deterministic_replay: None,
        invariant_ok: inv_ok,
        assertion_passed: non_blank && diff_ok && resize_ok && inv_ok,
        frame_hash_before: frame_a.frame_hash,
        frame_hash_after: frame_b.frame_hash,
    })
}

/// Verify a `/math/<slug>/` route with step-mode / scenario controls, non-blank animated canvas, and resize.
pub fn verify_math(
    driver: &mut dyn CdpDriver,
    server: &StaticServer,
    target: &SurfaceTarget,
) -> Result<PlaybackRunTelemetry, String> {
    open_surface_route(driver, server, &target.route, target.seed)?;
    let frame_a = wait_canvas_boot(driver, server, &target.route, "canvas")?;
    let mut interacted = false;
    for sel in [
        "[data-sim-step-mode]",
        "button[data-sim-scenario]",
        "[data-sim-toggle]",
    ] {
        interacted |= click_selector(driver, sel)?;
        step_frames(driver, 8)?;
    }
    step_frames(driver, 12)?;
    let frame_b = probe_canvas(driver, "canvas")?;
    let resize_ok = verify_three_viewport_resize(driver, "canvas")?;

    let console_errs = driver.take_console_errors();
    let http_errs = drain_http_errors(driver, server);
    let non_blank = frame_a.is_non_blank() && frame_b.is_non_blank();
    let diff_ok = interacted && frame_a.frame_hash != frame_b.frame_hash;

    Ok(PlaybackRunTelemetry {
        kind: PlaybackRunKind::Canvas,
        slug: target.slug.clone(),
        surface: "math".into(),
        bundle: target.bundle.clone(),
        console_error_count: console_errs.len(),
        http_error_count: http_errs.len(),
        canvas_non_blank: non_blank,
        differential_input_ok: diff_ok,
        resize_responsive: resize_ok,
        deterministic_replay: None,
        invariant_ok: non_blank,
        assertion_passed: non_blank && diff_ok && resize_ok,
        frame_hash_before: frame_a.frame_hash,
        frame_hash_after: frame_b.frame_hash,
    })
}

const BASHRS_RECEIPT_JS: &str =
    "(document.querySelector('[data-bashrs-receipt]') || {}).textContent || ''";

const BASHRS_OUTPUT_JS: &str =
    "(document.querySelector('[data-bashrs-output]') || {}).textContent || ''";

/// Verify DOM-only `/solutions/bashrs-strict-ci-gate/` (0 canvas elements, preset + autofix + reset + 3-viewport resize).
pub fn verify_bashrs(
    driver: &mut dyn CdpDriver,
    server: &StaticServer,
    target: &SurfaceTarget,
) -> Result<PlaybackRunTelemetry, String> {
    open_surface_route(driver, server, &target.route, target.seed)?;
    let mut receipt_before = String::new();
    for _ in 0..20 {
        flush_compositor(driver, 1)?;
        let rc = driver.eval_json(BASHRS_RECEIPT_JS)?;
        let txt = rc.as_str().unwrap_or("--").trim().to_string();
        if txt != "--" {
            receipt_before = txt;
            break;
        }
    }
    let zc_val = driver.eval_json("document.querySelectorAll('canvas').length === 0")?;
    let zero_canvas = zc_val.as_bool().unwrap_or(false);
    let before = driver
        .eval_json(BASHRS_OUTPUT_JS)?
        .as_str()
        .unwrap_or("")
        .to_string();

    let preset_ok = click_selector(driver, "[data-bashrs-preset=\"eval-inject\"]")?;
    flush_compositor(driver, 1)?;
    let fix_ok = click_selector(driver, "[data-bashrs-autofix]")?;
    flush_compositor(driver, 1)?;
    let after = driver
        .eval_json(BASHRS_OUTPUT_JS)?
        .as_str()
        .unwrap_or("")
        .to_string();
    let receipt_after = driver
        .eval_json(BASHRS_RECEIPT_JS)?
        .as_str()
        .unwrap_or("")
        .trim()
        .to_string();

    let reset_ok = click_selector(driver, "[data-bashrs-reset]")?;
    flush_compositor(driver, 1)?;
    let after_reset = driver
        .eval_json(BASHRS_OUTPUT_JS)?
        .as_str()
        .unwrap_or("")
        .to_string();
    let resize_ok = verify_dom_three_viewport_resize(driver, "[data-bashrs-playground]")?;

    let console_errs = driver.take_console_errors();
    let http_errs = drain_http_errors(driver, server);
    let diff_ok = [
        zero_canvas,
        preset_ok,
        fix_ok,
        reset_ok,
        after != before,
        receipt_after != receipt_before,
        after_reset != after,
        resize_ok,
    ]
    .into_iter()
    .all(|ok| ok);

    Ok(PlaybackRunTelemetry {
        kind: PlaybackRunKind::Dom,
        slug: target.slug.clone(),
        surface: "bashrs".into(),
        bundle: String::new(),
        console_error_count: console_errs.len(),
        http_error_count: http_errs.len(),
        canvas_non_blank: false,
        differential_input_ok: diff_ok,
        resize_responsive: resize_ok,
        deterministic_replay: None,
        invariant_ok: diff_ok,
        assertion_passed: diff_ok,
        frame_hash_before: String::new(),
        frame_hash_after: String::new(),
    })
}
