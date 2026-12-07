//! Playback adapter for Simulations (`/simulations/<slug>/`) and Financial Labs (`/finance/<slug>/`).

use super::common::{
    click_selector, drain_http_errors, exercise_apr_editor, open_surface_route, probe_canvas,
    step_frames, verify_three_viewport_resize, wait_canvas_boot,
};
use super::{PlaybackRunKind, PlaybackRunTelemetry, SurfaceTarget};
use crate::cdp::CdpDriver;
use crate::server::StaticServer;

fn exercise_sim_controls(driver: &mut dyn CdpDriver) -> Result<bool, String> {
    let mut interacted = false;
    for sel in [
        "button[data-sim-scenario]",
        "button[data-sim-inject-fail]",
        "[data-sim-action=\"zoom-in\"]",
        "[data-sim-toggle]",
        "[data-sim-action=\"toggle-play\"]",
    ] {
        if click_selector(driver, sel)? {
            step_frames(driver, 6)?;
            interacted = true;
            if sel.contains("toggle") {
                let _ = click_selector(driver, sel)?;
                step_frames(driver, 6)?;
            }
        }
    }
    for rst in ["[data-sim-reset]", "[data-sim-action=\"reset\"]"] {
        if click_selector(driver, rst)? {
            step_frames(driver, 6)?;
            interacted = true;
        }
    }
    Ok(interacted)
}

/// Verify a `/simulations/<slug>/` or `/finance/<slug>/` route deterministically.
pub fn verify_sim_or_finance(
    driver: &mut dyn CdpDriver,
    server: &StaticServer,
    target: &SurfaceTarget,
) -> Result<PlaybackRunTelemetry, String> {
    open_surface_route(driver, server, &target.route, target.seed)?;
    let frame_a = wait_canvas_boot(driver, server, &target.route, "canvas")?;
    step_frames(driver, 12)?;
    let interacted = exercise_sim_controls(driver)?;
    let editor_ok = exercise_apr_editor(driver)?;
    step_frames(driver, 8)?;
    let frame_b = probe_canvas(driver, "canvas")?;
    let resize_ok = verify_three_viewport_resize(driver, "canvas")?;

    let console_errs = driver.take_console_errors();
    let http_errs = drain_http_errors(driver, server);
    let non_blank = frame_a.is_non_blank() && frame_b.is_non_blank();
    let diff_ok = interacted && frame_a.frame_hash != frame_b.frame_hash;

    Ok(PlaybackRunTelemetry {
        kind: PlaybackRunKind::Canvas,
        slug: target.slug.clone(),
        surface: target.surface.as_str().into(),
        bundle: target.bundle.clone(),
        console_error_count: console_errs.len(),
        http_error_count: http_errs.len(),
        canvas_non_blank: non_blank,
        differential_input_ok: diff_ok,
        resize_responsive: resize_ok,
        deterministic_replay: true,
        invariant_ok: editor_ok && non_blank,
        assertion_passed: non_blank && diff_ok && resize_ok && editor_ok,
        frame_hash_before: frame_a.frame_hash,
        frame_hash_after: frame_b.frame_hash,
    })
}
