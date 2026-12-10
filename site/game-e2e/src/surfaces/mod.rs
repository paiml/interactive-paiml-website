//! Multi-surface deterministic playback discovery and dispatch for `STUDIO-PLAYBACK-001`.

pub mod cdp_fixture;
pub mod common;
pub mod maps_terminals;
pub mod models_math_bashrs;
pub mod notebooks;
pub mod sim_finance;

use crate::catalog::{discover_games, discover_wasm_files, GameTarget};
use crate::cdp::{find_chrome, CdpDriver, ChromeProcess};
use crate::clock::VIRTUAL_CLOCK_INIT_JS;
use crate::ctx_err;
use crate::rdf::{write_and_validate_playback, PlaybackSuiteReport};
use crate::runner::verify_game_with_driver;
use crate::server::StaticServer;
use crate::wasm_check::validate_all_wasm;
use crate::CliConfig;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::time::Duration;

/// Interactive surface categories covered by `--all-surfaces`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SurfaceKind {
    Games,
    Simulations,
    Finance,
    Maps,
    Terminals,
    Models,
    Math,
    Bashrs,
    Notebooks,
}

const SURFACE_NAMES: [&str; 9] = [
    "games",
    "simulations",
    "finance",
    "maps",
    "terminals",
    "models",
    "math",
    "bashrs",
    "notebooks",
];

impl SurfaceKind {
    /// Canonical lowercase surface identifier emitted in RDF and summary tables.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        SURFACE_NAMES[self as usize]
    }
}

/// Discovered interactive route target for `--all-surfaces`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SurfaceTarget {
    pub surface: SurfaceKind,
    pub slug: String,
    pub route: String,
    pub bundle: String,
    pub seed: u64,
}

/// SHACL target class discriminator for `contracts/playback/studio-played.shapes.yaml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaybackRunKind {
    Canvas,
    Dom,
    CdpAutomation,
}

/// Unified telemetry emitted for `ont:CanvasPlaybackRun`, `ont:DomInteractiveRun`, or `ont:CdpAutomationRun`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlaybackRunTelemetry {
    pub kind: PlaybackRunKind,
    pub slug: String,
    pub surface: String,
    pub bundle: String,
    pub console_error_count: usize,
    pub http_error_count: usize,
    pub canvas_non_blank: bool,
    pub differential_input_ok: bool,
    pub resize_responsive: bool,
    /// Whether the same input drew the same frame again; `None` on a surface whose adapter
    /// does not check.
    pub deterministic_replay: Option<bool>,
    pub invariant_ok: bool,
    pub assertion_passed: bool,
    pub frame_hash_before: String,
    pub frame_hash_after: String,
}

impl PlaybackRunTelemetry {
    /// Whether this run's surface must report `deterministic_replay`.
    #[must_use]
    pub fn requires_replay(&self) -> bool {
        [SurfaceKind::Games, SurfaceKind::Notebooks]
            .iter()
            .any(|k| k.as_str() == self.surface)
    }

    /// A reported replay must be exact, and a required one must be reported.
    fn replay_ok(&self) -> bool {
        self.deterministic_replay
            .unwrap_or_else(|| !self.requires_replay())
    }

    fn canvas_passed(&self) -> bool {
        [
            self.canvas_non_blank,
            self.differential_input_ok,
            self.resize_responsive,
            self.replay_ok(),
            self.invariant_ok,
            self.frame_hash_before != self.frame_hash_after,
        ]
        .into_iter()
        .all(|ok| ok)
    }

    /// True iff all invariants for this run's surface kind passed.
    #[must_use]
    pub fn all_passed(&self) -> bool {
        let errs_ok = self.console_error_count == 0 && self.http_error_count == 0;
        let body_ok = match self.kind {
            PlaybackRunKind::Canvas => self.canvas_passed(),
            PlaybackRunKind::Dom => self.differential_input_ok && self.replay_ok(),
            PlaybackRunKind::CdpAutomation => self.assertion_passed,
        };
        errs_ok && body_ok
    }
}

fn detect_wasm_bundle(html: &str, fallback: &str) -> String {
    for part in html.split("src=\"/").skip(1) {
        let end = part.find('"').unwrap_or(0);
        let path = &part[..end];
        let dir = path.split('/').next().unwrap_or("");
        if path.ends_with(".js") && !dir.is_empty() && dir != "assets" {
            return dir.to_string();
        }
    }
    fallback.to_string()
}

/// Discovered interactive surface targets plus true pre-truncation total count.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscoveredSurfaces {
    pub targets: Vec<SurfaceTarget>,
    pub total_deployed: usize,
}

fn discover_dir_surface(
    public_dir: &Path,
    dir_name: &str,
    kind: SurfaceKind,
    fallback_bundle: &str,
    max_items: Option<usize>,
) -> Result<(Vec<SurfaceTarget>, usize), String> {
    let root = public_dir.join(dir_name);
    if !root.is_dir() {
        return Ok((Vec::new(), 0));
    }
    let entries = ctx_err(&root.display().to_string(), fs::read_dir(&root))?;
    let mut slugs: Vec<String> = entries
        .flatten()
        .filter(|e| e.path().join("index.html").is_file())
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    slugs.sort();
    let total = slugs.len();
    slugs.truncate(max_items.unwrap_or(usize::MAX));
    let mut out = Vec::with_capacity(slugs.len());
    for (idx, slug) in slugs.into_iter().enumerate() {
        let html_path = root.join(&slug).join("index.html");
        let html = ctx_err("read surface html", fs::read_to_string(&html_path))?;
        out.push(SurfaceTarget {
            surface: kind,
            route: format!("/{dir_name}/{slug}/"),
            bundle: detect_wasm_bundle(&html, fallback_bundle),
            seed: 9000 + idx as u64,
            slug,
        });
    }
    Ok((out, total))
}

fn check_non_empty_surface(name: &str, count: usize, enforce: bool) -> Result<(), String> {
    if enforce && count == 0 {
        return Err(format!("empty required surface discovered: {name}"));
    }
    Ok(())
}

/// Discover all interactive targets across all 9 deployed surfaces under `site_dir`/`public_dir`.
pub fn discover_all_surfaces(
    site_dir: &Path,
    public_dir: &Path,
    max_per_surface: Option<usize>,
) -> Result<DiscoveredSurfaces, String> {
    let enforce_non_empty = max_per_surface.is_some();
    let mut out = Vec::new();
    let mut games = discover_games(site_dir)?;
    let mut total_deployed = games.len();
    games.truncate(max_per_surface.unwrap_or(usize::MAX));
    for g in games {
        out.push(SurfaceTarget {
            surface: SurfaceKind::Games,
            slug: g.slug,
            route: g.route,
            bundle: g.bundle,
            seed: g.seed,
        });
    }
    for (dir, kind, fb) in [
        ("simulations", SurfaceKind::Simulations, "sim"),
        ("finance", SurfaceKind::Finance, "quant"),
        ("maps", SurfaceKind::Maps, "maps"),
        ("terminals", SurfaceKind::Terminals, "termsim"),
        ("models", SurfaceKind::Models, "apr_rt"),
        ("math", SurfaceKind::Math, "math"),
        ("notebooks", SurfaceKind::Notebooks, "nb-pack-01"),
    ] {
        let (found, count) = discover_dir_surface(public_dir, dir, kind, fb, max_per_surface)?;
        check_non_empty_surface(dir, count, enforce_non_empty)?;
        total_deployed += count;
        out.extend(found);
    }
    let has_bashrs = public_dir
        .join("solutions/bashrs-strict-ci-gate/index.html")
        .is_file();
    check_non_empty_surface("bashrs", usize::from(has_bashrs), enforce_non_empty)?;
    if has_bashrs {
        total_deployed += 1;
        out.push(SurfaceTarget {
            surface: SurfaceKind::Bashrs,
            slug: "bashrs-strict-ci-gate".into(),
            route: "/solutions/bashrs-strict-ci-gate/".into(),
            bundle: String::new(),
            seed: 9700,
        });
    }
    Ok(DiscoveredSurfaces {
        targets: out,
        total_deployed,
    })
}

fn verify_game_as_playback(
    driver: &mut dyn CdpDriver,
    server: &StaticServer,
    target: &SurfaceTarget,
) -> Result<PlaybackRunTelemetry, String> {
    let gt = GameTarget {
        slug: target.slug.clone(),
        game_id: format!("GAME-{}", target.slug),
        title: target.slug.clone(),
        bundle: target.bundle.clone(),
        preset: target.slug.clone(),
        seed: target.seed,
        route: target.route.clone(),
        is_studio: target.slug == "studio",
    };
    let g = verify_game_with_driver(driver, server, &gt)?;
    let assertion_passed = g.all_passed();
    Ok(PlaybackRunTelemetry {
        kind: PlaybackRunKind::Canvas,
        slug: g.slug,
        surface: "games".into(),
        bundle: g.bundle,
        console_error_count: g.console_error_count,
        http_error_count: g.http_error_count,
        canvas_non_blank: g.canvas_non_blank,
        differential_input_ok: g.differential_input_ok,
        resize_responsive: g.resize_responsive,
        deterministic_replay: Some(g.deterministic_replay),
        invariant_ok: g.invariant_ok,
        assertion_passed,
        frame_hash_before: g.frame_hash_before,
        frame_hash_after: g.frame_hash_after,
    })
}

type SurfaceHandler =
    fn(&mut dyn CdpDriver, &StaticServer, &SurfaceTarget) -> Result<PlaybackRunTelemetry, String>;

const SURFACE_HANDLERS: [SurfaceHandler; 9] = [
    verify_game_as_playback,
    sim_finance::verify_sim_or_finance,
    sim_finance::verify_sim_or_finance,
    maps_terminals::verify_map,
    maps_terminals::verify_terminal,
    models_math_bashrs::verify_model,
    models_math_bashrs::verify_math,
    models_math_bashrs::verify_bashrs,
    notebooks::verify_notebook,
];

/// Dispatch one `SurfaceTarget` to its surface adapter and return unified `PlaybackRunTelemetry`.
pub fn verify_surface_target(
    driver: &mut dyn CdpDriver,
    server: &StaticServer,
    target: &SurfaceTarget,
) -> Result<PlaybackRunTelemetry, String> {
    SURFACE_HANDLERS[target.surface as usize](driver, server, target)
}

/// Format an aligned ASCII summary table across all tested `--all-surfaces` targets.
#[must_use]
pub fn format_playback_table(runs: &[PlaybackRunTelemetry], shape_verdict: &str) -> String {
    let mut out = String::from("SURFACE | SLUG | RESIZE | DIFF | ERR | VERDICT\n");
    for r in runs {
        let verdict = if r.all_passed() { "PLAYED" } else { "FAIL" };
        out.push_str(&format!(
            "{} | {} | {} | {} | c:{} h:{} | {}\n",
            r.surface,
            r.slug,
            r.resize_responsive,
            r.differential_input_ok,
            r.console_error_count,
            r.http_error_count,
            verdict
        ));
    }
    out.push_str(shape_verdict);
    out
}

fn check_playback_preconditions(report: &PlaybackSuiteReport) -> Result<(), String> {
    let invalid_wasm: Vec<String> = report
        .wasm_checks
        .iter()
        .filter(|w| !w.valid)
        .map(|w| {
            format!(
                "{} ({})",
                w.rel_path,
                w.error.as_deref().unwrap_or("invalid")
            )
        })
        .collect();
    if !invalid_wasm.is_empty() {
        return Err(format!("invalid .wasm binary detected: {invalid_wasm:?}"));
    }
    if report.runs.len() != report.deployed_slug_count {
        return Err(format!(
            "incomplete surface coverage: tested {} of {} deployed routes",
            report.runs.len(),
            report.deployed_slug_count
        ));
    }
    let mut seen = BTreeSet::new();
    for r in &report.runs {
        if !seen.insert((r.surface.as_str(), r.slug.as_str())) {
            return Err(format!("duplicate playback run: {}/{}", r.surface, r.slug));
        }
    }
    Ok(())
}

/// Evaluate all `--all-surfaces` runs and enforce 100% pass rate + `pv shape-validate`.
pub fn finalize_playback_suite(
    report: &PlaybackSuiteReport,
    pv_bin: &Path,
    shapes_path: &Path,
    out_nt: &Path,
) -> Result<String, String> {
    check_playback_preconditions(report)?;
    let failed: Vec<&str> = report
        .runs
        .iter()
        .filter(|r| !r.all_passed())
        .map(|r| r.slug.as_str())
        .collect();
    let verdict = write_and_validate_playback(report, pv_bin, shapes_path, out_nt)?;
    if !failed.is_empty() {
        return Err(format!("surfaces failed playback invariants: {failed:?}"));
    }
    Ok(format_playback_table(&report.runs, &verdict))
}

/// Execute the full `--all-surfaces` CLI pipeline (all 8 surfaces + Surface 7a CDP fixture).
pub fn run_all_surfaces_cli(cfg: &CliConfig) -> Result<String, String> {
    let discovered = discover_all_surfaces(&cfg.site_dir, &cfg.public_dir, cfg.max_per_surface)?;
    let wasm_paths = discover_wasm_files(&cfg.public_dir)?;
    let wasm_checks = validate_all_wasm(&cfg.public_dir, &wasm_paths)?;

    let server = StaticServer::start(cfg.public_dir.clone())?;
    let chrome_bin = cfg.chrome_bin.clone().map_or_else(find_chrome, Ok)?;
    let chrome = ChromeProcess::launch(&chrome_bin, Duration::from_secs(45))?;
    let mut client = chrome.connect_page()?;
    client.add_init_script(VIRTUAL_CLOCK_INIT_JS)?;

    let mut runs = Vec::with_capacity(discovered.targets.len() + 1);
    for t in &discovered.targets {
        runs.push(verify_surface_target(&mut client, &server, t)?);
    }

    let tmp_7a = std::env::temp_dir().join(format!("ipaiml-7a-{}", std::process::id()));
    let srv_root_7a = tmp_7a.join("www");
    let dl_dir_7a = tmp_7a.join("downloads");
    cdp_fixture::write_cdp_7a_fixtures(&srv_root_7a)?;
    let srv_7a = StaticServer::start(srv_root_7a)?;
    let r_7a = cdp_fixture::run_cdp_7a_fixture(&mut client, &srv_7a, &dl_dir_7a)?;
    runs.push(r_7a);
    drop(srv_7a);
    let _ = fs::remove_dir_all(&tmp_7a);

    let deployed_slug_count = cfg
        .max_per_surface
        .map_or(discovered.total_deployed + 1, |_| runs.len());
    let report = PlaybackSuiteReport {
        deployed_slug_count,
        runs,
        wasm_checks,
    };
    finalize_playback_suite(&report, &cfg.pv_bin, &cfg.shapes_path, &cfg.out_nt)
}
