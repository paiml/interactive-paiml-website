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
const RUN_ALL: &str = "[data-nb-run-all]";
const SCENARIO: &str = "[data-nb-scenario]";
/// Its scenario button moves the fold-change threshold, which this plot does not draw.
const PLOT_IGNORES_SCENARIO: &str = "rnaseq-volcano-differential-expr";
/// How many cells have run; only recomputing the notebook changes it.
const RUNS_JS: &str = "document.querySelector('[data-nb-kpi-exec]')?.textContent ?? ''";
const MAX_POLLS: u32 = 60;

/// What the notebook reports about itself.
struct Readout {
    runs: String,
    line: String,
}

impl Readout {
    fn read(driver: &mut dyn CdpDriver) -> Result<Self, String> {
        let runs = driver.eval_json(RUNS_JS)?;
        Ok(Self {
            runs: runs.as_str().unwrap_or("").trim().to_string(),
            line: read_invariant_text(driver)?,
        })
    }
}

/// The plot after each step, and whether every click had its expected effect.
struct Play {
    reacted: bool,
    rerun: CanvasProbe,
    switched: CanvasProbe,
    switched_rerun: CanvasProbe,
    back: CanvasProbe,
    broken: CanvasProbe,
    repaired: CanvasProbe,
}

/// Click `selector` and poll until `done(before, now)`; return the plot and whether it got there.
fn click_until(
    driver: &mut dyn CdpDriver,
    selector: &str,
    done: fn(&Readout, &Readout) -> bool,
) -> Result<(CanvasProbe, bool), String> {
    let before = Readout::read(driver)?;
    click_selector(driver, selector)?;
    let mut reached = false;
    for _ in 0..MAX_POLLS {
        flush_compositor(driver, 1)?;
        step_frames(driver, 4)?;
        reached = done(&before, &Readout::read(driver)?);
        if reached {
            break;
        }
    }
    Ok((probe_canvas(driver, CANVAS)?, reached))
}

/// The cells ran again and the assertion holds. The counter is what proves the click
/// worked: the assertion line reads the same before and after.
fn recomputed(before: &Readout, now: &Readout) -> bool {
    now.runs != before.runs && is_invariant_healthy(&now.line)
}

fn broke(before: &Readout, now: &Readout) -> bool {
    is_invariant_healthy(&before.line) && now.line.starts_with("FALSIFIED")
}

fn mended(before: &Readout, now: &Readout) -> bool {
    broke(now, before)
}

/// Run all, switch the scenario, Run all again, switch back, break the notebook, repair it.
fn exercise_notebook(driver: &mut dyn CdpDriver) -> Result<Play, String> {
    let (rerun, rerun_ok) = click_until(driver, RUN_ALL, recomputed)?;
    let (switched, switched_ok) = click_until(driver, SCENARIO, recomputed)?;
    let (switched_rerun, switched_rerun_ok) = click_until(driver, RUN_ALL, recomputed)?;
    let (back, back_ok) = click_until(driver, SCENARIO, recomputed)?;
    let (broken, broken_ok) = click_until(driver, "[data-nb-falsify]", broke)?;
    let (repaired, repaired_ok) = click_until(driver, "[data-nb-repair]", mended)?;
    Ok(Play {
        reacted: [
            rerun_ok,
            switched_ok,
            switched_rerun_ok,
            back_ok,
            broken_ok,
            repaired_ok,
        ] == [true; 6],
        rerun,
        switched,
        switched_rerun,
        back,
        broken,
        repaired,
    })
}

impl Play {
    /// Switching the scenario and breaking the notebook each change the plot.
    fn differs_from(&self, first: &CanvasProbe, slug: &str) -> bool {
        let switched =
            slug == PLOT_IGNORES_SCENARIO || self.switched.frame_hash != first.frame_hash;
        switched && self.broken.frame_hash != first.frame_hash
    }

    /// Run all, switching the scenario back and repairing each redraw the first frame
    /// exactly, and Run all keeps a switched scenario's plot.
    fn replays(&self, first: &CanvasProbe) -> bool {
        [&self.rerun, &self.back, &self.repaired]
            .iter()
            .all(|p| p.frame_hash == first.frame_hash)
            && self.switched_rerun.frame_hash == self.switched.frame_hash
    }
}

/// Verify a `/notebooks/<slug>/` route: every button has its effect, input redraws the plot,
/// returning to the first state redraws the first frame exactly, and the plot survives a
/// three-viewport resize.
pub fn verify_notebook(
    driver: &mut dyn CdpDriver,
    server: &StaticServer,
    target: &SurfaceTarget,
) -> Result<PlaybackRunTelemetry, String> {
    open_surface_route(driver, server, &target.route, target.seed)?;
    let first = wait_canvas_boot(driver, server, &target.route, CANVAS)?;
    let play = exercise_notebook(driver)?;
    let resize_ok = verify_three_viewport_resize(driver, CANVAS)?;

    let console_errs = driver.take_console_errors();
    let http_errs = drain_http_errors(driver, server);
    let non_blank =
        first.is_non_blank() && play.switched.is_non_blank() && play.broken.is_non_blank();
    let diff_ok = play.differs_from(&first, &target.slug);
    let replay_ok = play.replays(&first);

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
        invariant_ok: play.reacted,
        assertion_passed: [non_blank, diff_ok, resize_ok, replay_ok, play.reacted] == [true; 5],
        frame_hash_before: first.frame_hash,
        frame_hash_after: play.broken.frame_hash,
    })
}
