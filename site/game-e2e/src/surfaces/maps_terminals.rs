//! Playback adapters for Maps (`/maps/us-economic-atlas/`) and Terminals (`/terminals/<slug>/`).

use super::common::{
    click_selector, drain_http_errors, open_surface_route, probe_canvas, step_frames,
    verify_three_viewport_resize, wait_canvas_boot,
};
use super::{PlaybackRunKind, PlaybackRunTelemetry, SurfaceTarget};
use crate::cdp::CdpDriver;
use crate::server::StaticServer;

const MAP_CONTROLS_JS: &str = "(() => { \
     const y = document.querySelector('[data-maps-year]'); \
     if (y) { y.value = y.min || '2015'; y.dispatchEvent(new Event('input', { bubbles: true })); } \
     const l = document.querySelector('[data-maps-lens]'); \
     if (l && l.options && l.options.length > 1) { l.selectedIndex = 1; l.dispatchEvent(new Event('change', { bubbles: true })); } \
     return Boolean(y || l); })()";

const MAP_LENS_SWITCH_JS: &str = "(() => { const l = document.querySelector('[data-maps-lens]'); \
     if (l && l.options && l.options.length > 1) { l.selectedIndex = 1; l.dispatchEvent(new Event('change', { bubbles: true })); } \
     return true; })()";

const TERM_SPEED_JS: &str = "(() => { const s = document.querySelector('select[data-sim-speed]'); \
     if (s && s.options && s.options.length > 1) { s.selectedIndex = 1; s.dispatchEvent(new Event('change', { bubbles: true })); } \
     return true; })()";

fn exercise_map_controls(driver: &mut dyn CdpDriver) -> Result<bool, String> {
    let val = driver.eval_json(MAP_CONTROLS_JS)?;
    let changed = val.as_bool().unwrap_or(false);
    step_frames(driver, 6)?;
    let _ = click_selector(driver, "canvas")?;
    for (key, code, vk) in [
        ("+", "Equal", 187),
        ("-", "Minus", 189),
        ("0", "Digit0", 48),
    ] {
        driver.key_event("rawKeyDown", key, code, vk)?;
        step_frames(driver, 3)?;
        driver.key_event("keyUp", key, code, vk)?;
    }
    let reset_clicked = click_selector(driver, "button[data-maps-reset]")?;
    step_frames(driver, 6)?;
    Ok(changed && reset_clicked)
}

/// Verify `/maps/us-economic-atlas/` with year/metric controls, zoom keys, Reset, and 3-viewport resize.
pub fn verify_map(
    driver: &mut dyn CdpDriver,
    server: &StaticServer,
    target: &SurfaceTarget,
) -> Result<PlaybackRunTelemetry, String> {
    open_surface_route(driver, server, &target.route, target.seed)?;
    let frame_a = wait_canvas_boot(driver, server, &target.route, "canvas")?;
    let controls_ok = exercise_map_controls(driver)?;
    let _ = driver.eval_json(MAP_LENS_SWITCH_JS)?;
    step_frames(driver, 6)?;
    let frame_b = probe_canvas(driver, "canvas")?;
    let resize_ok = verify_three_viewport_resize(driver, "canvas")?;

    let console_errs = driver.take_console_errors();
    let http_errs = drain_http_errors(driver, server);
    let non_blank = frame_a.is_non_blank() && frame_b.is_non_blank();
    let diff_ok = controls_ok && frame_a.frame_hash != frame_b.frame_hash;

    Ok(PlaybackRunTelemetry {
        kind: PlaybackRunKind::Canvas,
        slug: target.slug.clone(),
        surface: "maps".into(),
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

/// Verify `/terminals/<slug>/` with `>= 31` stepped frames (500ms flush), step/speed/copy controls, and resize.
pub fn verify_terminal(
    driver: &mut dyn CdpDriver,
    server: &StaticServer,
    target: &SurfaceTarget,
) -> Result<PlaybackRunTelemetry, String> {
    let origin = server.url("");
    driver.grant_clipboard_permission(&origin)?;
    open_surface_route(driver, server, &target.route, target.seed)?;
    let frame_a = wait_canvas_boot(driver, server, &target.route, "canvas")?;

    step_frames(driver, 32)?;
    let stepped = click_selector(driver, "[data-sim-step]")?;
    let _ = driver.eval_json(TERM_SPEED_JS)?;
    let copied = click_selector(driver, "[data-sim-copy]")?;
    step_frames(driver, 32)?;
    let frame_b = probe_canvas(driver, "canvas")?;
    let resize_ok = verify_three_viewport_resize(driver, "canvas")?;

    let console_errs = driver.take_console_errors();
    let http_errs = drain_http_errors(driver, server);
    let non_blank = frame_a.has_content() && frame_b.has_content();
    let diff_ok = (stepped || copied) && frame_a.frame_hash != frame_b.frame_hash;

    Ok(PlaybackRunTelemetry {
        kind: PlaybackRunKind::Canvas,
        slug: target.slug.clone(),
        surface: "terminals".into(),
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
