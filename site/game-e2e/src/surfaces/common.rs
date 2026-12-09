//! Shared deterministic CDP helpers for per-surface playback adapters.

use crate::cdp::CdpDriver;
use crate::clock::{
    flush_compositor_js, probe_canvas_js, reseed_js, step_frames_js, CanvasProbe, DEFAULT_DT_MS,
};
use crate::ctx_err;
use crate::runner::is_invariant_healthy;
use crate::server::StaticServer;
use serde_json::json;

/// Standard 3-viewport resize sequence (`desktop -> tablet -> mobile`).
pub const RESIZE_VIEWPORTS: &[(u32, u32)] = &[(1440, 900), (768, 1024), (375, 812)];

/// Step the virtual clock by `frames` frames at `DEFAULT_DT_MS`.
pub fn step_frames(driver: &mut dyn CdpDriver, frames: u32) -> Result<(), String> {
    let _ = driver.eval_json(&step_frames_js(frames, DEFAULT_DT_MS))?;
    Ok(())
}

/// Yield `frames` real compositor frames so `ResizeObserver` / `fetch` / WASM settle.
pub fn flush_compositor(driver: &mut dyn CdpDriver, frames: u32) -> Result<(), String> {
    let _ = driver.eval_json(&flush_compositor_js(frames))?;
    Ok(())
}

/// Probe `selector` canvas via the in-page `64x36` downsampled readback.
pub fn probe_canvas(driver: &mut dyn CdpDriver, selector: &str) -> Result<CanvasProbe, String> {
    let val = driver.eval_json(&probe_canvas_js(selector))?;
    ctx_err("decode surface canvas probe", serde_json::from_value(val))
}

/// Scroll `selector` into view, flush 1 compositor frame, and click its viewport center via CDP.
/// Returns `Ok(true)` if the element existed and was clicked, `Ok(false)` if absent.
pub fn click_selector(driver: &mut dyn CdpDriver, selector: &str) -> Result<bool, String> {
    let scroll_js = format!(
        "(() => {{ const el = document.querySelector({}); if (el) el.scrollIntoView({{ block: 'center', behavior: 'instant' }}); return Boolean(el); }})()",
        json!(selector)
    );
    let _ = driver.eval_json(&scroll_js)?;
    flush_compositor(driver, 1)?;
    let js = format!(
        "(() => {{ const el = document.querySelector({}); if (!el) return null; \
         const r = el.getBoundingClientRect(); \
         return (r.width > 0 && r.height > 0) ? {{ x: r.left + r.width * 0.5, y: r.top + r.height * 0.5 }} : null; }})()",
        json!(selector)
    );
    let val = driver.eval_json(&js)?;
    let Some(x) = val.get("x").and_then(serde_json::Value::as_f64) else {
        return Ok(false);
    };
    let y = val
        .get("y")
        .and_then(serde_json::Value::as_f64)
        .unwrap_or(0.0);
    driver.click(x, y)?;
    Ok(true)
}

/// Navigate to `route` cleanly, resetting errors and seeding the virtual clock.
pub fn open_surface_route(
    driver: &mut dyn CdpDriver,
    server: &StaticServer,
    route: &str,
    seed: u64,
) -> Result<(), String> {
    server.take_errors();
    driver.take_console_errors();
    driver.take_network_errors();
    driver.set_emulated_media("no-preference")?;
    driver.set_viewport(1280, 900, 1.0)?;
    driver.navigate(&server.url(route))?;
    let _ = driver.eval_json(&reseed_js(seed))?;
    Ok(())
}

/// Wait up to 60 virtual/compositor cycles for `canvas_sel` to render non-blank pixels.
pub fn wait_canvas_boot(
    driver: &mut dyn CdpDriver,
    server: &StaticServer,
    route: &str,
    canvas_sel: &str,
) -> Result<CanvasProbe, String> {
    let scroll = format!(
        "(() => {{ const c = document.querySelector({}); if (c) c.scrollIntoView({{block:'center',behavior:'instant'}}); return Boolean(c); }})()",
        json!(canvas_sel)
    );
    let _ = driver.eval_json(&scroll)?;
    let mut last_probe = None;
    for _ in 0..60 {
        flush_compositor(driver, 1)?;
        step_frames(driver, 4)?;
        let c_errs = driver.take_console_errors();
        let h_errs = drain_http_errors(driver, server);
        if !c_errs.is_empty() || !h_errs.is_empty() {
            return Err(format!(
                "{route}: boot error console={c_errs:?} http={h_errs:?}"
            ));
        }
        let probe = probe_canvas(driver, canvas_sel)?;
        if probe.has_content() {
            return Ok(probe);
        }
        last_probe = Some(probe);
    }
    Err(format!(
        "{route}: timed out waiting for non-blank canvas (last={last_probe:?})"
    ))
}

/// Run the live 3-viewport resize check (`1440x900 -> 768x1024 -> 375x812`) on `canvas_sel`.
pub fn verify_three_viewport_resize(
    driver: &mut dyn CdpDriver,
    canvas_sel: &str,
) -> Result<bool, String> {
    let scroll = format!(
        "(() => {{ const c = document.querySelector({}); if (c) c.scrollIntoView({{block:'center',behavior:'instant'}}); return Boolean(c); }})()",
        json!(canvas_sel)
    );
    let mut all_ok = true;
    for &(w, h) in RESIZE_VIEWPORTS {
        driver.set_viewport(w, h, 1.0)?;
        let _ = driver.eval_json(&scroll)?;
        flush_compositor(driver, 2)?;
        step_frames(driver, 4)?;
        let probe = probe_canvas(driver, canvas_sel)?;
        if !probe.has_content() {
            all_ok = false;
        }
    }
    driver.set_viewport(1280, 900, 1.0)?;
    flush_compositor(driver, 1)?;
    Ok(all_ok)
}

const APR_EDITOR_PRESENT_JS: &str =
    "Boolean(document.querySelector('details[data-apr-editor] textarea[data-apr-spec]'))";

const APR_EDITOR_FALSIFY_JS: &str =
    "(() => { const d = document.querySelector('details[data-apr-editor]'); if (d) d.open = true; \
     const t = d && d.querySelector('textarea[data-apr-spec]'); \
     if (t) { t.value = 'invalid_contract = ['; t.dispatchEvent(new Event('input', { bubbles: true })); } return true; })()";

const INVARIANT_TEXT_JS: &str =
    "(() => { const el = document.querySelector('[data-sim-invariant]') || document.querySelector('[data-apr-status]') || document.querySelector('[data-nb-assertion]'); \
     return el ? (el.textContent || '').trim() : ''; })()";

/// Read `[data-sim-invariant]`, `[data-apr-status]` or `[data-nb-assertion]` text from the active page.
pub fn read_invariant_text(driver: &mut dyn CdpDriver) -> Result<String, String> {
    let val = driver.eval_json(INVARIANT_TEXT_JS)?;
    Ok(val.as_str().unwrap_or("").trim().to_string())
}

/// Run the live 3-viewport resize check on a DOM-only container (`width > 0 && height > 0`).
pub fn verify_dom_three_viewport_resize(
    driver: &mut dyn CdpDriver,
    selector: &str,
) -> Result<bool, String> {
    let check = format!(
        "(() => {{ const el = document.querySelector({}); if (!el) return false; \
         el.scrollIntoView({{ block: 'center', behavior: 'instant' }}); \
         const r = el.getBoundingClientRect(); return r.width > 100 && r.height > 50; }})()",
        json!(selector)
    );
    let mut all_ok = true;
    for &(w, h) in RESIZE_VIEWPORTS {
        driver.set_viewport(w, h, 1.0)?;
        flush_compositor(driver, 2)?;
        let val = driver.eval_json(&check)?;
        if !val.as_bool().unwrap_or(false) {
            all_ok = false;
        }
    }
    driver.set_viewport(1280, 900, 1.0)?;
    flush_compositor(driver, 1)?;
    Ok(all_ok)
}

/// Exercise `details[data-apr-editor]` falsify -> repair flow when present on a page.
/// Returns `Ok(true)` if absent, or iff invalid spec triggers `FALSIFIED` and fix restores healthy `OK`.
pub fn exercise_apr_editor(driver: &mut dyn CdpDriver) -> Result<bool, String> {
    let val = driver.eval_json(APR_EDITOR_PRESENT_JS)?;
    if !val.as_bool().unwrap_or(false) {
        return Ok(true);
    }
    let _ = driver.eval_json(APR_EDITOR_FALSIFY_JS)?;
    flush_compositor(driver, 1)?;
    step_frames(driver, 4)?;
    let bad_inv = read_invariant_text(driver)?;
    let falsified = bad_inv.to_ascii_uppercase().contains("FALSIFIED");

    let fix_clicked = click_selector(driver, "details[data-apr-editor] button[data-apr-fix]")?;
    flush_compositor(driver, 1)?;
    step_frames(driver, 4)?;
    let fixed_inv = read_invariant_text(driver)?;
    let repaired = is_invariant_healthy(&fixed_inv);
    Ok(falsified && fix_clicked && repaired)
}

/// Drain combined CDP `Network.*` + `StaticServer` HTTP error lists.
pub fn drain_http_errors(driver: &mut dyn CdpDriver, server: &StaticServer) -> Vec<String> {
    let mut errs = driver.take_network_errors();
    errs.extend(server.take_errors());
    errs
}
