//! Playback adapter for the reactive notebooks (`/notebooks/<slug>/`).

use super::common::{
    click_selector, drain_http_errors, flush_compositor, open_surface_route, probe_canvas,
    read_invariant_text, step_frames, verify_three_viewport_resize, wait_canvas_boot,
};
use super::{PlaybackRunKind, PlaybackRunTelemetry, SurfaceTarget};
use crate::cdp::CdpDriver;
use crate::clock::CanvasProbe;
use crate::runner::is_invariant_healthy;
use crate::server::StaticServer;

const CANVAS: &str = "canvas[data-notebook-preset]";

/// Click `selector`, let the notebook recompute, and return its assertion line.
fn click_and_read(driver: &mut dyn CdpDriver, selector: &str) -> Result<String, String> {
    click_selector(driver, selector)?;
    flush_compositor(driver, 1)?;
    step_frames(driver, 4)?;
    read_invariant_text(driver)
}

/// Switch the scenario there and back, break the notebook and repair it.
/// Returns the plot while broken, the plot once repaired, and whether the assertion
/// failed and then recovered.
fn exercise_notebook(
    driver: &mut dyn CdpDriver,
) -> Result<(CanvasProbe, CanvasProbe, bool), String> {
    let switched = click_and_read(driver, "[data-nb-scenario]")?;
    let back = click_and_read(driver, "[data-nb-scenario]")?;
    let broken = click_and_read(driver, "[data-nb-falsify]")?;
    let broken_frame = probe_canvas(driver, CANVAS)?;
    let repaired = click_and_read(driver, "[data-nb-repair]")?;
    let repaired_frame = probe_canvas(driver, CANVAS)?;
    let ok = [&switched, &back, &repaired]
        .iter()
        .all(|line| is_invariant_healthy(line))
        && broken.starts_with("FALSIFIED");
    Ok((broken_frame, repaired_frame, ok))
}

/// Verify a `/notebooks/<slug>/` route: input redraws the plot, the assertion fails and
/// recovers on demand, returning to the first state redraws the first frame exactly,
/// and the plot survives a three-viewport resize.
pub fn verify_notebook(
    driver: &mut dyn CdpDriver,
    server: &StaticServer,
    target: &SurfaceTarget,
) -> Result<PlaybackRunTelemetry, String> {
    open_surface_route(driver, server, &target.route, target.seed)?;
    let frame_a = wait_canvas_boot(driver, server, &target.route, CANVAS)?;
    let (frame_b, frame_c, inv_ok) = exercise_notebook(driver)?;
    let resize_ok = verify_three_viewport_resize(driver, CANVAS)?;

    let console_errs = driver.take_console_errors();
    let http_errs = drain_http_errors(driver, server);
    let non_blank = frame_a.is_non_blank() && frame_b.is_non_blank();
    let diff_ok = frame_a.frame_hash != frame_b.frame_hash;
    let replay_ok = frame_a.frame_hash == frame_c.frame_hash;

    Ok(PlaybackRunTelemetry {
        kind: PlaybackRunKind::Canvas,
        slug: target.slug.clone(),
        surface: "notebooks".into(),
        bundle: target.bundle.clone(),
        console_error_count: console_errs.len(),
        http_error_count: http_errs.len(),
        canvas_non_blank: non_blank,
        differential_input_ok: diff_ok,
        resize_responsive: resize_ok,
        deterministic_replay: replay_ok,
        invariant_ok: inv_ok,
        assertion_passed: [non_blank, diff_ok, resize_ok, replay_ok, inv_ok] == [true; 5],
        frame_hash_before: frame_a.frame_hash,
        frame_hash_after: frame_b.frame_hash,
    })
}
