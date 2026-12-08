//! 100%-route x 3-viewport `LayoutAudit` DOM geometry E2E gate for `interactive.paiml.com`.
//!
//! - Audits every prerendered route discovered from `site/public/**/index.html`
//!   (anti-vacuity: fails if 0 routes are found).
//! - Checks Desktop (`1440x900`), Tablet (`768x1024`), and Mobile (`375x812`).
//! - Hard-fails on all 5 geometry defects (`PageHorizontalOverflow`, `ControlEscapesParent`,
//!   `InteractiveSiblingOverlap`, `ClippedOrZeroSizeControl`, `CanvasOutOfBounds`) and JS errors.
//! - Exercises `<input type="range">` sliders on every page that has them.
//! - Supports `LAYOUT_AUDIT_BASE_URL` for post-deploy live verification and
//!   `LAYOUT_AUDIT_PUBLIC_DIR` for custom fixture testing.

use chromiumoxide::page::Page as CdpPage;
use site_e2e::layout_audit::{
    discover_routes, probe_page_geometry, set_viewport, verify_range_sliders, LayoutAudit,
    STANDARD_VIEWPORTS,
};
use site_e2e::{navigate, CdpErrorLog, HeadlessSession, StaticSiteServer};
use std::path::PathBuf;
use std::time::Duration;

fn resolve_public_dir() -> PathBuf {
    if let Ok(custom) = std::env::var("LAYOUT_AUDIT_PUBLIC_DIR") {
        if !custom.trim().is_empty() {
            return PathBuf::from(custom);
        }
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../public")
}

fn resolve_remote_base_url() -> Option<String> {
    std::env::var("LAYOUT_AUDIT_BASE_URL")
        .ok()
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty())
}

#[derive(Default)]
struct AuditTotals {
    checks: usize,
    sliders_verified: usize,
    warning_count: usize,
    failures: Vec<String>,
}

async fn audit_single_route(
    page: &CdpPage,
    log: &CdpErrorLog,
    srv: Option<&StaticSiteServer>,
    gate: &LayoutAudit,
    base_url: &str,
    route: &str,
    totals: &mut AuditTotals,
) {
    if let Some(s) = srv {
        s.take_bad_responses();
    }
    log.take();

    let url = format!("{base_url}{route}");
    if let Err(e) = navigate(page, &url).await {
        totals
            .failures
            .push(format!("{route}: navigate failed: {e}"));
        return;
    }
    tokio::time::sleep(Duration::from_millis(80)).await;

    for vp in &STANDARD_VIEWPORTS {
        totals.checks += 1;
        if let Err(e) = set_viewport(page, vp).await {
            totals.failures.push(format!("{route} @ {vp}: {e}"));
            continue;
        }
        match probe_page_geometry(page).await {
            Ok(snap) => {
                let report = gate.audit(&snap);
                totals.warning_count += report.warnings().len();
                if !report.passed() {
                    totals.failures.push(report.format_summary());
                }
            }
            Err(e) => totals.failures.push(format!("{route} @ {vp}: {e}")),
        }
    }

    match verify_range_sliders(page, gate, route).await {
        Ok(n) => totals.sliders_verified += n,
        Err(e) => totals.failures.push(e),
    }

    if let Some(s) = srv {
        let bad = s.take_bad_responses();
        if !bad.is_empty() {
            totals
                .failures
                .push(format!("{route}: HTTP >= 400 responses: {bad:?}"));
        }
    }
    let errs = log.take();
    if !errs.is_empty() {
        totals
            .failures
            .push(format!("{route}: console/runtime errors: {errs:?}"));
    }
}

#[tokio::test]
async fn audits_all_routes_across_standard_viewports() {
    let public_dir = resolve_public_dir();
    let routes = discover_routes(&public_dir).expect("discover prerendered routes");
    assert!(
        !routes.is_empty(),
        "anti-vacuity: expected >= 1 route in {}",
        public_dir.display()
    );

    let (srv, base_url) = match resolve_remote_base_url() {
        Some(remote) => (None, remote),
        None => {
            let s = StaticSiteServer::start(public_dir).await;
            let base = s.url("").trim_end_matches('/').to_string();
            (Some(s), base)
        }
    };

    let session = HeadlessSession::launch().await;
    let (page, log) = session.open_page().await;
    let gate = LayoutAudit::default();
    let mut totals = AuditTotals::default();

    for route in &routes {
        audit_single_route(
            &page,
            &log,
            srv.as_ref(),
            &gate,
            &base_url,
            route,
            &mut totals,
        )
        .await;
    }

    session.close().await;

    eprintln!(
        "LayoutAudit summary: {} routes x {} viewports = {} checks, {} range sliders verified, {} failures, {} mobile touch-target warnings",
        routes.len(),
        STANDARD_VIEWPORTS.len(),
        totals.checks,
        totals.sliders_verified,
        totals.failures.len(),
        totals.warning_count,
    );

    assert!(
        totals.failures.is_empty(),
        "LayoutAudit found {} failure(s):\n{}",
        totals.failures.len(),
        totals.failures.join("\n\n")
    );
}
