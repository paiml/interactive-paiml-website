//! Individual conformance checks for interactive.paiml.com.

use flate2::{write::GzEncoder, Compression};
use regex::Regex;
use scraper::{Html, Selector};
use sha2::{Digest, Sha256};
use site_prerender::redirects::{self, Redirect};
use std::collections::BTreeSet;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::sync::OnceLock;

/// A single conformance violation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub rule: &'static str,
    pub path: String,
    pub message: String,
}

impl Finding {
    pub fn new(rule: &'static str, path: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            rule,
            path: path.into(),
            message: message.into(),
        }
    }
}

/// Redirect table: every row is sound and resolves to a built page, and each `from` holds
/// exactly the redirect page its row produces (a real page or a stale build fails here).
pub fn check_redirects(rows: &[Redirect], origin: &str, built_dir: &Path) -> Vec<Finding> {
    let is_built = |p: &str| built_dir.join(redirects::page_key(p)).is_file();
    let mut out: Vec<Finding> = redirects::check_table(rows, is_built)
        .into_iter()
        .map(|m| Finding::new("redirects", "content/redirects.toml", m))
        .collect();
    for r in rows {
        let path = built_dir.join(redirects::page_key(&r.from));
        let want = redirects::render_page(origin, &r.to);
        if fs::read_to_string(&path).ok().as_deref() != Some(want.as_str()) {
            let msg = "not its row's redirect page (collision or stale build)";
            out.push(Finding::new("redirects", path.display().to_string(), msg));
        }
    }
    out
}

/// Expected script policy for an HTML page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptPolicy<'a> {
    Zero,
    Pack(&'a str),
}

const REQUIRED_FOOTER_LINKS: &[&str] = &[
    "https://github.com/paiml/aprender",
    "https://noahgift.com/#newsletter",
    "https://noahgift.com/courses/",
    "https://interactive.paiml.com/",
    "https://noahgift.com/",
    "https://paiml.com/",
];

const SHARE_ENCODED: &str = "via%20interactive.paiml.com%20%7C%20aprender%20%7C%20paiml.com";

const REQUIRED_FEED_CTAS: &[(&str, &str)] = &[
    ("aprender", "https://github.com/paiml/aprender"),
    ("newsletter", "https://noahgift.com/#newsletter"),
    ("courses", "https://noahgift.com/courses/"),
    ("noahgift", "https://noahgift.com/"),
    ("interactive", "https://interactive.paiml.com/"),
    ("paiml", "https://paiml.com/"),
];

pub fn gz_len(bytes: &[u8]) -> usize {
    let mut enc = GzEncoder::new(Vec::new(), Compression::best());
    let _ = enc.write_all(bytes);
    enc.finish().map_or(bytes.len(), |v| v.len())
}

fn contains_proven_word(text: &str) -> bool {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)\bproven\b").expect("valid regex"))
        .is_match(text)
}

fn sel(css: &str) -> Selector {
    Selector::parse(css).expect("static selector valid")
}

fn check_ascii_telemetry(doc: &Html, path: &str, out: &mut Vec<Finding>) {
    for marker in [
        "[data-sim-invariant]",
        "[data-sim-metric]",
        "[data-apr-status]",
        "[data-apr-metric]",
        "[data-nb-live]",
        "[data-nb-assertion]",
        "[data-nb-telemetry]",
    ] {
        for node in doc.select(&sel(marker)) {
            let text: String = node.text().collect();
            if !text.is_ascii() {
                out.push(Finding::new(
                    "live-sim",
                    path,
                    format!("{marker} telemetry must be ASCII-only"),
                ));
            }
        }
    }
}

fn check_apr_editor_dom(doc: &Html, path: &str, out: &mut Vec<Finding>) {
    if doc.select(&sel("[data-apr-editor]")).next().is_none() {
        return;
    }
    let summary_ok = doc
        .select(&sel("details.apr-editor[data-apr-editor] > summary"))
        .next()
        .is_some_and(|s| !s.text().collect::<String>().trim().is_empty());
    if !summary_ok {
        out.push(Finding::new(
            "live-sim",
            path,
            "apr-editor must be <details class=\"apr-editor\" data-apr-editor> with non-empty <summary>",
        ));
    }
    for marker in [
        "details.apr-editor[data-apr-editor] textarea[data-apr-spec]",
        "details.apr-editor[data-apr-editor] button[type=\"button\"][data-apr-fix]",
        "details.apr-editor[data-apr-editor] input[type=\"text\"][readonly][data-apr-share-url]",
    ] {
        if doc.select(&sel(marker)).next().is_none() {
            out.push(Finding::new(
                "live-sim",
                path,
                format!("apr-editor missing {marker}"),
            ));
        }
    }
    if let Some(btn) = doc.select(&sel("button[data-apr-fix]")).next() {
        let lbl: String = btn.text().collect();
        if lbl.trim().is_empty() {
            out.push(Finding::new(
                "live-sim",
                path,
                "button[data-apr-fix] missing non-empty label",
            ));
        }
    }
    let inv_text = doc
        .select(&sel("[data-sim-invariant]"))
        .next()
        .map(|inv| inv.text().collect::<String>())
        .unwrap_or_default();
    let inv_trimmed = inv_text.trim();
    if inv_trimmed != "OK"
        && !inv_trimmed.starts_with("OK:")
        && !inv_trimmed.starts_with("FALSIFIED:")
    {
        out.push(Finding::new(
            "live-sim",
            path,
            "apr-editor [data-sim-invariant] must report OK:/FALSIFIED: telemetry",
        ));
    }
}

fn require_sim_markers(
    doc: &Html,
    path: &str,
    markers: &[&str],
    prefix: &str,
    out: &mut Vec<Finding>,
) {
    for marker in markers {
        if doc.select(&sel(marker)).next().is_none() {
            out.push(Finding::new("live-sim", path, format!("{prefix} {marker}")));
        }
    }
}

fn check_math_and_bio_dom(doc: &Html, path: &str, pack: &str, html: &str, out: &mut Vec<Finding>) {
    if pack == "math" || pack == "math2" || pack.starts_with("math-pack-") {
        if doc.select(&sel("math")).next().is_none() {
            out.push(Finding::new(
                "live-sim",
                path,
                "math page missing native <math>",
            ));
        }
        if doc.select(&sel(".proof-tree li")).next().is_none() {
            out.push(Finding::new(
                "live-sim",
                path,
                "math page missing .proof-tree",
            ));
        }
    }
    if pack == "math"
        && doc
            .select(&sel("button[data-sim-step-mode]"))
            .next()
            .is_none()
    {
        out.push(Finding::new(
            "live-sim",
            path,
            "missing button[data-sim-step-mode]",
        ));
    }
    let needs_edu = pack == "bio"
        || (pack == "tierb"
            && (path.contains("ligand-docking-3d") || path.contains("krebs-cycle-flux")));
    if needs_edu && !html.contains("Educational in-silico model") {
        out.push(Finding::new(
            "live-sim",
            path,
            "bio simulation missing 'Educational in-silico model' notice",
        ));
    }
}

fn check_live_sim_dom(
    doc: &Html,
    path: &str,
    pack: &str,
    html: &str,
    built_dir: &Path,
    out: &mut Vec<Finding>,
) {
    require_sim_markers(
        doc,
        path,
        &[
            "[data-sim-root]",
            "[data-sim-canvas]",
            "[data-sim-preset]",
            "[data-sim-poster]",
        ],
        "live simulation page missing",
        out,
    );
    if !matches!(pack, "sim" | "demos" | "gamestudio") {
        require_sim_markers(
            doc,
            path,
            &[
                "[data-sim-toggle]",
                "[data-sim-reset]",
                "[data-sim-steps]",
                "[data-sim-invariant]",
                "[data-sim-metric]",
            ],
            "wave simulation page missing",
            out,
        );
    }
    let needs_scenario = !matches!(
        pack,
        "sim" | "demos" | "agents" | "cloud" | "math" | "gamestudio"
    );
    if needs_scenario
        && doc
            .select(&sel("button[data-sim-scenario]"))
            .next()
            .is_none()
    {
        out.push(Finding::new(
            "live-sim",
            path,
            "missing button[data-sim-scenario]",
        ));
    }
    check_math_and_bio_dom(doc, path, pack, html, out);
    check_sim_apr_urls(doc, path, pack, built_dir, out);
    check_ascii_telemetry(doc, path, out);
    check_apr_editor_dom(doc, path, out);
    check_pack_specific_dom(doc, path, pack, html, out);
}

fn check_sim_apr_urls(
    doc: &Html,
    path: &str,
    pack: &str,
    built_dir: &Path,
    out: &mut Vec<Finding>,
) {
    for node in doc.select(&sel("[data-apr-url]")) {
        if pack == "gamestudio" && node.value().attr("data-sha256").is_some() {
            continue;
        }
        let url = node.value().attr("data-apr-url").unwrap_or("");
        let sha = node.value().attr("data-apr-sha256").unwrap_or("");
        verify_apr_blob_sha(built_dir, url, sha, "live-sim", path, out);
    }
}

fn is_arcade_pack(pack: &str) -> bool {
    pack.starts_with("arcade-pack-") || pack.starts_with("arcade3d-pack-")
}

fn is_sim_pack(pack: &str) -> bool {
    pack.starts_with("sim-pack-")
        || pack.starts_with("sim3d-pack-")
        || pack.starts_with("finance-pack-")
}

fn check_pack_specific_dom(doc: &Html, path: &str, pack: &str, html: &str, out: &mut Vec<Finding>) {
    let arcade = is_arcade_pack(pack);
    let sim = is_sim_pack(pack);
    if arcade || sim {
        require_sim_markers(
            doc,
            path,
            &[
                ".sim-stage-wrap[data-sim-root]",
                "button[data-sim-fullscreen]",
                "details.apr-editor[data-apr-editor]",
            ],
            "pack page missing",
            out,
        );
    }
    if arcade
        && doc
            .select(&sel("[data-touch-pad] [data-touch-key]"))
            .next()
            .is_none()
    {
        out.push(Finding::new(
            "live-sim",
            path,
            "arcade pack missing [data-touch-pad] [data-touch-key] controls",
        ));
    }
    if sim && doc.select(&sel("[data-touch-pad]")).next().is_some() {
        out.push(Finding::new(
            "live-sim",
            path,
            "sim pack must not render [data-touch-pad]",
        ));
    }
    if matches!(pack, "games2d" | "games3d" | "dracula3d") || arcade {
        check_game_dom(doc, path, html, out);
    }
}

fn check_game_touch_and_fullscreen(doc: &Html, path: &str, out: &mut Vec<Finding>) {
    if doc
        .select(&sel(
            ".sim-controls button[data-sim-fullscreen][aria-pressed=\"false\"]",
        ))
        .next()
        .is_none()
    {
        out.push(Finding::new(
            "live-sim",
            path,
            "game page missing .sim-controls button[data-sim-fullscreen][aria-pressed=\"false\"]",
        ));
    }
    if doc
        .select(&sel(
            ".sim-stage-wrap .touch-pad[data-touch-pad][role=\"group\"][aria-label]",
        ))
        .next()
        .is_none()
    {
        out.push(Finding::new(
            "live-sim",
            path,
            "game page missing .sim-stage-wrap .touch-pad[data-touch-pad]",
        ));
    }
    let keys: &[&str] = if path.contains("pinball-2d") {
        &["ArrowLeft", "ArrowRight", "Space"]
    } else {
        &["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Space"]
    };
    for key in keys {
        let query = format!("[data-touch-pad] button[data-touch-key=\"{key}\"]");
        if doc.select(&sel(&query)).next().is_none() {
            out.push(Finding::new(
                "live-sim",
                path,
                format!("game page missing {query}"),
            ));
        }
    }
}

fn check_game_telemetry(doc: &Html, path: &str, out: &mut Vec<Finding>) {
    for marker in ["[data-sim-invariant]", "[data-sim-metric]"] {
        if let Some(node) = doc.select(&sel(marker)).next() {
            let text: String = node.text().collect();
            if !text.is_ascii() {
                out.push(Finding::new(
                    "live-sim",
                    path,
                    format!("{marker} telemetry must be ASCII-only"),
                ));
            }
        }
    }
}

fn check_game_dom(doc: &Html, path: &str, html: &str, out: &mut Vec<Finding>) {
    check_game_touch_and_fullscreen(doc, path, out);
    if doc
        .select(&sel(
            "section#sim [data-sim-root][tabindex=\"0\"][role=\"region\"][aria-label]",
        ))
        .next()
        .is_none()
    {
        out.push(Finding::new(
            "live-sim",
            path,
            "game page missing section#sim [data-sim-root][tabindex=\"0\"][role=\"region\"][aria-label]",
        ));
    }
    if doc.select(&sel("canvas[tabindex=\"-1\"]")).next().is_some()
        || doc
            .select(&sel(
                "section#sim canvas[data-sim-canvas][role=\"img\"][tabindex=\"0\"]",
            ))
            .next()
            .is_none()
    {
        out.push(Finding::new(
            "live-sim",
            path,
            "game canvas must have section#sim role=\"img\" and tabindex=\"0\"",
        ));
    }
    if doc.select(&sel(".kbd-legend kbd")).next().is_none() {
        out.push(Finding::new(
            "live-sim",
            path,
            "game page missing .kbd-legend kbd",
        ));
    }
    if doc.select(&sel("math")).next().is_none() {
        out.push(Finding::new(
            "live-sim",
            path,
            "game page missing native <math> equation",
        ));
    }
    if html.contains("data-games-mounted") {
        out.push(Finding::new(
            "live-sim",
            path,
            "static HTML must not emit runtime data-games-mounted",
        ));
    }
    check_game_telemetry(doc, path, out);
}

fn verify_apr_blob_sha(
    built_dir: &Path,
    url: &str,
    expected_sha: &str,
    rule: &'static str,
    path: &str,
    out: &mut Vec<Finding>,
) {
    let blob_path = built_dir.join(url.trim_start_matches('/'));
    let Ok(bytes) = fs::read(&blob_path) else {
        out.push(Finding::new(
            rule,
            path,
            format!("missing .apr blob '{url}' on disk"),
        ));
        return;
    };
    let actual: String = Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if actual != expected_sha {
        out.push(Finding::new(
            rule,
            path,
            format!("data-sha256 mismatch for '{url}' (disk {actual})"),
        ));
    }
}

fn check_apr_dom_and_blob(doc: &Html, path: &str, built_dir: &Path, out: &mut Vec<Finding>) {
    for marker in [
        "[data-apr-poster]",
        "[data-apr-status]",
        "[data-apr-metric]",
        "[data-apr-reset]",
        ".decision-card",
        ".estimator-diagram",
        "[data-apr-inspector]",
        "a[download]",
        "label[for]",
    ] {
        if doc.select(&sel(marker)).next().is_none() {
            out.push(Finding::new(
                "live-apr",
                path,
                format!("live .apr page missing {marker}"),
            ));
        }
    }
    check_ascii_telemetry(doc, path, out);
    check_apr_editor_dom(doc, path, out);
    let Some(canvas) = doc.select(&sel("canvas[data-apr-model]")).next() else {
        out.push(Finding::new(
            "live-apr",
            path,
            "missing canvas[data-apr-model]",
        ));
        return;
    };
    let url = canvas.value().attr("data-apr-url").unwrap_or("");
    let sha = canvas.value().attr("data-apr-sha256").unwrap_or("");
    verify_apr_blob_sha(built_dir, url, sha, "live-apr", path, out);
}

fn check_gamestudio_dom(
    doc: &Html,
    path: &str,
    html: &str,
    built_dir: &Path,
    out: &mut Vec<Finding>,
) {
    check_live_sim_dom(doc, path, "gamestudio", html, built_dir, out);
    check_game_touch_and_fullscreen(doc, path, out);
    for marker in [
        "[data-studio-app]",
        "[data-studio-template]",
        "[data-studio-proj]",
        "[data-studio-topo]",
        "[data-studio-phys]",
        "[data-studio-brain]",
        "[data-studio-train]",
        "[data-studio-imitate]",
        "[data-studio-export-spec]",
        "[data-studio-export-contract]",
        "[data-studio-export-apr]",
        "button[data-studio-mutant=\"bounds\"]",
        "button[data-studio-mutant=\"los\"]",
        "[data-sim-toggle]",
        "[data-sim-reset]",
        "button[data-sim-scenario]",
        "[data-sim-steps]",
        "[data-sim-invariant]",
        "[data-sim-metric]",
    ] {
        if doc.select(&sel(marker)).next().is_none() {
            out.push(Finding::new(
                "live-sim",
                path,
                format!("game studio page missing {marker}"),
            ));
        }
    }
    if doc.select(&sel("[data-studio-mounted]")).next().is_some() {
        out.push(Finding::new(
            "live-sim",
            path,
            "static HTML must not pre-set data-studio-mounted",
        ));
    }
    let mut opt_count = 0usize;
    for opt in doc.select(&sel("select[data-studio-brain] option[data-apr-url]")) {
        opt_count += 1;
        let url = opt.value().attr("data-apr-url").unwrap_or("");
        let sha = opt.value().attr("data-sha256").unwrap_or("");
        verify_apr_blob_sha(built_dir, url, sha, "live-sim", path, out);
    }
    if opt_count == 0 {
        out.push(Finding::new(
            "live-sim",
            path,
            "game studio missing pre-trained .apr brain options",
        ));
    }
}

fn check_termsim_dom(doc: &Html, path: &str, built_dir: &Path, out: &mut Vec<Finding>) {
    require_sim_markers(
        doc,
        path,
        &[
            "[data-sim-root][data-term-tape-url]",
            "canvas[data-sim-canvas]",
            "[data-sim-poster]",
            "[data-sim-toggle]",
            "[data-sim-reset]",
            "[data-sim-step]",
            "select[data-sim-speed]",
            "[data-sim-readout]",
            "[data-sim-metric]",
            "pre.code-block",
        ],
        "live termsim page missing",
        out,
    );
    if doc.select(&sel("[data-termsim-mounted]")).next().is_some() {
        out.push(Finding::new(
            "live-sim",
            path,
            "static HTML must not pre-set data-termsim-mounted",
        ));
    }
    check_ascii_telemetry(doc, path, out);
    for root in doc.select(&sel("[data-sim-root][data-term-tape-url]")) {
        let url = root.value().attr("data-term-tape-url").unwrap_or("");
        let tape_path = built_dir.join(url.trim_start_matches('/'));
        let ok = fs::read(&tape_path).is_ok_and(|b| b.starts_with(b"TRMT\x01"));
        if !ok {
            out.push(Finding::new(
                "live-sim",
                path,
                format!("missing or invalid .termtape asset '{url}'"),
            ));
        }
    }
}

fn check_bashrs_dom(doc: &Html, path: &str, out: &mut Vec<Finding>) {
    for marker in [
        "[data-bashrs-playground]",
        "textarea[data-bashrs-input]",
        "[data-bashrs-output]",
        "[data-bashrs-status]",
        "[data-bashrs-receipt]",
        "button[data-bashrs-autofix]",
        "button[data-bashrs-reset]",
        "button[data-bashrs-preset=\"rm-rf-cve\"]",
        "button[data-bashrs-preset=\"eval-inject\"]",
        "button[data-bashrs-preset=\"unquoted-var\"]",
        "button[data-bashrs-preset=\"strict-header\"]",
    ] {
        if doc.select(&sel(marker)).next().is_none() {
            out.push(Finding::new(
                "live-bashrs",
                path,
                format!("live bashrs playground missing {marker}"),
            ));
        }
    }
}

fn check_maps_csp_and_disclosures(doc: &Html, path: &str, html: &str, out: &mut Vec<Finding>) {
    let csp_ok = doc
        .select(&sel("meta[http-equiv=\"Content-Security-Policy\"]"))
        .next()
        .and_then(|m| m.value().attr("content"))
        .is_some_and(|c| {
            c.contains("script-src 'self' 'wasm-unsafe-eval'")
                && c.contains("connect-src 'self' ws://127.0.0.1:* ws://localhost:*")
                && c.contains("object-src 'none'")
        });
    if !csp_ok {
        out.push(Finding::new(
            "live-maps",
            path,
            "maps page missing strict Content-Security-Policy meta tag",
        ));
    }
    for req in [
        "0.35x",
        "0.1225x",
        "Ecological fallacy",
        "[State-Level, N=51]",
    ] {
        if !html.contains(req) {
            out.push(Finding::new(
                "live-maps",
                path,
                format!("maps page missing mandatory disclosure '{req}'"),
            ));
        }
    }
}

fn check_maps_dom(doc: &Html, path: &str, html: &str, out: &mut Vec<Finding>) {
    for marker in [
        "[data-maps-atlas]",
        "[data-maps-atlas] canvas",
        "[data-maps-poster]",
        "[data-maps-status]",
        "[data-maps-year-label]",
        "input[type=\"range\"][data-maps-year]",
        "select[data-maps-lens]",
        "button[data-maps-play]",
        "button[data-maps-zoom-in]",
        "button[data-maps-zoom-out]",
        "button[data-maps-reset]",
        "[data-maps-stats]",
        "[data-maps-sort]",
        "tbody[data-maps-table-body]",
    ] {
        if doc.select(&sel(marker)).next().is_none() {
            out.push(Finding::new(
                "live-maps",
                path,
                format!("live maps page missing {marker}"),
            ));
        }
    }
    check_maps_csp_and_disclosures(doc, path, html, out);
}

fn check_notebooks_dom(doc: &Html, path: &str, html: &str, out: &mut Vec<Finding>) {
    for marker in [
        "[data-notebook-stage]",
        "canvas[data-notebook-preset]",
        "output[aria-live=\"polite\"][data-nb-live]",
        "[data-nb-assertion]",
        "[data-nb-telemetry]",
        "textarea[data-nb-spec]",
        "input[data-nb-share]",
        "button[data-nb-mode]",
        "button[data-nb-falsify]",
        "button[data-nb-repair]",
        "button[data-nb-export-json]",
        "button[data-nb-export-ipynb]",
        "button[data-nb-export-svg]",
        "button[data-nb-export-png]",
        "tbody[data-nb-table]",
    ] {
        if doc.select(&sel(marker)).next().is_none() {
            out.push(Finding::new(
                "live-notebooks",
                path,
                format!("notebook page missing {marker}"),
            ));
        }
    }
    if !html.contains("img-src 'self' data: blob:") {
        out.push(Finding::new(
            "live-notebooks",
            path,
            "notebook page missing NOTEBOOKS_CSP img-src blob: directive",
        ));
    }
    check_ascii_telemetry(doc, path, out);
}

fn check_scripts(
    doc: &Html,
    html: &str,
    path: &str,
    policy: ScriptPolicy<'_>,
    built_dir: &Path,
    out: &mut Vec<Finding>,
) -> usize {
    let before = out.len();
    check_scripts_inner(doc, html, path, policy, built_dir, out);
    out.len() - before
}

fn check_pack_dom(
    doc: &Html,
    html: &str,
    path: &str,
    pack: &str,
    built_dir: &Path,
    out: &mut Vec<Finding>,
) {
    match pack {
        "apr_rt" => check_apr_dom_and_blob(doc, path, built_dir, out),
        "bashrs" => check_bashrs_dom(doc, path, out),
        "gamestudio" => check_gamestudio_dom(doc, path, html, built_dir, out),
        "termsim" => check_termsim_dom(doc, path, built_dir, out),
        "maps" => check_maps_dom(doc, path, html, out),
        p if p.starts_with("nb-pack-") => check_notebooks_dom(doc, path, html, out),
        _ => check_live_sim_dom(doc, path, pack, html, built_dir, out),
    }
}

fn check_boot_script_tag(
    s: scraper::ElementRef<'_>,
    pattern: &str,
    path: &str,
    built_dir: &Path,
    out: &mut Vec<Finding>,
) {
    let src = s.value().attr("src").unwrap_or("");
    let kind = s.value().attr("type").unwrap_or("");
    let inline = s.text().collect::<String>();
    let re = Regex::new(pattern).expect("valid regex");
    if kind != "module" || !re.is_match(src) || !inline.trim().is_empty() {
        out.push(Finding::new(
            "zero-js",
            path,
            format!("disallowed script src='{src}' type='{kind}'"),
        ));
    } else if !built_dir.join(src.trim_start_matches('/')).is_file() {
        out.push(Finding::new(
            "zero-js",
            path,
            format!("referenced boot script '{src}' does not exist on disk"),
        ));
    }
}

const MP4_EXPORT_BOOT_PATTERN: &str = r"^/mp4-export/mp4_export_boot\.[0-9a-f]{16}\.js$";

fn check_mp4_export_dom(doc: &Html, path: &str, out: &mut Vec<Finding>) {
    require_sim_markers(
        doc,
        path,
        &[
            ".sim-export-bar[data-mp4-export-bar][data-mp4-canvas][data-mp4-hud-selectors][data-mp4-url]",
            "select[data-mp4-duration]",
            "select[data-mp4-resolution]",
            "select[data-mp4-framing]",
            "details.mp4-burnins[data-mp4-burnins]",
            "select[data-mp4-preset]",
            "input[type=\"checkbox\"][data-mp4-burn=\"url\"]",
            "input[type=\"checkbox\"][data-mp4-burn=\"math\"]",
            "input[type=\"checkbox\"][data-mp4-burn=\"static\"]",
            "input[type=\"checkbox\"][data-mp4-burn=\"dynamic\"]",
            "input[type=\"checkbox\"][data-mp4-burn=\"code\"]",
            "button[data-mp4-export-trigger]",
            "output[data-mp4-output]",
        ],
        "canvas page missing",
        out,
    );
}

fn check_scripts_inner(
    doc: &Html,
    html: &str,
    path: &str,
    policy: ScriptPolicy<'_>,
    built_dir: &Path,
    out: &mut Vec<Finding>,
) {
    let scripts: Vec<_> = doc.select(&sel("script")).collect();
    let pack = match policy {
        ScriptPolicy::Zero => {
            if !scripts.is_empty() {
                out.push(Finding::new("zero-js", path, "unexpected <script> tag"));
            }
            return;
        }
        ScriptPolicy::Pack(pack) => pack,
    };
    let prefix = site_prerender::vendor::pack_prefix(pack);
    let pattern = format!(
        r"^/{}/{}_boot\.[0-9a-f]{{16}}\.js$",
        regex::escape(pack),
        regex::escape(&prefix)
    );
    check_pack_dom(doc, html, path, pack, built_dir, out);
    if scripts.len() == 1 {
        check_boot_script_tag(scripts[0], &pattern, path, built_dir, out);
    } else if scripts.len() == 2 && pack != "bashrs" {
        check_boot_script_tag(scripts[0], &pattern, path, built_dir, out);
        check_boot_script_tag(scripts[1], MP4_EXPORT_BOOT_PATTERN, path, built_dir, out);
        check_mp4_export_dom(doc, path, out);
    } else {
        out.push(Finding::new(
            "zero-js",
            path,
            format!(
                "expected 1 module boot script (or 2 with mp4-export), found {}",
                scripts.len()
            ),
        ));
    }
}

fn check_inline_handlers(doc: &Html, path: &str, out: &mut Vec<Finding>) -> usize {
    let mut count = 0usize;
    for node in doc.select(&sel("*")) {
        for (k, v) in node.value().attrs() {
            let kl = k.to_ascii_lowercase();
            let vl = v.trim().to_ascii_lowercase();
            if kl.starts_with("on")
                || vl.starts_with("javascript:")
                || vl.starts_with("data:text/html")
            {
                count += 1;
                out.push(Finding::new(
                    "zero-js",
                    path,
                    format!("forbidden attribute {k}='{v}'"),
                ));
            }
        }
    }
    count
}

fn check_a11y(doc: &Html, path: &str, out: &mut Vec<Finding>) {
    let mut prev_level: Option<u8> = None;
    for h in doc.select(&sel("h1, h2, h3, h4, h5, h6")) {
        let lvl = h.value().name().as_bytes()[1] - b'0';
        if let Some(prev) = prev_level {
            if lvl > prev + 1 {
                out.push(Finding::new(
                    "s-a11y",
                    path,
                    format!("heading jump h{prev} -> h{lvl}"),
                ));
            }
        } else if lvl != 1 {
            out.push(Finding::new(
                "s-a11y",
                path,
                format!("first heading is h{lvl}, expected h1"),
            ));
        }
        prev_level = Some(lvl);
    }

    if doc.select(&sel("summary h2")).next().is_some() {
        out.push(Finding::new(
            "s-a11y",
            path,
            "<h2> must stay outside <summary>",
        ));
    }

    for img in doc.select(&sel("img")) {
        let alt = img.value().attr("alt").unwrap_or("").trim();
        if alt.is_empty() {
            out.push(Finding::new("s-a11y", path, "<img> missing non-empty alt"));
        }
    }

    let labels: BTreeSet<&str> = doc
        .select(&sel("label[for]"))
        .filter_map(|l| l.value().attr("for"))
        .collect();
    for ctrl in doc.select(&sel("select, input, textarea")) {
        let id = ctrl.value().attr("id").unwrap_or("");
        if id.is_empty() || !labels.contains(id) {
            out.push(Finding::new(
                "s-a11y",
                path,
                format!("form control id='{id}' missing <label for>"),
            ));
        }
    }
}

fn check_share_template(
    doc: &Html,
    path: &str,
    check_share_menu: bool,
    out: &mut Vec<Finding>,
) -> usize {
    let Some(footer) = doc
        .select(&sel("footer.share-brand[data-share-template=\"v1\"]"))
        .next()
    else {
        out.push(Finding::new(
            "share-template",
            path,
            "missing <footer class=\"share-brand\" data-share-template=\"v1\">",
        ));
        return 0;
    };

    let has_logo = footer
        .select(&sel("img[src=\"/img/paiml-logo.svg\"]"))
        .next()
        .is_some();
    if !has_logo {
        out.push(Finding::new(
            "share-template",
            path,
            "footer missing /img/paiml-logo.svg",
        ));
    }

    let hrefs: BTreeSet<&str> = footer
        .select(&sel("a[href]"))
        .filter_map(|a| a.value().attr("href"))
        .collect();
    let mut link_hits = 0usize;
    for req in REQUIRED_FOOTER_LINKS {
        if hrefs.contains(req) {
            link_hits += 1;
        } else {
            out.push(Finding::new(
                "share-template",
                path,
                format!("footer missing required link {req}"),
            ));
        }
    }

    if check_share_menu {
        let has_tag = doc
            .select(&sel("details.share-menu a[href]"))
            .filter_map(|a| a.value().attr("href"))
            .any(|h| h.contains(SHARE_ENCODED));
        if !has_tag {
            out.push(Finding::new(
                "share-template",
                path,
                "share menu missing 'via interactive.paiml.com | aprender | paiml.com'",
            ));
        }
    }
    usize::from(has_logo) + link_hits
}

const PNG_SIGNATURE: &[u8; 8] = &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
const OG_PNG_WIDTH: u32 = 1200;
const OG_PNG_HEIGHT: u32 = 630;
const MAX_OG_PNG_BYTES: usize = 307_200;

fn meta_content<'a>(doc: &'a Html, prop: &str) -> Option<&'a str> {
    let q = format!("meta[property=\"{prop}\"]");
    doc.select(&sel(&q))
        .next()
        .and_then(|m| m.value().attr("content"))
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn meta_name_content<'a>(doc: &'a Html, name: &str) -> Option<&'a str> {
    let q = format!("meta[name=\"{name}\"]");
    doc.select(&sel(&q))
        .next()
        .and_then(|m| m.value().attr("content"))
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn expected_og_type(path: &str) -> &'static str {
    let trimmed = path.trim_end_matches("/index.html").trim_matches('/');
    if trimmed.contains('/') {
        "article"
    } else {
        "website"
    }
}

/// Width and height read from the PNG signature and IHDR chunk; `None` when the bytes are not a
/// PNG with a leading IHDR.
fn png_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 24 || &bytes[..8] != PNG_SIGNATURE || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    Some((width, height))
}

fn validate_og_png_bytes(bytes: &[u8], path: &str, url: &str, out: &mut Vec<Finding>) {
    if bytes.is_empty() || bytes.len() > MAX_OG_PNG_BYTES {
        out.push(Finding::new(
            "og-integrity",
            path,
            format!(
                "og:image PNG size {} B outside 1..={MAX_OG_PNG_BYTES} B: {url}",
                bytes.len()
            ),
        ));
        return;
    }
    let Some((width, height)) = png_dimensions(bytes) else {
        out.push(Finding::new(
            "og-integrity",
            path,
            format!("og:image target is not a valid PNG with IHDR header: {url}"),
        ));
        return;
    };
    if width != OG_PNG_WIDTH || height != OG_PNG_HEIGHT {
        out.push(Finding::new(
            "og-integrity",
            path,
            format!(
                "og:image PNG dimensions {width}x{height} != {OG_PNG_WIDTH}x{OG_PNG_HEIGHT}: {url}"
            ),
        ));
    }
}

fn check_og_image_target(url: &str, path: &str, built_dir: &Path, out: &mut Vec<Finding>) {
    if !url.ends_with(".png") {
        out.push(Finding::new(
            "og-integrity",
            path,
            format!("og:image must be a .png raster (SVG/other forbidden): {url}"),
        ));
        return;
    }
    let rel = url
        .strip_prefix("https://interactive.paiml.com/")
        .or_else(|| url.strip_prefix('/'))
        .unwrap_or("");
    let file_path = built_dir.join(rel);
    if rel.is_empty() || !file_path.is_file() {
        out.push(Finding::new(
            "og-integrity",
            path,
            format!("og:image target missing on disk: {url}"),
        ));
        return;
    }
    let bytes = fs::read(&file_path).unwrap_or_default();
    validate_og_png_bytes(&bytes, path, url, out);
}

fn check_og_metadata(doc: &Html, path: &str, built_dir: &Path, out: &mut Vec<Finding>) -> bool {
    let before = out.len();
    let canonical = doc
        .select(&sel("link[rel=\"canonical\"]"))
        .next()
        .and_then(|l| l.value().attr("href"))
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if canonical.is_none() {
        out.push(Finding::new("og-integrity", path, "missing canonical link"));
    }
    for prop in ["og:site_name", "og:title", "og:description", "og:image:alt"] {
        if meta_content(doc, prop).is_none() {
            out.push(Finding::new(
                "og-integrity",
                path,
                format!("missing {prop}"),
            ));
        }
    }
    let want_type = expected_og_type(path);
    if meta_content(doc, "og:type") != Some(want_type) {
        out.push(Finding::new(
            "og-integrity",
            path,
            format!("expected og:type='{want_type}'"),
        ));
    }
    if meta_name_content(doc, "twitter:card") != Some("summary_large_image") {
        out.push(Finding::new(
            "og-integrity",
            path,
            "missing or invalid twitter:card (expected summary_large_image)",
        ));
    }
    if meta_content(doc, "og:image:width") != Some("1200")
        || meta_content(doc, "og:image:height") != Some("630")
    {
        out.push(Finding::new(
            "og-integrity",
            path,
            "missing or invalid og:image:width/height (expected 1200x630)",
        ));
    }
    let og_url = meta_content(doc, "og:url");
    if og_url.is_none() || (canonical.is_some() && og_url != canonical) {
        out.push(Finding::new(
            "og-integrity",
            path,
            "missing or mismatched og:url vs canonical",
        ));
    }
    match meta_content(doc, "og:image") {
        None => out.push(Finding::new("og-integrity", path, "missing og:image")),
        Some(url) => check_og_image_target(url, path, built_dir, out),
    }
    out.len() == before
}

fn count_sitemap_products(sitemap_xml: &str) -> usize {
    sitemap_xml
        .split("<loc>")
        .skip(1)
        .filter_map(|part| part.split_once("</loc>").map(|(u, _)| u.trim()))
        .filter(|url| {
            url.strip_prefix("https://interactive.paiml.com/")
                .unwrap_or("")
                .trim_matches('/')
                .contains('/')
        })
        .count()
}

fn extract_claimed_product_count(text: &str) -> Option<usize> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"(\d+)\s+reproducible Sovereign AI Stack artifacts").expect("valid regex")
    });
    re.captures(text)
        .and_then(|c| c.get(1))
        .and_then(|m| m.as_str().parse::<usize>().ok())
}

/// Assert that home page hero lede and meta description match the exact product URL count in `sitemap.xml`.
pub fn check_home_product_count(home_html: &str, sitemap_xml: &str) -> Vec<Finding> {
    let mut out = Vec::new();
    let sitemap_products = count_sitemap_products(sitemap_xml);
    if sitemap_products == 0 {
        out.push(Finding::new(
            "home-count",
            "sitemap.xml",
            "anti-vacuity refusal: sitemap.xml contains 0 product URLs",
        ));
        return out;
    }
    let doc = Html::parse_document(home_html);
    let desc_claimed =
        meta_name_content(&doc, "description").and_then(extract_claimed_product_count);
    if desc_claimed != Some(sitemap_products) {
        out.push(Finding::new(
            "home-count",
            "index.html",
            format!(
                "home meta description claims {desc_claimed:?} artifacts, sitemap.xml has {sitemap_products} product URLs"
            ),
        ));
    }
    let hero_claimed = doc
        .select(&sel("section#hero p.lede"))
        .next()
        .map(|p| p.text().collect::<String>())
        .as_deref()
        .and_then(extract_claimed_product_count);
    if hero_claimed != Some(sitemap_products) {
        out.push(Finding::new(
            "home-count",
            "index.html",
            format!(
                "home hero lede claims {hero_claimed:?} artifacts, sitemap.xml has {sitemap_products} product URLs"
            ),
        ));
    }
    out
}

/// Metrics returned for SHACL graph export on one inspected HTML page.
pub struct PageInspection {
    pub doc: Html,
    pub script_count: usize,
    pub forbidden_script_count: usize,
    pub inline_handler_count: usize,
    pub proven_literal_count: usize,
    pub og_complete: bool,
    pub a11y_valid: bool,
    pub share_footer_count: usize,
    pub finance_citation_count: usize,
    pub finance_vintage_date: String,
    pub finance_license_spdx: String,
    pub finance_mathml_count: usize,
    pub finance_disclaimer_present: bool,
    pub notebook_seed: u64,
    pub notebook_license_spdx: String,
    pub notebook_ref_vector: String,
    pub notebook_falsified_by: String,
    pub notebook_prose_count: usize,
    pub notebook_dataset_sha256: String,
    pub notebook_sibling_present: bool,
}

fn csp_script_src(policy: &str) -> &str {
    policy
        .split(';')
        .map(str::trim)
        .find(|d| d.starts_with("script-src"))
        .unwrap_or("")
}

fn check_universal_csp(doc: &Html, path: &str, policy: ScriptPolicy<'_>, out: &mut Vec<Finding>) {
    let Some(content) = doc
        .select(&sel("meta[http-equiv=\"Content-Security-Policy\"]"))
        .next()
        .and_then(|m| m.value().attr("content"))
    else {
        out.push(Finding::new(
            "csp",
            path,
            "HTML page missing strict <meta http-equiv=\"Content-Security-Policy\">",
        ));
        return;
    };
    let script_src = csp_script_src(content);
    let base_ok = content.contains("default-src 'self'") && content.contains("object-src 'none'");
    let script_safe =
        !script_src.contains("'unsafe-inline'") && !script_src.contains("'unsafe-eval'");
    let zero_ok = !matches!(policy, ScriptPolicy::Zero) || script_src == "script-src 'none'";
    let no_meta_framing = !content.contains("frame-ancestors")
        && doc
            .select(&sel("meta[http-equiv=\"X-Frame-Options\"]"))
            .next()
            .is_none();
    if !(base_ok && script_safe && zero_ok && no_meta_framing) {
        out.push(Finding::new(
            "csp",
            path,
            format!("HTML page has weak or mismatched Content-Security-Policy: '{content}'"),
        ));
    }
}

/// Validate a single HTML page against zero-JS, S-A11Y, OG, live-sim DOM, and share rules.
pub fn inspect_html_page(
    html: &str,
    path: &str,
    policy: ScriptPolicy<'_>,
    require_share_menu: bool,
    built_dir: &Path,
) -> (PageInspection, Vec<Finding>) {
    let doc = Html::parse_document(html);
    let mut out = Vec::new();
    check_universal_csp(&doc, path, policy, &mut out);
    let script_count = doc.select(&sel("script")).count();
    let forbidden_script_count = check_scripts(&doc, html, path, policy, built_dir, &mut out);
    let inline_handler_count = check_inline_handlers(&doc, path, &mut out);
    let a11y_before = out.len();
    check_a11y(&doc, path, &mut out);
    let a11y_valid = !out[a11y_before..].iter().any(|f| f.rule == "s-a11y");
    let share_footer_count = check_share_template(&doc, path, require_share_menu, &mut out);
    let og_complete = check_og_metadata(&doc, path, built_dir, &mut out);
    let proven_literal_count = usize::from(contains_proven_word(html));
    if proven_literal_count > 0 {
        out.push(Finding::new(
            "proof-first",
            path,
            "page copy contains forbidden word 'proven'",
        ));
    }
    let finance_citation_count = doc.select(&sel("[data-finance-citation]")).count();
    let finance_vintage_date = doc
        .select(&sel("[data-finance-vintage]"))
        .next()
        .map(|n| n.text().collect::<String>().trim().to_string())
        .unwrap_or_default();
    let finance_license_spdx = doc
        .select(&sel("[data-finance-license]"))
        .next()
        .map(|n| n.text().collect::<String>().trim().to_string())
        .unwrap_or_default();
    let finance_mathml_count = doc.select(&sel("math")).count();
    let finance_disclaimer_present = doc
        .select(&sel("[data-finance-disclaimer]"))
        .next()
        .is_some_and(|n| {
            n.text()
                .collect::<String>()
                .contains("Educational simulation only")
        });
    let nb_text = |s: &str| {
        doc.select(&sel(s))
            .next()
            .map(|n| n.text().collect::<String>().trim().to_string())
            .unwrap_or_default()
    };
    let notebook_seed = nb_text("[data-nb-seed]").parse::<u64>().unwrap_or(0);
    let notebook_license_spdx = nb_text("[data-nb-license]");
    let notebook_ref_vector = nb_text("[data-nb-ref-vector]");
    let notebook_falsified_by = nb_text("[data-nb-falsified-by]");
    let notebook_prose_count = doc.select(&sel("[data-nb-prose-cell]")).count();
    let notebook_dataset_sha256 = nb_text("[data-nb-dataset-sha]");
    let notebook_sibling_present = doc.select(&sel("a[data-nb-sibling]")).next().is_some();
    let metrics = PageInspection {
        doc,
        script_count,
        forbidden_script_count,
        inline_handler_count,
        proven_literal_count,
        og_complete,
        a11y_valid,
        share_footer_count,
        finance_citation_count,
        finance_vintage_date,
        finance_license_spdx,
        finance_mathml_count,
        finance_disclaimer_present,
        notebook_seed,
        notebook_license_spdx,
        notebook_ref_vector,
        notebook_falsified_by,
        notebook_prose_count,
        notebook_dataset_sha256,
        notebook_sibling_present,
    };
    (metrics, out)
}

/// Validate a single HTML page against zero-JS, S-A11Y, live-sim DOM, and 6-element share rules.
pub fn check_html_page(
    html: &str,
    path: &str,
    policy: ScriptPolicy<'_>,
    require_share_menu: bool,
    built_dir: &Path,
) -> Vec<Finding> {
    inspect_html_page(html, path, policy, require_share_menu, built_dir).1
}

/// Validate that a cheatsheet detail page renders a real multi-panel board and no poster fallback.
fn push_if(out: &mut Vec<Finding>, cond: bool, path: &str, msg: String) {
    if cond {
        out.push(Finding::new("cheatsheet-board", path, msg));
    }
}

pub fn check_cheatsheet_detail(html: &str, path: &str) -> Vec<Finding> {
    let doc = Html::parse_document(html);
    let mut out = Vec::new();
    let panels = doc.select(&sel("section.sheet-panel")).count();
    let rows = doc.select(&sel(".sheet-row")).count();
    push_if(
        &mut out,
        doc.select(&sel("[data-cheatsheet-board]")).next().is_none(),
        path,
        "cheatsheet detail page missing [data-cheatsheet-board]".into(),
    );
    push_if(
        &mut out,
        panels < 4,
        path,
        format!("cheatsheet detail page has {panels} section.sheet-panel elements, need >= 4"),
    );
    push_if(
        &mut out,
        rows < 12,
        path,
        format!("cheatsheet detail page has {rows} reference rows, need >= 12"),
    );
    push_if(
        &mut out,
        doc.select(&sel("main img.poster-img")).next().is_some(),
        path,
        "cheatsheet detail page must not render <img class=\"poster-img\"> fallback inside <main>"
            .into(),
    );
    out
}
/// Validate hex colors in CSS or SVG against the design-token palette.
pub fn check_palette_colors(text: &str, path: &str, allowed: &BTreeSet<String>) -> Vec<Finding> {
    let re = Regex::new(r"#[0-9a-fA-F]{3,8}\b").expect("valid hex regex");
    let mut out = Vec::new();
    for m in re.find_iter(text) {
        let hex = m.as_str().to_ascii_lowercase();
        if !allowed.contains(&hex) {
            out.push(Finding::new(
                "tokens",
                path,
                format!("color {hex} is not in tokens.toml"),
            ));
        }
    }
    out
}

/// Validate mobile touch D-pad and fullscreen CSS rules in `site.css`.
pub fn check_mobile_game_css(css: &str, path: &str) -> Vec<Finding> {
    let mut out = Vec::new();
    if css.contains('\\') {
        out.push(Finding::new(
            "s-a11y",
            path,
            "CSS contains stray backslash escape",
        ));
    }
    for req in [
        ".touch-pad button",
        "min-width: 48px",
        "min-height: 48px",
        "touch-action: none",
        ".sim-stage-wrap:fullscreen",
        ".sim-stage-wrap.is-fullscreen",
        "prefers-reduced-motion",
    ] {
        if !css.contains(req) {
            out.push(Finding::new(
                "s-a11y",
                path,
                format!("CSS missing mobile/fullscreen rule '{req}'"),
            ));
        }
    }
    out
}

/// Validate an SVG poster (size <= 4,000 B, zero active SVG content, palette-only colors).
pub fn check_svg_poster(svg: &str, path: &str, allowed: &BTreeSet<String>) -> Vec<Finding> {
    let mut out = check_palette_colors(svg, path, allowed);
    if svg.len() > 4_000 {
        out.push(Finding::new(
            "svg-budget",
            path,
            format!("SVG poster {} B exceeds 4,000 B limit", svg.len()),
        ));
    }
    let lower = svg.to_ascii_lowercase();
    for bad in [
        "<script",
        "javascript:",
        "<foreignobject",
        "<animate",
        "<set",
    ] {
        if lower.contains(bad) {
            out.push(Finding::new(
                "svg-active",
                path,
                format!("active SVG content '{bad}' forbidden"),
            ));
        }
    }
    let event_re = Regex::new(r"\bon[a-z]+\s*=").expect("valid event regex");
    if event_re.is_match(&lower) {
        out.push(Finding::new(
            "svg-active",
            path,
            "SVG event handler attribute forbidden",
        ));
    }
    out
}

fn is_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Public JSON may link only to this site, its CTA targets and the two share endpoints.
/// An allowlist keeps any other host or repository out without having to name one.
fn check_public_links(raw: &str, path: &str, out: &mut Vec<Finding>) {
    static URL: OnceLock<Regex> = OnceLock::new();
    static ALLOWED: OnceLock<Regex> = OnceLock::new();
    let url = URL.get_or_init(|| {
        Regex::new(r#"[a-zA-Z][a-zA-Z0-9+.-]*://[^\s"\\<>]*"#).expect("valid url regex")
    });
    let allowed = ALLOWED.get_or_init(|| {
        Regex::new(concat!(
            r"^https://((interactive\.paiml\.com|paiml\.com|noahgift\.com)/",
            r"|github\.com/paiml/aprender$|x\.com/intent/|www\.linkedin\.com/sharing/)",
        ))
        .expect("valid allowlist regex")
    });
    for found in url.find_iter(raw).map(|m| m.as_str()) {
        if !allowed.is_match(found) {
            out.push(Finding::new(
                "public-links",
                path,
                format!("link outside the public allowlist: '{found}'"),
            ));
        }
    }
}

/// Every catalog or feed item must say `embed_capable` exactly when its built page has a canvas.
pub fn check_embed_capable(raw: &str, path: &str, built_dir: &Path) -> Vec<Finding> {
    let mut out = Vec::new();
    let Ok(v) = serde_json::from_str::<serde_json::Value>(raw) else {
        out.push(Finding::new("embed-capable", path, "invalid JSON"));
        return out;
    };
    for item in v["items"].as_array().into_iter().flatten() {
        let url = item["url"].as_str().unwrap_or("");
        let rel = url.trim_start_matches("https://interactive.paiml.com/");
        let Ok(page) = fs::read_to_string(built_dir.join(rel).join("index.html")) else {
            out.push(Finding::new(
                "embed-capable",
                path,
                format!("no built page for item url '{url}'"),
            ));
            continue;
        };
        if item["embed_capable"].as_bool() != Some(page.contains("<canvas")) {
            out.push(Finding::new(
                "embed-capable",
                path,
                format!("embed_capable disagrees with the canvas on '{url}'"),
            ));
        }
    }
    out
}

fn check_feed_item_meta(item: &serde_json::Value, idx: usize, path: &str, out: &mut Vec<Finding>) {
    let sha = item["receipt_sha256"].as_str().unwrap_or("");
    if !is_sha256_hex(sha) {
        out.push(Finding::new(
            "marketing-feed",
            path,
            format!("item[{idx}] invalid receipt_sha256 '{sha}'"),
        ));
    }
    if !item["embed_capable"].is_boolean() {
        out.push(Finding::new(
            "marketing-feed",
            path,
            format!("item[{idx}] missing boolean embed_capable"),
        ));
    }
    if item["pack"].as_str().unwrap_or("").is_empty() {
        out.push(Finding::new(
            "marketing-feed",
            path,
            format!("item[{idx}] missing non-empty pack"),
        ));
    }
    for (key, expected) in REQUIRED_FEED_CTAS {
        if item["cta_links"][key].as_str() != Some(*expected) {
            out.push(Finding::new(
                "marketing-feed",
                path,
                format!("item[{idx}] missing/wrong cta_links.{key}"),
            ));
        }
    }
}

fn check_feed_item(
    item: &serde_json::Value,
    idx: usize,
    path: &str,
    seen_slugs: &mut BTreeSet<String>,
    seen_urls: &mut BTreeSet<String>,
    out: &mut Vec<Finding>,
) {
    let slug = item["slug"].as_str().unwrap_or("");
    let url = item["url"].as_str().unwrap_or("");
    if slug.is_empty() || !seen_slugs.insert(slug.to_string()) {
        out.push(Finding::new(
            "marketing-feed",
            path,
            format!("item[{idx}] empty or duplicate slug '{slug}'"),
        ));
    }
    if url.is_empty() || !seen_urls.insert(url.to_string()) {
        out.push(Finding::new(
            "marketing-feed",
            path,
            format!("item[{idx}] empty or duplicate url '{url}'"),
        ));
    }
    for field in ["title", "summary", "contract"] {
        if contains_proven_word(item[field].as_str().unwrap_or("")) {
            out.push(Finding::new(
                "proof-first",
                path,
                format!("item[{idx}].{field} contains forbidden word 'proven'"),
            ));
        }
    }
    check_feed_item_meta(item, idx, path, out);
}

/// Validate `marketing-feed.json` schema, item count, uniqueness, 64-hex receipts, and 6 CTA links.
/// Returns the parsed `items.len()` (0 on parse/schema failure) alongside findings.
pub fn check_marketing_feed(raw: &str, expected_count: usize) -> (usize, Vec<Finding>) {
    let mut out = Vec::new();
    check_public_links(raw, "marketing-feed.json", &mut out);
    let Ok(v) = serde_json::from_str::<serde_json::Value>(raw) else {
        out.push(Finding::new(
            "marketing-feed",
            "marketing-feed.json",
            "invalid JSON",
        ));
        return (0, out);
    };
    let Some(items) = v["items"].as_array() else {
        out.push(Finding::new(
            "marketing-feed",
            "marketing-feed.json",
            "missing items array",
        ));
        return (0, out);
    };
    if items.len() != expected_count {
        out.push(Finding::new(
            "marketing-feed",
            "marketing-feed.json",
            format!("expected {expected_count} items, found {}", items.len()),
        ));
    }
    let mut seen_slugs = BTreeSet::new();
    let mut seen_urls = BTreeSet::new();
    for (idx, item) in items.iter().enumerate() {
        check_feed_item(
            item,
            idx,
            "marketing-feed.json",
            &mut seen_slugs,
            &mut seen_urls,
            &mut out,
        );
    }
    (items.len(), out)
}

/// Validate `api/v1/catalog.json` schema, link allowlist, counts, and enriched items.
pub fn check_api_catalog(raw: &str, expected_count: usize) -> Vec<Finding> {
    let path = "api/v1/catalog.json";
    let mut out = Vec::new();
    check_public_links(raw, path, &mut out);
    if contains_proven_word(raw) {
        out.push(Finding::new(
            "proof-first",
            path,
            "catalog JSON contains forbidden word 'proven'",
        ));
    }
    let Ok(v) = serde_json::from_str::<serde_json::Value>(raw) else {
        out.push(Finding::new("api-v1", path, "invalid JSON"));
        return out;
    };
    if v["schema_version"].as_str() != Some("1.0") || v["api_version"].as_str() != Some("v1") {
        out.push(Finding::new("api-v1", path, "invalid schema/api version"));
    }
    let Some(items) = v["items"].as_array() else {
        out.push(Finding::new("api-v1", path, "missing items array"));
        return out;
    };
    if items.len() != expected_count || v["item_count"].as_u64() != Some(expected_count as u64) {
        out.push(Finding::new(
            "api-v1",
            path,
            format!("expected {expected_count} items, found {}", items.len()),
        ));
    }
    let embed_count = items
        .iter()
        .filter(|i| i["embed_capable"].as_bool() == Some(true))
        .count();
    if v["embed_capable_count"].as_u64() != Some(embed_count as u64) || embed_count == 0 {
        out.push(Finding::new(
            "api-v1",
            path,
            "embed_capable_count mismatch or zero",
        ));
    }
    let mut seen_slugs = BTreeSet::new();
    let mut seen_urls = BTreeSet::new();
    for (idx, item) in items.iter().enumerate() {
        check_feed_item(item, idx, path, &mut seen_slugs, &mut seen_urls, &mut out);
    }
    out
}

fn check_surface_entries(surfaces: &[serde_json::Value], path: &str, out: &mut Vec<Finding>) {
    if surfaces.len() < 4 {
        out.push(Finding::new(
            "api-v1",
            path,
            format!("expected >= 4 surfaces, found {}", surfaces.len()),
        ));
    }
    for (idx, s) in surfaces.iter().enumerate() {
        let ok = !s["id"].as_str().unwrap_or("").is_empty()
            && !s["transport"].as_str().unwrap_or("").is_empty()
            && !s["protocol"].as_str().unwrap_or("").is_empty();
        if !ok {
            out.push(Finding::new(
                "api-v1",
                path,
                format!("surfaces[{idx}] missing id/transport/protocol"),
            ));
        }
    }
}

/// Validate `api/v1/surfaces.json` schema, link allowlist, and surface descriptors.
pub fn check_api_surfaces(raw: &str) -> Vec<Finding> {
    let path = "api/v1/surfaces.json";
    let mut out = Vec::new();
    check_public_links(raw, path, &mut out);
    if contains_proven_word(raw) {
        out.push(Finding::new(
            "proof-first",
            path,
            "surfaces JSON contains forbidden word 'proven'",
        ));
    }
    let Ok(v) = serde_json::from_str::<serde_json::Value>(raw) else {
        out.push(Finding::new("api-v1", path, "invalid JSON"));
        return out;
    };
    if v["schema_version"].as_str() != Some("1.0") || v["api_version"].as_str() != Some("v1") {
        out.push(Finding::new("api-v1", path, "invalid schema/api version"));
    }
    let Some(surfaces) = v["surfaces"].as_array() else {
        out.push(Finding::new("api-v1", path, "missing surfaces array"));
        return out;
    };
    check_surface_entries(surfaces, path, &mut out);
    out
}

fn check_sim_index_asset_sha(
    built_dir: &Path,
    web_path: &str,
    expected_sha: &str,
    sim_id: &str,
    field: &str,
    out: &mut Vec<Finding>,
) -> Option<Vec<u8>> {
    let disk_path = built_dir.join(web_path.trim_start_matches('/'));
    let Ok(bytes) = fs::read(&disk_path) else {
        out.push(Finding::new(
            "sim-index",
            "api/v1/sim-index.json",
            format!("{sim_id}: {field} '{web_path}' missing on disk"),
        ));
        return None;
    };
    let actual = site_prerender::sim_index::sha256_hex_bytes(&bytes);
    if actual != expected_sha {
        out.push(Finding::new(
            "sim-index",
            "api/v1/sim-index.json",
            format!("{sim_id}: {field} sha256 mismatch (got {actual})"),
        ));
    }
    Some(bytes)
}

/// The poster must really be a 1200x630 PNG: read from its IHDR, not inferred from the suffix.
fn check_sim_index_poster_dimensions(sim_id: &str, bytes: &[u8], out: &mut Vec<Finding>) {
    let wanted = (OG_PNG_WIDTH, OG_PNG_HEIGHT);
    match png_dimensions(bytes) {
        Some(dims) if dims == wanted => {}
        Some((w, h)) => out.push(Finding::new(
            "sim-index",
            "api/v1/sim-index.json",
            format!(
                "{sim_id}: poster_image is {w}x{h}, contract requires {OG_PNG_WIDTH}x{OG_PNG_HEIGHT}"
            ),
        )),
        None => out.push(Finding::new(
            "sim-index",
            "api/v1/sim-index.json",
            format!("{sim_id}: poster_image is not a PNG with an IHDR header"),
        )),
    }
}

fn check_sim_index_entry(
    sim: &site_prerender::sim_index::SimIndexEntry,
    built_dir: &Path,
    out: &mut Vec<Finding>,
) {
    let path = "api/v1/sim-index.json";
    let html_path = built_dir.join(format!("simulations/{}/index.html", sim.id));
    if !html_path.is_file() {
        out.push(Finding::new(
            "sim-index",
            path,
            format!(
                "{}: built page simulations/{}/index.html missing",
                sim.id, sim.id
            ),
        ));
    }
    for (field, rel) in [
        ("boot_js", sim.boot_js.as_str()),
        ("web_js", sim.web_js.as_str()),
    ] {
        if !built_dir.join(rel.trim_start_matches('/')).is_file() {
            out.push(Finding::new(
                "sim-index",
                path,
                format!("{}: {field} '{rel}' missing on disk", sim.id),
            ));
        }
    }
    if let Some(poster) = check_sim_index_asset_sha(
        built_dir,
        &sim.poster_image,
        &sim.poster_sha256,
        &sim.id,
        "poster_image",
        out,
    ) {
        check_sim_index_poster_dimensions(&sim.id, &poster, out);
    }
    check_sim_index_asset_sha(
        built_dir,
        &sim.wasm_file,
        &sim.wasm_sha256,
        &sim.id,
        "wasm_file",
        out,
    );
}

/// The index must be the one built at the commit the gate runs at, and must carry the
/// committed retirement records verbatim.
fn check_sim_index_provenance(
    index: &site_prerender::sim_index::SimIndexV1,
    ledger: &site_prerender::sim_index::PublishedLedger,
    stamp: &site_prerender::stamp::BuildStamp,
    out: &mut Vec<Finding>,
) {
    let path = "api/v1/sim-index.json";
    if index.site_commit != stamp.commit() {
        out.push(Finding::new(
            "sim-index",
            path,
            format!(
                "site_commit {} is not the commit being gated {}",
                index.site_commit,
                stamp.commit()
            ),
        ));
    }
    if index.generated_at != stamp.time() {
        out.push(Finding::new(
            "sim-index",
            path,
            format!(
                "generated_at {} is not the committer time {} of the gated commit",
                index.generated_at,
                stamp.time()
            ),
        ));
    }
    if index.retired != ledger.retired {
        out.push(Finding::new(
            "sim-index",
            path,
            "retired[] differs from the committed content/sim-index/retired.toml",
        ));
    }
}

/// Validate `api/v1/sim-index.json` strictly (`deny_unknown_fields`), schema `1.0.0`,
/// simulation-page coverage, required fields, scenario and content digests, the no-silent-drop
/// ledger, the build stamp, and on-disk asset digests and poster dimensions.
pub fn check_sim_index(
    raw: &str,
    expected_sim_ids: &BTreeSet<String>,
    built_dir: &Path,
    ledger: &site_prerender::sim_index::PublishedLedger,
    stamp: &site_prerender::stamp::BuildStamp,
) -> Vec<Finding> {
    let path = "api/v1/sim-index.json";
    let mut out = Vec::new();
    check_public_links(raw, path, &mut out);
    if contains_proven_word(raw) {
        out.push(Finding::new(
            "proof-first",
            path,
            "sim-index JSON contains forbidden word 'proven'",
        ));
    }
    let index = match serde_json::from_str::<site_prerender::sim_index::SimIndexV1>(raw) {
        Ok(idx) => idx,
        Err(err) => {
            out.push(Finding::new(
                "sim-index",
                path,
                format!("invalid sim-index-v1 JSON: {err}"),
            ));
            return out;
        }
    };
    if let Err(err) =
        site_prerender::sim_index::validate_sim_index(&index, expected_sim_ids, &ledger.published)
    {
        out.push(Finding::new("sim-index", path, err));
    }
    check_sim_index_provenance(&index, ledger, stamp, &mut out);
    for sim in &index.simulations {
        check_sim_index_entry(sim, built_dir, &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catches_zero_js_a11y_share_svg_and_feed_violations() {
        let dir = Path::new("/nonexistent-built");
        let bad_html = "<!DOCTYPE html><html><head><script>alert(1)</script></head><body>\
            <h2 onclick=\"x()\">Skip</h2><h4>Jump</h4><summary><h2>Bad</h2></summary>\
            <p>This is proven.</p><img src=\"/x.svg\" alt=\"\"><select id=\"orphan\"></select>\
            <a href=\" javascript:void(0)\">bad</a><a href=\"data:text/html,hi\">bad2</a></body></html>";
        let f = check_html_page(bad_html, "bad.html", ScriptPolicy::Zero, true, dir);
        assert!(f.iter().any(|x| x.rule == "zero-js"));
        assert!(f.iter().any(|x| x.rule == "csp"));
        let weak_csp = "<!DOCTYPE html><html><head><meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'self'; script-src 'self' 'unsafe-inline'; object-src 'none'\"></head><body><h1>A</h1></body></html>";
        let f_wcsp = check_html_page(weak_csp, "weak.html", ScriptPolicy::Zero, false, dir);
        assert!(f_wcsp
            .iter()
            .any(|x| x.rule == "csp" && x.message.contains("weak or mismatched")));
        assert!(f.iter().any(|x| x.rule == "s-a11y"));
        assert!(f.iter().any(|x| x.rule == "share-template"));
        assert!(f.iter().any(|x| x.rule == "proof-first"));
        let skip_h = "<!DOCTYPE html><html><head></head><body><h1>A</h1><h3>B</h3></body></html>";
        assert!(
            !inspect_html_page(skip_h, "skip.html", ScriptPolicy::Zero, false, dir)
                .0
                .a11y_valid
        );
        let ok_h = "<!DOCTYPE html><html><head></head><body><h1>A</h1><h2>B</h2><p>Data provenance verified.</p></body></html>";
        let (ok_m, ok_f) = inspect_html_page(ok_h, "ok.html", ScriptPolicy::Zero, false, dir);
        assert!(ok_m.a11y_valid);
        assert_eq!(ok_m.proven_literal_count, 0);
        assert!(!ok_f.iter().any(|x| x.rule == "proof-first"));

        let bad_sim = "<!DOCTYPE html><html><head></head><body><h1>Hi</h1>\
            <footer class=\"share-brand\" data-share-template=\"v1\"></footer></body></html>";
        let f2 = check_html_page(bad_sim, "sim.html", ScriptPolicy::Pack("sim"), true, dir);
        assert!(f2.iter().any(|x| x.rule == "zero-js"));
        assert!(f2.iter().any(|x| x.rule == "live-sim"));
        assert!(f2.iter().any(|x| x.rule == "share-template"));

        let missing_disk = "<!DOCTYPE html><html><head>\
            <script type=\"module\" src=\"/demos/demos_boot.0123456789abcdef.js\"></script>\
            </head><body><h1>Hi</h1></body></html>";
        let f3 = check_html_page(
            missing_disk,
            "demo.html",
            ScriptPolicy::Pack("demos"),
            false,
            dir,
        );
        assert!(f3.iter().any(|x| x.message.contains("does not exist")));

        let bad_script = "<!DOCTYPE html><html><head><script src=\"/evil.js\">x</script></head>\
            <body><h1>Hi</h1></body></html>";
        let f4 = check_html_page(
            bad_script,
            "demo.html",
            ScriptPolicy::Pack("demos"),
            false,
            dir,
        );
        assert!(f4.iter().any(|x| x.rule == "zero-js"));

        let bad_apr = "<!DOCTYPE html><html><head></head><body><h1>Hi</h1></body></html>";
        let f5 = check_html_page(bad_apr, "m.html", ScriptPolicy::Pack("apr_rt"), false, dir);
        assert!(f5.iter().any(|x| x.rule == "live-apr"));
        assert!(f5.iter().any(|x| x.message.contains(".decision-card")));
        assert!(f5.iter().any(|x| x.message.contains(".estimator-diagram")));
        assert!(f5
            .iter()
            .any(|x| x.message.contains("[data-apr-inspector]")));
        assert!(f5.iter().any(|x| x.message.contains("a[download]")));
        assert!(f5.iter().any(|x| x.message.contains("label[for]")));
        let f_bashrs = check_html_page(bad_apr, "b.html", ScriptPolicy::Pack("bashrs"), false, dir);
        assert!(f_bashrs.iter().any(|x| x.rule == "live-bashrs"));
        let f_bio = check_html_page(bad_apr, "bio.html", ScriptPolicy::Pack("bio"), false, dir);
        assert!(f_bio.iter().any(|x| x.message.contains("Educational")));
        assert!(f_bio
            .iter()
            .any(|x| x.message.contains("data-sim-scenario")));
        let f_tierb = check_html_page(
            bad_apr,
            "simulations/ligand-docking-3d/index.html",
            ScriptPolicy::Pack("tierb"),
            false,
            dir,
        );
        assert!(f_tierb.iter().any(|x| x.message.contains("Educational")));
        assert!(f_tierb
            .iter()
            .any(|x| x.message.contains("data-sim-scenario")));
        let f_math = check_html_page(bad_apr, "math.html", ScriptPolicy::Pack("math"), false, dir);
        assert!(f_math
            .iter()
            .any(|x| x.message.contains("data-sim-step-mode")));
        assert!(f_math.iter().any(|x| x.message.contains("<math>")));
        assert!(f_math.iter().any(|x| x.message.contains(".proof-tree")));
        let f_math2 = check_html_page(
            bad_apr,
            "math2.html",
            ScriptPolicy::Pack("math2"),
            false,
            dir,
        );
        assert!(f_math2
            .iter()
            .any(|x| x.message.contains("data-sim-scenario")));
        let bad_games = "<!DOCTYPE html><html><head></head><body><h1>Hi</h1>\
            <canvas data-games-mounted=\"1\" tabindex=\"-1\"></canvas>\
            <span data-sim-invariant>≤</span></body></html>";
        for policy in [
            ScriptPolicy::Pack("games2d"),
            ScriptPolicy::Pack("games3d"),
            ScriptPolicy::Pack("dracula3d"),
            ScriptPolicy::Pack("arcade-pack-01"),
        ] {
            let f_g = check_html_page(bad_games, "game.html", policy, false, dir);
            assert!(f_g
                .iter()
                .any(|x| x.message.contains("section#sim [data-sim-root]")));
            assert!(f_g.iter().any(|x| x.message.contains("tabindex=\"0\"")));
            assert!(f_g.iter().any(|x| x.message.contains(".kbd-legend")));
            assert!(f_g.iter().any(|x| x.message.contains("<math>")));
            assert!(f_g.iter().any(|x| x.message.contains("data-games-mounted")));
            assert!(f_g.iter().any(|x| x.message.contains("ASCII-only")));
        }

        let missing_blob = "<!DOCTYPE html><html><head></head><body><h1>Hi</h1>\
            <canvas data-apr-model=\"x\" data-apr-url=\"/apr/missing.apr\" data-apr-sha256=\"0\"></canvas>\
            <div data-apr-poster></div><span data-apr-status></span>\
            <span data-apr-metric></span><button data-apr-reset></button></body></html>";
        let f6 = check_html_page(
            missing_blob,
            "m.html",
            ScriptPolicy::Pack("apr_rt"),
            false,
            dir,
        );
        assert!(f6.iter().any(|x| x.message.contains("missing .apr blob")));

        let tmp = std::env::temp_dir().join(format!("ipaiml-apr-chk-{}", std::process::id()));
        let _ = fs::create_dir_all(tmp.join("apr"));
        let _ = fs::create_dir_all(tmp.join("arcade-pack-01"));
        fs::write(tmp.join("apr/bad.apr"), b"bytes").unwrap();
        let mut fake_png = Vec::with_capacity(24);
        fake_png.extend_from_slice(PNG_SIGNATURE);
        fake_png.extend_from_slice(&13u32.to_be_bytes());
        fake_png.extend_from_slice(b"IHDR");
        fake_png.extend_from_slice(&OG_PNG_WIDTH.to_be_bytes());
        fake_png.extend_from_slice(&OG_PNG_HEIGHT.to_be_bytes());
        fs::write(tmp.join("apr/og.png"), &fake_png).unwrap();
        fs::write(
            tmp.join("arcade-pack-01/arcade_pack_01_boot.0123456789abcdef.js"),
            b"export default 0;",
        )
        .unwrap();
        let bad_sha = "<!DOCTYPE html><html><head></head><body><h1>Hi</h1>\
            <canvas data-apr-model=\"x\" data-apr-url=\"/apr/bad.apr\" data-apr-sha256=\"0\"></canvas>\
            <div data-apr-poster></div><span data-apr-status>≤</span>\
            <span data-apr-metric>µs</span><button data-apr-reset></button></body></html>";
        let f7 = check_html_page(bad_sha, "m.html", ScriptPolicy::Pack("apr_rt"), false, &tmp);
        assert!(f7.iter().any(|x| x.message.contains("mismatch")));
        assert!(f7.iter().any(|x| x.message.contains("ASCII-only")));

        // Live sim DOM checks [data-apr-url][data-apr-sha256] and apr-editor rules
        let valid_bytes = b"bytes";
        let valid_sha: String = Sha256::digest(valid_bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let valid_editor_html = format!(
            "<!DOCTYPE html><html><head>\
             <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; img-src 'self' data: blob:; object-src 'none'; base-uri 'none'\">\
             <link rel=\"canonical\" href=\"https://interactive.paiml.com/games/pac-maze-2d/\">\
             <meta property=\"og:site_name\" content=\"interactive.paiml.com\">\
             <meta property=\"og:type\" content=\"article\">\
             <meta property=\"og:title\" content=\"Game\">\
             <meta property=\"og:description\" content=\"Live editor\">\
             <meta property=\"og:url\" content=\"https://interactive.paiml.com/games/pac-maze-2d/\">\
             <meta property=\"og:image\" content=\"/apr/og.png\">\
             <meta property=\"og:image:width\" content=\"1200\">\
             <meta property=\"og:image:height\" content=\"630\">\
             <meta property=\"og:image:alt\" content=\"Game\">\
             <meta name=\"twitter:card\" content=\"summary_large_image\">\
             <script type=\"module\" src=\"/arcade-pack-01/arcade_pack_01_boot.0123456789abcdef.js\"></script>\
             </head><body><h1>Game</h1><section id=\"sim\"><h2>Stage</h2>\
             <div class=\"sim-stage-wrap\" data-sim-root tabindex=\"0\" role=\"region\" aria-label=\"Stage\">\
             <canvas data-sim-canvas data-sim-preset=\"pac\" data-apr-url=\"/apr/bad.apr\" data-apr-sha256=\"{valid_sha}\" tabindex=\"0\" role=\"img\"></canvas>\
             <div data-sim-poster></div>\
             <div class=\"sim-controls\"><button data-sim-toggle></button><button data-sim-reset></button><button data-sim-scenario></button><button type=\"button\" data-sim-fullscreen aria-pressed=\"false\">Fullscreen</button></div>\
             <div class=\"touch-pad\" data-touch-pad role=\"group\" aria-label=\"Touch\"><button type=\"button\" data-touch-key=\"ArrowUp\">^</button><button type=\"button\" data-touch-key=\"ArrowLeft\">L</button><button type=\"button\" data-touch-key=\"ArrowDown\">D</button><button type=\"button\" data-touch-key=\"ArrowRight\">R</button><button type=\"button\" data-touch-key=\"Space\">F</button></div>\
             <span data-sim-steps>0</span><span data-sim-invariant>OK: valid</span><span data-sim-metric>score=0</span>\
             <div class=\"kbd-legend\"><kbd>Space</kbd></div>\
             <details class=\"apr-editor\" data-apr-editor><summary>Edit Spec</summary>\
             <label for=\"spec-ed\">Spec</label><textarea id=\"spec-ed\" data-apr-spec></textarea>\
             <button type=\"button\" data-apr-fix>Fix .apr Policy &amp; Contract</button>\
             <label for=\"share-ed\">Share URL</label><input id=\"share-ed\" type=\"text\" readonly data-apr-share-url>\
             </details></div><math><mi>x</mi></math></section>\
             <footer class=\"share-brand\" data-share-template=\"v1\">\
             <img src=\"/img/paiml-logo.svg\" alt=\"PAIML\">\
             <a href=\"https://github.com/paiml/aprender\">a</a>\
             <a href=\"https://noahgift.com/#newsletter\">n</a>\
             <a href=\"https://noahgift.com/courses/\">c</a>\
             <a href=\"https://interactive.paiml.com/\">i</a>\
             <a href=\"https://noahgift.com/\">g</a>\
             <a href=\"https://paiml.com/\">p</a></footer></body></html>"
        );
        let f_ok = check_html_page(
            &valid_editor_html,
            "games/pac-maze-2d/index.html",
            ScriptPolicy::Pack("arcade-pack-01"),
            false,
            &tmp,
        );
        assert!(f_ok.is_empty(), "unexpected editor findings: {f_ok:?}");

        let falsified_editor_html = valid_editor_html.replace("OK: valid", "FALSIFIED: contract");
        let f_fal = check_html_page(
            &falsified_editor_html,
            "games/pac-maze-2d/index.html",
            ScriptPolicy::Pack("arcade-pack-01"),
            false,
            &tmp,
        );
        assert!(f_fal.is_empty(), "unexpected FALSIFIED findings: {f_fal:?}");

        let ok_exact_html = valid_editor_html.replace("OK: valid", "OK");
        let f_ok_exact = check_html_page(
            &ok_exact_html,
            "games/pac-maze-2d/index.html",
            ScriptPolicy::Pack("arcade-pack-01"),
            false,
            &tmp,
        );
        assert!(
            f_ok_exact.is_empty(),
            "unexpected OK findings: {f_ok_exact:?}"
        );

        let bad_editor_html = "<!DOCTYPE html><html><head></head><body><h1>Hi</h1>\
            <div data-sim-root><canvas data-sim-canvas data-sim-preset=\"x\" data-apr-url=\"/apr/bad.apr\"></canvas>\
            <div data-sim-poster></div><div data-apr-editor><button type=\"button\" data-apr-fix>  </button></div>\
            <span data-sim-invariant>OKAY</span></div></body></html>";
        let f_ed = check_html_page(
            bad_editor_html,
            "sim-bad.html",
            ScriptPolicy::Pack("sim-pack-01"),
            false,
            &tmp,
        );
        assert!(f_ed.iter().any(|x| x.message.contains("sha256")));
        assert!(f_ed
            .iter()
            .any(|x| x.message.contains("apr-editor must be")));
        assert!(f_ed
            .iter()
            .any(|x| x.message.contains("textarea[data-apr-spec]")));
        assert!(f_ed.iter().any(|x| x
            .message
            .contains("input[type=\"text\"][readonly][data-apr-share-url]")));
        assert!(f_ed
            .iter()
            .any(|x| x.message.contains("missing non-empty label")));
        assert!(f_ed
            .iter()
            .any(|x| x.message.contains("OK:/FALSIFIED: telemetry")));
        assert!(f_ed.iter().any(|x| x
            .message
            .contains("pack page missing button[data-sim-fullscreen]")));

        let bad_arcade_html = "<!DOCTYPE html><html><head></head><body><h1>Hi</h1>\
            <section id=\"sim\"><div data-sim-root tabindex=\"0\" role=\"region\" aria-label=\"x\">\
            <canvas data-sim-canvas data-sim-preset=\"x\" role=\"img\"></canvas>\
            <div data-sim-poster></div><div class=\"kbd-legend\"><kbd>W</kbd></div>\
            </div></section><math></math></body></html>";
        let f_arc = check_html_page(
            bad_arcade_html,
            "arc-bad.html",
            ScriptPolicy::Pack("arcade-pack-01"),
            false,
            &tmp,
        );
        assert!(f_arc
            .iter()
            .any(|x| x.message.contains("[data-touch-pad] [data-touch-key]")));

        let bad_sim_touch = "<!DOCTYPE html><html><head></head><body><h1>Hi</h1>\
            <div class=\"sim-stage-wrap\" data-sim-root><canvas data-sim-canvas data-sim-preset=\"x\"></canvas>\
            <div data-sim-poster></div><button data-sim-fullscreen>FS</button><div data-touch-pad></div></div></body></html>";
        let f_st = check_html_page(
            bad_sim_touch,
            "sim-touch.html",
            ScriptPolicy::Pack("sim-pack-01"),
            false,
            &tmp,
        );
        assert!(f_st
            .iter()
            .any(|x| x.message.contains("must not render [data-touch-pad]")));

        assert!(check_mobile_game_css(
            ".touch-pad button { min-width: 48px; min-height: 48px; touch-action: none; } .sim-stage-wrap:fullscreen .sim-stage-wrap.is-fullscreen @media (prefers-reduced-motion: reduce) {}",
            "site.css"
        ).is_empty());
        assert_eq!(check_mobile_game_css("", "site.css").len(), 7);

        let bare_editor_html = "<!DOCTYPE html><html><head></head><body><h1>Hi</h1>\
            <div data-sim-root><canvas data-sim-canvas data-sim-preset=\"x\"></canvas>\
            <div data-sim-poster></div><details class=\"apr-editor\" data-apr-editor><summary>  </summary></details></div></body></html>";
        let f_bare = check_html_page(
            bare_editor_html,
            "sim-bare.html",
            ScriptPolicy::Pack("sim"),
            false,
            &tmp,
        );
        assert!(f_bare
            .iter()
            .any(|x| x.message.contains("apr-editor must be")));
        assert!(f_bare
            .iter()
            .any(|x| x.message.contains("button[type=\"button\"][data-apr-fix]")));
        assert!(f_bare
            .iter()
            .any(|x| x.message.contains("OK:/FALSIFIED: telemetry")));

        let bad_gs = "<!DOCTYPE html><html><head></head><body><h1>Hi</h1>\
            <div data-studio-mounted=\"1\"><select data-studio-brain>\
            <option value=\"x\" data-apr-url=\"/apr/bad.apr\" data-sha256=\"0\">x</option>\
            </select></div></body></html>";
        let f8 = check_html_page(
            bad_gs,
            "gs.html",
            ScriptPolicy::Pack("gamestudio"),
            false,
            &tmp,
        );
        assert!(f8.iter().any(|x| x.message.contains("data-studio-mounted")));
        assert!(f8.iter().any(|x| x.message.contains("mismatch")));
        let f9 = check_html_page(
            bad_apr,
            "gs2.html",
            ScriptPolicy::Pack("gamestudio"),
            false,
            &tmp,
        );
        assert!(f9.iter().any(|x| x.message.contains("brain options")));
        let _ = fs::remove_dir_all(&tmp);

        let allowed: BTreeSet<String> = ["#0a0a0a".into()].into_iter().collect();
        let big_svg = format!(
            "<svg onload=\"x()\"><script>{}</script><animate/><rect fill=\"#ffffff\"/></svg>",
            "a".repeat(4100)
        );
        let fs = check_svg_poster(&big_svg, "p.svg", &allowed);
        assert!(fs.iter().any(|x| x.rule == "tokens"));
        assert!(fs.iter().any(|x| x.rule == "svg-budget"));
        assert!(fs.iter().any(|x| x.rule == "svg-active"));
        assert!(gz_len(b"hello world") > 0);

        let (n0, f0) = check_marketing_feed("{bad", 1);
        assert_eq!(n0, 0);
        assert!(!f0.is_empty());
        let (n1, f1) = check_marketing_feed("{}", 1);
        assert_eq!(n1, 0);
        assert!(!f1.is_empty());
        let bad_feed = r#"{"items":[{"slug":"a","url":"https://x/a","title":"proven","receipt_sha256":"short","cta_links":{}},{"slug":"a","url":"https://x/a","title":"ok","receipt_sha256":"short","cta_links":{}}]}"#;
        let (n2, mf) = check_marketing_feed(bad_feed, 3);
        assert_eq!(n2, 2);
        assert!(mf.iter().any(|x| x.rule == "marketing-feed"));
        assert!(mf.iter().any(|x| x.rule == "proof-first"));

        let bad_og = "<!DOCTYPE html><html><head><link rel=\"canonical\" href=\"https://interactive.paiml.com/a/\"><meta property=\"og:url\" content=\"https://interactive.paiml.com/b/\"><meta property=\"og:image\" content=\"https://interactive.paiml.com/missing.svg\"></head><body><h1>Hi</h1></body></html>";
        let f_og = check_html_page(bad_og, "og.html", ScriptPolicy::Zero, false, dir);
        assert!(f_og
            .iter()
            .any(|x| x.rule == "og-integrity" && x.message.contains("must be a .png raster")));

        let bad_og_rel = "<!DOCTYPE html><html><head><link rel=\"canonical\" href=\"https://interactive.paiml.com/a/\"><meta property=\"og:url\" content=\"https://interactive.paiml.com/a/\"><meta property=\"og:image\" content=\"/also-missing.png\"></head><body><h1>Hi</h1></body></html>";
        let f_og_rel = check_html_page(bad_og_rel, "og2.html", ScriptPolicy::Zero, false, dir);
        assert!(f_og_rel
            .iter()
            .any(|x| x.rule == "og-integrity" && x.message.contains("also-missing.png")));
    }

    #[test]
    fn catches_mobile_touch_and_fullscreen_violations() {
        let dir = Path::new(".");
        let bad_games = "<!DOCTYPE html><html><head></head><body><h1>Hi</h1></body></html>";
        for policy in [
            ScriptPolicy::Pack("games2d"),
            ScriptPolicy::Pack("games3d"),
            ScriptPolicy::Pack("dracula3d"),
        ] {
            let f_g = check_html_page(bad_games, "game.html", policy, false, dir);
            assert!(f_g
                .iter()
                .any(|x| x.message.contains("data-sim-fullscreen")));
            assert!(f_g.iter().any(|x| x.message.contains("data-touch-pad")));
            assert!(f_g.iter().any(|x| x.message.contains("ArrowLeft")));
            assert!(f_g.iter().any(|x| x.message.contains("Space")));
        }
        assert_eq!(check_mobile_game_css("", "site.css").len(), 7);
        assert_eq!(check_mobile_game_css("\\", "site.css").len(), 8);
        let bad_term = "<!DOCTYPE html><html><body><h1>T</h1><div data-sim-root data-term-tape-url=\"/missing.termtape\" data-termsim-mounted=\"1\"></div></body></html>";
        let f_term = check_html_page(
            bad_term,
            "term.html",
            ScriptPolicy::Pack("termsim"),
            false,
            dir,
        );
        assert!(f_term
            .iter()
            .any(|x| x.message.contains("data-termsim-mounted")));
        assert!(f_term
            .iter()
            .any(|x| x.message.contains("missing or invalid .termtape")));
        let bad_maps = check_html_page(
            bad_games,
            "maps.html",
            ScriptPolicy::Pack("maps"),
            false,
            dir,
        );
        assert!(bad_maps
            .iter()
            .any(|x| x.rule == "live-maps" && x.message.contains("data-maps-atlas")));
        assert!(bad_maps
            .iter()
            .any(|x| x.rule == "live-maps" && x.message.contains("Content-Security-Policy")));
        assert!(bad_maps
            .iter()
            .any(|x| x.rule == "live-maps" && x.message.contains("0.35x")));
    }

    #[test]
    fn enforces_cheatsheet_board_and_forbids_poster_fallback() {
        let bad = "<!DOCTYPE html><html><body><main><img class=\"poster-img\" src=\"/posters/cheatsheets/x.svg\" alt=\"x\"></main></body></html>";
        let f = check_cheatsheet_detail(bad, "cheatsheets/x/index.html");
        assert_eq!(f.len(), 4);
        assert!(f.iter().all(|x| x.rule == "cheatsheet-board"));

        let panel = "<section class=\"sheet-panel\"><dl class=\"sheet-rows\">\
            <div class=\"sheet-row\"><dt><code>a</code></dt><dd>b</dd></div>\
            <div class=\"sheet-row\"><dt><code>c</code></dt><dd>d</dd></div>\
            <div class=\"sheet-row\"><dt><code>e</code></dt><dd>f</dd></div>\
            </dl></section>";
        let good = format!(
            "<!DOCTYPE html><html><body><main><div data-cheatsheet-board>{}{}{}{}</div></main></body></html>",
            panel, panel, panel, panel
        );
        assert!(check_cheatsheet_detail(&good, "cheatsheets/ok/index.html").is_empty());
    }

    #[test]
    fn enforces_notebooks_dom_and_csp() {
        let doc = Html::parse_document("<!DOCTYPE html><html><body></body></html>");
        let mut out = Vec::new();
        check_notebooks_dom(&doc, "notebooks/bad/index.html", "<html></html>", &mut out);
        assert!(out
            .iter()
            .any(|f| f.rule == "live-notebooks" && f.message.contains("NOTEBOOKS_CSP")));
        assert!(out.len() >= 16);
    }

    #[test]
    fn enforces_mp4_export_support_pack_script_policy() {
        let tmp = std::env::temp_dir().join(format!("ipaiml-mp4-chk-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("math2")).unwrap();
        fs::create_dir_all(tmp.join("mp4-export")).unwrap();
        fs::create_dir_all(tmp.join("bashrs")).unwrap();
        fs::write(tmp.join("math2/math2_boot.0123456789abcdef.js"), "x").unwrap();
        fs::write(
            tmp.join("mp4-export/mp4_export_boot.0123456789abcdef.js"),
            "x",
        )
        .unwrap();
        fs::write(tmp.join("bashrs/bashrs_boot.0123456789abcdef.js"), "x").unwrap();

        let two_scripts_no_bar = "<!DOCTYPE html><html><head>\
            <script type=\"module\" src=\"/math2/math2_boot.0123456789abcdef.js\"></script>\
            <script type=\"module\" src=\"/mp4-export/mp4_export_boot.0123456789abcdef.js\"></script>\
            </head><body><h1>M</h1></body></html>";
        let f_no_bar = check_html_page(
            two_scripts_no_bar,
            "math/x/index.html",
            ScriptPolicy::Pack("math2"),
            false,
            &tmp,
        );
        assert!(f_no_bar
            .iter()
            .any(|f| f.message.contains("data-mp4-export-bar")));

        let bashrs_two = "<!DOCTYPE html><html><head>\
            <script type=\"module\" src=\"/bashrs/bashrs_boot.0123456789abcdef.js\"></script>\
            <script type=\"module\" src=\"/mp4-export/mp4_export_boot.0123456789abcdef.js\"></script>\
            </head><body><h1>B</h1></body></html>";
        let f_bashrs = check_html_page(
            bashrs_two,
            "solutions/bashrs-strict-ci-gate/index.html",
            ScriptPolicy::Pack("bashrs"),
            false,
            &tmp,
        );
        assert!(f_bashrs
            .iter()
            .any(|f| f.rule == "zero-js" && f.message.contains("found 2")));
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn enforces_api_v1_catalog_surfaces_and_link_allowlist() {
        let stray = "https://github.com/paiml/aprender-other";
        let (_, f_stray) = check_marketing_feed(&format!("{{\"items\":[\"{stray}\"]}}"), 1);
        assert!(f_stray.iter().any(|x| x.rule == "public-links"));
        let (_, f_known) = check_marketing_feed(
            r#"{"items":["https://github.com/paiml/aprender","https://x.com/intent/tweet?u=1"]}"#,
            2,
        );
        assert!(!f_known.iter().any(|x| x.rule == "public-links"));

        let f_bad_cat = check_api_catalog("{bad", 1);
        assert!(f_bad_cat.iter().any(|x| x.rule == "api-v1"));
        let f_no_items = check_api_catalog(
            r#"{"schema_version":"0","api_version":"v0","note":"http://paiml.com/ proven"}"#,
            1,
        );
        assert!(f_no_items.iter().any(|x| x.rule == "public-links"));
        assert!(f_no_items.iter().any(|x| x.rule == "proof-first"));
        assert!(f_no_items.iter().any(|x| x.message.contains("schema/api")));
        assert!(f_no_items
            .iter()
            .any(|x| x.message.contains("missing items")));

        let bad_item_cat = r#"{"schema_version":"1.0","api_version":"v1","item_count":0,"embed_capable_count":0,"items":[{"slug":"s","url":"u","receipt_sha256":"short","cta_links":{}}]}"#;
        let f_item = check_api_catalog(bad_item_cat, 2);
        assert!(f_item
            .iter()
            .any(|x| x.message.contains("embed_capable_count")));
        assert!(f_item
            .iter()
            .any(|x| x.message.contains("boolean embed_capable")));
        assert!(f_item.iter().any(|x| x.message.contains("non-empty pack")));

        let f_bad_surf = check_api_surfaces("{bad");
        assert!(f_bad_surf.iter().any(|x| x.rule == "api-v1"));
        let f_no_surf = check_api_surfaces(
            r#"{"schema_version":"0","api_version":"v0","note":"https://example.com/ proven"}"#,
        );
        assert!(f_no_surf.iter().any(|x| x.rule == "public-links"));
        assert!(f_no_surf.iter().any(|x| x.rule == "proof-first"));
        assert!(f_no_surf
            .iter()
            .any(|x| x.message.contains("missing surfaces")));
        let f_short_surf = check_api_surfaces(
            r#"{"schema_version":"1.0","api_version":"v1","surfaces":[{"id":"","transport":"","protocol":""}]}"#,
        );
        assert!(f_short_surf.iter().any(|x| x.message.contains(">= 4")));
        assert!(f_short_surf
            .iter()
            .any(|x| x.message.contains("id/transport/protocol")));
    }

    #[test]
    fn redirect_pages_must_match_their_rows() {
        let dir = std::env::temp_dir().join(format!("ipaiml-redirect-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("games/frogger")).unwrap();
        fs::write(dir.join("games/frogger/index.html"), "real").unwrap();
        let o = "https://interactive.paiml.com/";
        let r = |from: &str, to: &str| Redirect { from: from.into(), to: to.into() };
        assert!(check_redirects(&[], o, &dir).is_empty());
        let missing = check_redirects(&[r("/old/", "/nowhere/")], o, &dir);
        assert!(missing[0].message.contains("not a built page"));
        fs::create_dir_all(dir.join("old")).unwrap();
        fs::write(dir.join("old/index.html"), "stale").unwrap();
        let stale = check_redirects(&[r("/old/", "/games/frogger/")], o, &dir);
        assert!(stale[0].message.contains("stale build"));
        fs::write(dir.join("old/index.html"), redirects::render_page(o, "/games/frogger/")).unwrap();
        assert!(check_redirects(&[r("/old/", "/games/frogger/")], o, &dir).is_empty());
        let chain = check_redirects(&[r("/a/", "/old/"), r("/old/", "/games/frogger/")], o, &dir);
        assert!(chain.iter().any(|f| f.message.contains("chain or loop")));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn embed_capable_must_match_the_built_canvas() {
        let dir = std::env::temp_dir().join(format!("ipaiml-embed-{}", std::process::id()));
        fs::create_dir_all(dir.join("a")).unwrap();
        fs::write(dir.join("a/index.html"), "<canvas></canvas>").unwrap();
        let items = |flag: bool, rel: &str| {
            format!(
                "{{\"items\":[{{\"url\":\"https://interactive.paiml.com/{rel}\",\"embed_capable\":{flag}}}]}}"
            )
        };
        let run = |raw: &str| check_embed_capable(raw, "api/v1/catalog.json", &dir);
        assert!(run(&items(true, "a/")).is_empty());
        assert!(run(&items(false, "a/"))[0].message.contains("disagrees"));
        assert!(run(&items(true, "b/"))[0].message.contains("no built page"));
        assert!(run("{bad")[0].message.contains("invalid JSON"));
        let _ = fs::remove_dir_all(&dir);
    }

    fn make_png_header(width: u32, height: u32, extra_bytes: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(24 + extra_bytes);
        out.extend_from_slice(PNG_SIGNATURE);
        out.extend_from_slice(&13u32.to_be_bytes());
        out.extend_from_slice(b"IHDR");
        out.extend_from_slice(&width.to_be_bytes());
        out.extend_from_slice(&height.to_be_bytes());
        out.resize(24 + extra_bytes, 0);
        out
    }

    #[test]
    fn enforces_og_twitter_cards_png_dimensions_and_home_product_count() {
        let dir = std::env::temp_dir().join(format!("ipaiml-og-png-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("posters")).unwrap();
        fs::write(
            dir.join("posters/ok.png"),
            make_png_header(OG_PNG_WIDTH, OG_PNG_HEIGHT, 16),
        )
        .unwrap();
        fs::write(
            dir.join("posters/bad-sig.png"),
            b"not a png at all 12345678",
        )
        .unwrap();
        fs::write(
            dir.join("posters/wrong-dim.png"),
            make_png_header(640, 360, 16),
        )
        .unwrap();
        fs::write(
            dir.join("posters/huge.png"),
            make_png_header(OG_PNG_WIDTH, OG_PNG_HEIGHT, MAX_OG_PNG_BYTES),
        )
        .unwrap();

        let page_with_og = |og_type: &str,
                            og_img: &str,
                            card: &str,
                            w: &str,
                            h: &str,
                            alt: &str| {
            format!(
                "<!DOCTYPE html><html><head>\
                 <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'self'; script-src 'none'; style-src 'self'; img-src 'self' data:; object-src 'none'; base-uri 'none'\">\
                 <link rel=\"canonical\" href=\"https://interactive.paiml.com/models/\">\
                 <meta property=\"og:site_name\" content=\"interactive.paiml.com\">\
                 <meta property=\"og:type\" content=\"{og_type}\">\
                 <meta property=\"og:title\" content=\"Models\">\
                 <meta property=\"og:description\" content=\"Models index\">\
                 <meta property=\"og:url\" content=\"https://interactive.paiml.com/models/\">\
                 <meta property=\"og:image\" content=\"{og_img}\">\
                 <meta property=\"og:image:width\" content=\"{w}\">\
                 <meta property=\"og:image:height\" content=\"{h}\">\
                 <meta property=\"og:image:alt\" content=\"{alt}\">\
                 <meta name=\"twitter:card\" content=\"{card}\">\
                 </head><body><h1>Models</h1></body></html>"
            )
        };

        let ok = check_html_page(
            &page_with_og(
                "website",
                "https://interactive.paiml.com/posters/ok.png",
                "summary_large_image",
                "1200",
                "630",
                "Models",
            ),
            "models/index.html",
            ScriptPolicy::Zero,
            false,
            &dir,
        );
        assert!(!ok.iter().any(|f| f.rule == "og-integrity"));

        let svg_fail = check_html_page(
            &page_with_og(
                "website",
                "https://interactive.paiml.com/posters/ok.svg",
                "summary_large_image",
                "1200",
                "630",
                "Models",
            ),
            "models/index.html",
            ScriptPolicy::Zero,
            false,
            &dir,
        );
        assert!(svg_fail
            .iter()
            .any(|f| f.rule == "og-integrity" && f.message.contains("must be a .png")));

        let bad_sig = check_html_page(
            &page_with_og(
                "website",
                "https://interactive.paiml.com/posters/bad-sig.png",
                "summary_large_image",
                "1200",
                "630",
                "Models",
            ),
            "models/index.html",
            ScriptPolicy::Zero,
            false,
            &dir,
        );
        assert!(bad_sig
            .iter()
            .any(|f| f.rule == "og-integrity" && f.message.contains("valid PNG")));

        let wrong_dim = check_html_page(
            &page_with_og(
                "website",
                "https://interactive.paiml.com/posters/wrong-dim.png",
                "summary_large_image",
                "1200",
                "630",
                "Models",
            ),
            "models/index.html",
            ScriptPolicy::Zero,
            false,
            &dir,
        );
        assert!(wrong_dim
            .iter()
            .any(|f| f.rule == "og-integrity" && f.message.contains("640x360")));

        let huge = check_html_page(
            &page_with_og(
                "website",
                "https://interactive.paiml.com/posters/huge.png",
                "summary_large_image",
                "1200",
                "630",
                "Models",
            ),
            "models/index.html",
            ScriptPolicy::Zero,
            false,
            &dir,
        );
        assert!(huge
            .iter()
            .any(|f| f.rule == "og-integrity" && f.message.contains("outside 1..=")));

        let wrong_cards = check_html_page(
            &page_with_og(
                "website",
                "https://interactive.paiml.com/posters/ok.png",
                "summary",
                "640",
                "360",
                "",
            ),
            "models/ols-regression/index.html",
            ScriptPolicy::Zero,
            false,
            &dir,
        );
        assert!(wrong_cards
            .iter()
            .any(|f| f.message.contains("og:type='article'")));
        assert!(wrong_cards
            .iter()
            .any(|f| f.message.contains("twitter:card")));
        assert!(wrong_cards
            .iter()
            .any(|f| f.message.contains("og:image:width/height")));
        assert!(wrong_cards
            .iter()
            .any(|f| f.message.contains("missing og:image:alt")));

        let bad_xfo = "<!DOCTYPE html><html><head>\
            <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'self'; script-src 'none'; object-src 'none'\">\
            <meta http-equiv=\"X-Frame-Options\" content=\"DENY\">\
            </head><body><h1>X</h1></body></html>";
        let f_xfo = check_html_page(bad_xfo, "index.html", ScriptPolicy::Zero, false, &dir);
        assert!(f_xfo.iter().any(|f| f.rule == "csp"));

        // Home product count vs sitemap.xml falsifier tests (A-01).
        let sitemap = "<urlset>\
            <url><loc>https://interactive.paiml.com/</loc></url>\
            <url><loc>https://interactive.paiml.com/models/</loc></url>\
            <url><loc>https://interactive.paiml.com/models/ols-regression/</loc></url>\
            <url><loc>https://interactive.paiml.com/games/studio/</loc></url>\
            <url><loc>https://interactive.paiml.com/maps/us-economic-atlas/</loc></url>\
            </urlset>";
        let home_ok = "<!DOCTYPE html><html><head>\
            <meta name=\"description\" content=\"3 reproducible Sovereign AI Stack artifacts: test\">\
            </head><body><section id=\"hero\"><p class=\"lede\">3 reproducible Sovereign AI Stack artifacts: test</p></section></body></html>";
        assert!(check_home_product_count(home_ok, sitemap).is_empty());

        let home_off_by_two = home_ok.replace("3 reproducible", "1 reproducible");
        let f_off = check_home_product_count(&home_off_by_two, sitemap);
        assert_eq!(f_off.len(), 2);
        assert!(f_off.iter().all(|f| f.rule == "home-count"));

        let f_vacuous = check_home_product_count(home_ok, "<urlset></urlset>");
        assert_eq!(f_vacuous.len(), 1);
        assert!(f_vacuous[0].message.contains("0 product URLs"));

        let _ = fs::remove_dir_all(&dir);
    }

    const SIM_COMMIT: &str = "1111111111111111111111111111111111111111";
    const SIM_TIME: &str = "2026-12-09T10:11:12-05:00";

    /// A one-simulation built tree plus the index that matches it, for `check_sim_index` tests.
    fn sim_index_fixture(
        tag: &str,
        poster: &[u8],
    ) -> (
        std::path::PathBuf,
        site_prerender::sim_index::SimIndexV1,
        site_prerender::sim_index::PublishedLedger,
        site_prerender::stamp::BuildStamp,
    ) {
        use site_prerender::sim_index::{
            compute_content_digest, compute_scenario_hash, compute_sim_fingerprint,
            sha256_hex_bytes, PublishedLedger, SimBeat, SimIndexEntry, SimIndexV1, SimScenario,
            FINGERPRINT_SOURCE_LEGACY,
        };
        let dir = std::env::temp_dir().join(format!("ipaiml-simidx-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("simulations/orb-demo")).unwrap();
        fs::create_dir_all(dir.join("posters/simulations")).unwrap();
        fs::create_dir_all(dir.join("sim")).unwrap();
        fs::write(dir.join("simulations/orb-demo/index.html"), "<html></html>").unwrap();
        let wasm_bytes = b"wasm-bin";
        fs::write(dir.join("posters/simulations/orb-demo.png"), poster).unwrap();
        fs::write(dir.join("sim/sim_boot.0123456789abcdef.js"), b"export {}").unwrap();
        fs::write(dir.join("sim/sim_web.0123456789abcdef.js"), b"export {}").unwrap();
        fs::write(dir.join("sim/sim_web_bg.0123456789abcdef.wasm"), wasm_bytes).unwrap();
        let wasm_sha256 = sha256_hex_bytes(wasm_bytes);

        let beats = vec![SimBeat {
            at_s: 0.0,
            label: "Init".into(),
            narration: "Orbit begins".into(),
        }];
        let scenarios = vec![SimScenario {
            id: "baseline".into(),
            title: "Baseline".into(),
            scenario_hash: compute_scenario_hash("baseline", "Baseline", 10.0, false, &beats),
            behavior_state_hash: wasm_sha256.clone(),
            duration_s: 10.0,
            silent: false,
            beats,
        }];
        let simulations = vec![SimIndexEntry {
            id: "orb-demo".into(),
            title: "Orbital Demo".into(),
            category: "orbital".into(),
            difficulty: "intro".into(),
            mechanism: "Symplectic integrator".into(),
            concept_tags: vec![
                "orbital-mechanics".into(),
                "symplectic-integration".into(),
                "astrodynamics".into(),
            ],
            failure_modes: vec!["Energy drift".into()],
            presets: vec!["earth_sun".into()],
            course_topics: vec!["Astrodynamics".into()],
            contract: "Energy drift < 1e-9".into(),
            crate_name: "sim-web".into(),
            repo_commit: "2".repeat(40),
            fingerprint: compute_sim_fingerprint(&scenarios),
            fingerprint_source: FINGERPRINT_SOURCE_LEGACY.into(),
            track_d_score: 80,
            page_url: "https://interactive.paiml.com/simulations/orb-demo/".into(),
            poster_image: "/posters/simulations/orb-demo.png".into(),
            poster_sha256: sha256_hex_bytes(poster),
            pack: "sim".into(),
            boot_js: "/sim/sim_boot.0123456789abcdef.js".into(),
            web_js: "/sim/sim_web.0123456789abcdef.js".into(),
            wasm_file: "/sim/sim_web_bg.0123456789abcdef.wasm".into(),
            wasm_sha256,
            scenarios,
        }];
        let index = SimIndexV1 {
            schema_version: "1.0.0".into(),
            generated_at: SIM_TIME.into(),
            site_commit: SIM_COMMIT.into(),
            content_digest: compute_content_digest(&simulations),
            simulations,
            retired: Vec::new(),
        };
        let ledger = PublishedLedger {
            published: ["orb-demo".to_string()].into_iter().collect(),
            retired: Vec::new(),
        };
        let stamp = site_prerender::stamp::BuildStamp::new(SIM_COMMIT, SIM_TIME).unwrap();
        (dir, index, ledger, stamp)
    }

    fn orb_expected() -> BTreeSet<String> {
        ["orb-demo".to_string()].into_iter().collect()
    }

    #[test]
    fn enforces_sim_index_v1_strict_schema_and_asset_integrity() {
        let poster = make_png_header(OG_PNG_WIDTH, OG_PNG_HEIGHT, 16);
        let (dir, valid, ledger, stamp) = sim_index_fixture("assets", &poster);
        let expected = orb_expected();
        let valid_raw = serde_json::to_string(&valid).unwrap();
        assert!(check_sim_index(&valid_raw, &expected, &dir, &ledger, &stamp).is_empty());

        // Unknown field rejected by deny_unknown_fields + forbidden word + bad link
        let unknown_raw =
            r#"{"schema_version":"1.0.0","extra":1,"note":"proven https://example.com/"}"#;
        let f_unk = check_sim_index(unknown_raw, &expected, &dir, &ledger, &stamp);
        assert!(f_unk.iter().any(|x| x.rule == "public-links"));
        assert!(f_unk.iter().any(|x| x.rule == "proof-first"));
        assert!(f_unk
            .iter()
            .any(|x| x.rule == "sim-index" && x.message.contains("invalid sim-index-v1")));

        // Wrong schema_version & missing expected sim & tampered/missing on-disk assets
        let mut bad = valid;
        bad.schema_version = "0.9.0".into();
        let mut extra_exp = expected.clone();
        extra_exp.insert("missing-sim".into());
        fs::remove_file(dir.join("simulations/orb-demo/index.html")).unwrap();
        fs::remove_file(dir.join("sim/sim_boot.0123456789abcdef.js")).unwrap();
        fs::remove_file(dir.join("posters/simulations/orb-demo.png")).unwrap();
        fs::write(
            dir.join("sim/sim_web_bg.0123456789abcdef.wasm"),
            b"tampered",
        )
        .unwrap();
        let bad_raw = serde_json::to_string(&bad).unwrap();
        let f_bad = check_sim_index(&bad_raw, &extra_exp, &dir, &ledger, &stamp);
        assert!(f_bad.iter().any(|x| x.message.contains("schema_version")));
        assert!(f_bad.iter().any(|x| x
            .message
            .contains("built page simulations/orb-demo/index.html missing")));
        assert!(f_bad.iter().any(|x| x.message.contains("boot_js")));
        assert!(f_bad
            .iter()
            .any(|x| x.message.contains("poster_image") && x.message.contains("missing on disk")));
        assert!(f_bad
            .iter()
            .any(|x| x.message.contains("wasm_file") && x.message.contains("sha256 mismatch")));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sim_index_poster_must_be_1200x630_by_its_ihdr() {
        let expected = orb_expected();
        for (tag, poster, needle) in [
            (
                "small",
                make_png_header(OG_PNG_WIDTH / 2, OG_PNG_HEIGHT / 2, 16),
                "600x315",
            ),
            (
                "junk",
                b"not a png at all, only text bytes".to_vec(),
                "not a PNG",
            ),
        ] {
            let (dir, index, ledger, stamp) = sim_index_fixture(tag, &poster);
            let raw = serde_json::to_string(&index).unwrap();
            let found = check_sim_index(&raw, &expected, &dir, &ledger, &stamp);
            assert!(
                found
                    .iter()
                    .any(|f| f.rule == "sim-index" && f.message.contains(needle)),
                "{tag}: {found:?}"
            );
            let _ = fs::remove_dir_all(&dir);
        }
        let ok = make_png_header(OG_PNG_WIDTH, OG_PNG_HEIGHT, 16);
        assert_eq!(png_dimensions(&ok), Some((OG_PNG_WIDTH, OG_PNG_HEIGHT)));
        assert_eq!(png_dimensions(&ok[..23]), None);
    }

    #[test]
    fn sim_index_must_be_the_gated_commit_and_enforce_the_ledger() {
        use site_prerender::sim_index::RetiredSim;
        let poster = make_png_header(OG_PNG_WIDTH, OG_PNG_HEIGHT, 16);
        let (dir, index, ledger, stamp) = sim_index_fixture("ledger", &poster);
        let expected = orb_expected();
        let run = |index: &site_prerender::sim_index::SimIndexV1,
                   ledger: &site_prerender::sim_index::PublishedLedger,
                   stamp: &site_prerender::stamp::BuildStamp| {
            let raw = serde_json::to_string(index).unwrap();
            check_sim_index(&raw, &expected, &dir, ledger, stamp)
        };

        // Another commit or committer time than the one being gated is refused.
        let other_commit =
            site_prerender::stamp::BuildStamp::new(&"9".repeat(40), SIM_TIME).unwrap();
        assert!(run(&index, &ledger, &other_commit)
            .iter()
            .any(|f| f.message.contains("is not the commit being gated")));
        let other_time =
            site_prerender::stamp::BuildStamp::new(SIM_COMMIT, "2027-01-01T00:00:00Z").unwrap();
        assert!(run(&index, &ledger, &other_time)
            .iter()
            .any(|f| f.message.contains("committer time")));

        // A published id that is in neither simulations[] nor retired[] is refused.
        let mut dropped = ledger.clone();
        dropped.published.insert("gone-sim".into());
        assert!(run(&index, &dropped, &stamp)
            .iter()
            .any(|f| f.message.contains("silent drop") && f.message.contains("gone-sim")));

        // A live id that is missing from the published file is refused.
        let mut unpublished = ledger.clone();
        unpublished.published.clear();
        assert!(run(&index, &unpublished, &stamp)
            .iter()
            .any(|f| f.message.contains("missing from published-ids")));

        // A retirement recorded in the ledger must appear in the index, and vice versa.
        let record = RetiredSim {
            id: "gone-sim".into(),
            retired_at: "2026-12-09T00:00:00Z".into(),
            reason: "superseded".into(),
            replacement_id: Some("orb-demo".into()),
        };
        let mut retired_ledger = dropped.clone();
        retired_ledger.retired.push(record.clone());
        assert!(run(&index, &retired_ledger, &stamp)
            .iter()
            .any(|f| f.message.contains("retired[] differs")));
        let mut retired_index = index.clone();
        retired_index.retired.push(record);
        assert!(run(&retired_index, &retired_ledger, &stamp).is_empty());
        assert!(run(&retired_index, &ledger, &stamp)
            .iter()
            .any(|f| f.message.contains("retired[] differs")));

        let _ = fs::remove_dir_all(&dir);
    }
}
