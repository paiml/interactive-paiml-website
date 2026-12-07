//! Individual conformance checks for interactive.paiml.com.

use flate2::{write::GzEncoder, Compression};
use regex::Regex;
use scraper::{Html, Selector};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs;
use std::io::Write;
use std::path::Path;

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

/// Expected script policy for an HTML page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptPolicy {
    Zero,
    SimBoot,
    DemosBoot,
    AgentsBoot,
    CloudBoot,
    AprRtBoot,
    BashrsBoot,
    MathBoot,
    Math2Boot,
    EnergyBoot,
    BioBoot,
    AeroBoot,
    TierbBoot,
    ChaosBoot,
    QuantBoot,
    OptBoot,
    LabsBoot,
    Games2dBoot,
    Games3dBoot,
    Dracula3dBoot,
    GameStudioBoot,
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

fn sel(css: &str) -> Selector {
    Selector::parse(css).expect("static selector valid")
}

fn check_live_sim_dom(
    doc: &Html,
    path: &str,
    policy: ScriptPolicy,
    html: &str,
    out: &mut Vec<Finding>,
) {
    for marker in [
        "[data-sim-root]",
        "[data-sim-canvas]",
        "[data-sim-preset]",
        "[data-sim-poster]",
    ] {
        if doc.select(&sel(marker)).next().is_none() {
            out.push(Finding::new(
                "live-sim",
                path,
                format!("live simulation page missing {marker}"),
            ));
        }
    }
    let is_wave = matches!(
        policy,
        ScriptPolicy::AgentsBoot
            | ScriptPolicy::CloudBoot
            | ScriptPolicy::MathBoot
            | ScriptPolicy::Math2Boot
            | ScriptPolicy::EnergyBoot
            | ScriptPolicy::BioBoot
            | ScriptPolicy::AeroBoot
            | ScriptPolicy::TierbBoot
            | ScriptPolicy::ChaosBoot
            | ScriptPolicy::QuantBoot
            | ScriptPolicy::OptBoot
            | ScriptPolicy::LabsBoot
            | ScriptPolicy::Games2dBoot
            | ScriptPolicy::Games3dBoot
            | ScriptPolicy::Dracula3dBoot
    );
    if is_wave {
        for marker in [
            "[data-sim-toggle]",
            "[data-sim-reset]",
            "[data-sim-steps]",
            "[data-sim-invariant]",
            "[data-sim-metric]",
        ] {
            if doc.select(&sel(marker)).next().is_none() {
                out.push(Finding::new(
                    "live-sim",
                    path,
                    format!("wave simulation page missing {marker}"),
                ));
            }
        }
    }
    if matches!(
        policy,
        ScriptPolicy::Math2Boot
            | ScriptPolicy::EnergyBoot
            | ScriptPolicy::BioBoot
            | ScriptPolicy::AeroBoot
            | ScriptPolicy::TierbBoot
            | ScriptPolicy::ChaosBoot
            | ScriptPolicy::QuantBoot
            | ScriptPolicy::OptBoot
            | ScriptPolicy::LabsBoot
            | ScriptPolicy::Games2dBoot
            | ScriptPolicy::Games3dBoot
            | ScriptPolicy::Dracula3dBoot
    ) && doc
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
    if matches!(policy, ScriptPolicy::MathBoot | ScriptPolicy::Math2Boot) {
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
    if policy == ScriptPolicy::MathBoot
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
    let needs_edu = policy == ScriptPolicy::BioBoot
        || (policy == ScriptPolicy::TierbBoot
            && (path.contains("ligand-docking-3d") || path.contains("krebs-cycle-flux")));
    if needs_edu && !html.contains("Educational in-silico model") {
        out.push(Finding::new(
            "live-sim",
            path,
            "bio simulation missing 'Educational in-silico model' notice",
        ));
    }
    if matches!(
        policy,
        ScriptPolicy::Games2dBoot | ScriptPolicy::Games3dBoot | ScriptPolicy::Dracula3dBoot
    ) {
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
    for key in ["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Space"] {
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
    if doc.select(&sel("canvas[tabindex]")).next().is_some()
        || doc
            .select(&sel("section#sim canvas[data-sim-canvas][role=\"img\"]"))
            .next()
            .is_none()
    {
        out.push(Finding::new(
            "live-sim",
            path,
            "game canvas must have section#sim role=\"img\" and no tabindex",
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
    ] {
        if doc.select(&sel(marker)).next().is_none() {
            out.push(Finding::new(
                "live-apr",
                path,
                format!("live .apr page missing {marker}"),
            ));
        }
    }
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
    check_live_sim_dom(doc, path, ScriptPolicy::GameStudioBoot, html, out);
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

fn check_scripts(
    doc: &Html,
    html: &str,
    path: &str,
    policy: ScriptPolicy,
    built_dir: &Path,
    out: &mut Vec<Finding>,
) -> usize {
    let before = out.len();
    check_scripts_inner(doc, html, path, policy, built_dir, out);
    out.len() - before
}

fn check_scripts_inner(
    doc: &Html,
    html: &str,
    path: &str,
    policy: ScriptPolicy,
    built_dir: &Path,
    out: &mut Vec<Finding>,
) {
    let scripts: Vec<_> = doc.select(&sel("script")).collect();
    let pattern = match policy {
        ScriptPolicy::Zero => {
            if !scripts.is_empty() {
                out.push(Finding::new("zero-js", path, "unexpected <script> tag"));
            }
            return;
        }
        ScriptPolicy::SimBoot => r"^/sim/sim_boot\.[0-9a-f]{16}\.js$",
        ScriptPolicy::DemosBoot => r"^/demos/demos_boot\.[0-9a-f]{16}\.js$",
        ScriptPolicy::AgentsBoot => r"^/agents/agents_boot\.[0-9a-f]{16}\.js$",
        ScriptPolicy::CloudBoot => r"^/cloud/cloud_boot\.[0-9a-f]{16}\.js$",
        ScriptPolicy::AprRtBoot => r"^/apr_rt/apr_rt_boot\.[0-9a-f]{16}\.js$",
        ScriptPolicy::BashrsBoot => r"^/bashrs/bashrs_boot\.[0-9a-f]{16}\.js$",
        ScriptPolicy::MathBoot => r"^/math/math_boot\.[0-9a-f]{16}\.js$",
        ScriptPolicy::Math2Boot => r"^/math2/math2_boot\.[0-9a-f]{16}\.js$",
        ScriptPolicy::EnergyBoot => r"^/energy/energy_boot\.[0-9a-f]{16}\.js$",
        ScriptPolicy::BioBoot => r"^/bio/bio_boot\.[0-9a-f]{16}\.js$",
        ScriptPolicy::AeroBoot => r"^/aero/aero_boot\.[0-9a-f]{16}\.js$",
        ScriptPolicy::TierbBoot => r"^/tierb/tierb_boot\.[0-9a-f]{16}\.js$",
        ScriptPolicy::ChaosBoot => r"^/chaos/chaos_boot\.[0-9a-f]{16}\.js$",
        ScriptPolicy::QuantBoot => r"^/quant/quant_boot\.[0-9a-f]{16}\.js$",
        ScriptPolicy::OptBoot => r"^/opt/opt_boot\.[0-9a-f]{16}\.js$",
        ScriptPolicy::LabsBoot => r"^/labs/labs_boot\.[0-9a-f]{16}\.js$",
        ScriptPolicy::Games2dBoot => r"^/games2d/games2d_boot\.[0-9a-f]{16}\.js$",
        ScriptPolicy::Games3dBoot => r"^/games3d/games3d_boot\.[0-9a-f]{16}\.js$",
        ScriptPolicy::Dracula3dBoot => r"^/dracula3d/dracula3d_boot\.[0-9a-f]{16}\.js$",
        ScriptPolicy::GameStudioBoot => r"^/gamestudio/gamestudio_boot\.[0-9a-f]{16}\.js$",
    };

    match policy {
        ScriptPolicy::AprRtBoot => check_apr_dom_and_blob(doc, path, built_dir, out),
        ScriptPolicy::BashrsBoot => check_bashrs_dom(doc, path, out),
        ScriptPolicy::GameStudioBoot => check_gamestudio_dom(doc, path, html, built_dir, out),
        _ => check_live_sim_dom(doc, path, policy, html, out),
    }
    if scripts.len() != 1 {
        out.push(Finding::new(
            "zero-js",
            path,
            format!("expected 1 module boot script, found {}", scripts.len()),
        ));
        return;
    }
    let s = scripts[0];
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

fn meta_content<'a>(doc: &'a Html, prop: &str) -> Option<&'a str> {
    let q = format!("meta[property=\"{prop}\"]");
    doc.select(&sel(&q))
        .next()
        .and_then(|m| m.value().attr("content"))
        .map(str::trim)
        .filter(|s| !s.is_empty())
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
    for prop in ["og:site_name", "og:title", "og:description"] {
        if meta_content(doc, prop).is_none() {
            out.push(Finding::new(
                "og-integrity",
                path,
                format!("missing {prop}"),
            ));
        }
    }
    let og_url = meta_content(doc, "og:url");
    if og_url.is_none() || (canonical.is_some() && og_url != canonical) {
        out.push(Finding::new(
            "og-integrity",
            path,
            "missing or mismatched og:url vs canonical",
        ));
    }
    let og_img = meta_content(doc, "og:image");
    match og_img {
        None => out.push(Finding::new("og-integrity", path, "missing og:image")),
        Some(url) => {
            let rel = url
                .strip_prefix("https://interactive.paiml.com/")
                .or_else(|| url.strip_prefix('/'))
                .unwrap_or("");
            if rel.is_empty() || !built_dir.join(rel).is_file() {
                out.push(Finding::new(
                    "og-integrity",
                    path,
                    format!("og:image target missing on disk: {url}"),
                ));
            }
        }
    }
    out.len() == before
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
}

/// Validate a single HTML page against zero-JS, S-A11Y, OG, live-sim DOM, and share rules.
pub fn inspect_html_page(
    html: &str,
    path: &str,
    policy: ScriptPolicy,
    require_share_menu: bool,
    built_dir: &Path,
) -> (PageInspection, Vec<Finding>) {
    let doc = Html::parse_document(html);
    let mut out = Vec::new();
    let script_count = doc.select(&sel("script")).count();
    let forbidden_script_count = check_scripts(&doc, html, path, policy, built_dir, &mut out);
    let inline_handler_count = check_inline_handlers(&doc, path, &mut out);
    let a11y_before = out.len();
    check_a11y(&doc, path, &mut out);
    let a11y_valid = !out[a11y_before..].iter().any(|f| f.rule == "s-a11y");
    let share_footer_count = check_share_template(&doc, path, require_share_menu, &mut out);
    let og_complete = check_og_metadata(&doc, path, built_dir, &mut out);
    let proven_literal_count = usize::from(html.to_ascii_lowercase().contains("proven"));
    if proven_literal_count > 0 {
        out.push(Finding::new(
            "proof-first",
            path,
            "page copy contains forbidden word 'proven'",
        ));
    }
    let metrics = PageInspection {
        doc,
        script_count,
        forbidden_script_count,
        inline_handler_count,
        proven_literal_count,
        og_complete,
        a11y_valid,
        share_footer_count,
    };
    (metrics, out)
}

/// Validate a single HTML page against zero-JS, S-A11Y, live-sim DOM, and 6-element share rules.
pub fn check_html_page(
    html: &str,
    path: &str,
    policy: ScriptPolicy,
    require_share_menu: bool,
    built_dir: &Path,
) -> Vec<Finding> {
    inspect_html_page(html, path, policy, require_share_menu, built_dir).1
}

/// Validate required mobile touch and fullscreen CSS rules in `site.css`.
pub fn check_mobile_game_css(css: &str) -> Vec<Finding> {
    let mut out = Vec::new();
    if css.contains('\\') {
        out.push(Finding::new(
            "mobile-css",
            "site.css",
            "site.css contains stray backslash escape",
        ));
    }
    for marker in [
        "touch-action: none;",
        "user-select: none;",
        ".touch-pad",
        ".sim-stage-wrap:fullscreen",
        ".sim-stage-wrap.is-fullscreen",
    ] {
        if !css.contains(marker) {
            out.push(Finding::new(
                "mobile-css",
                "site.css",
                format!("site.css missing required mobile/fullscreen rule '{marker}'"),
            ));
        }
    }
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

fn check_feed_item(
    item: &serde_json::Value,
    idx: usize,
    seen_slugs: &mut BTreeSet<String>,
    seen_urls: &mut BTreeSet<String>,
    out: &mut Vec<Finding>,
) {
    let slug = item["slug"].as_str().unwrap_or("");
    let url = item["url"].as_str().unwrap_or("");
    if slug.is_empty() || !seen_slugs.insert(slug.to_string()) {
        out.push(Finding::new(
            "marketing-feed",
            "marketing-feed.json",
            format!("item[{idx}] empty or duplicate slug '{slug}'"),
        ));
    }
    if url.is_empty() || !seen_urls.insert(url.to_string()) {
        out.push(Finding::new(
            "marketing-feed",
            "marketing-feed.json",
            format!("item[{idx}] empty or duplicate url '{url}'"),
        ));
    }
    for field in ["title", "summary", "contract"] {
        if item[field]
            .as_str()
            .unwrap_or("")
            .to_ascii_lowercase()
            .contains("proven")
        {
            out.push(Finding::new(
                "proof-first",
                "marketing-feed.json",
                format!("item[{idx}].{field} contains forbidden word 'proven'"),
            ));
        }
    }
    let sha = item["receipt_sha256"].as_str().unwrap_or("");
    if !is_sha256_hex(sha) {
        out.push(Finding::new(
            "marketing-feed",
            "marketing-feed.json",
            format!("item[{idx}] invalid receipt_sha256 '{sha}'"),
        ));
    }
    for (key, expected) in REQUIRED_FEED_CTAS {
        if item["cta_links"][key].as_str() != Some(*expected) {
            out.push(Finding::new(
                "marketing-feed",
                "marketing-feed.json",
                format!("item[{idx}] missing/wrong cta_links.{key}"),
            ));
        }
    }
}

/// Validate `marketing-feed.json` schema, item count, uniqueness, 64-hex receipts, and 6 CTA links.
/// Returns the parsed `items.len()` (0 on parse/schema failure) alongside findings.
pub fn check_marketing_feed(raw: &str, expected_count: usize) -> (usize, Vec<Finding>) {
    let mut out = Vec::new();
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
        check_feed_item(item, idx, &mut seen_slugs, &mut seen_urls, &mut out);
    }
    (items.len(), out)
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
        assert!(f.iter().any(|x| x.rule == "s-a11y"));
        assert!(f.iter().any(|x| x.rule == "share-template"));
        assert!(f.iter().any(|x| x.rule == "proof-first"));
        let skip_h = "<!DOCTYPE html><html><head></head><body><h1>A</h1><h3>B</h3></body></html>";
        assert!(
            !inspect_html_page(skip_h, "skip.html", ScriptPolicy::Zero, false, dir)
                .0
                .a11y_valid
        );
        let ok_h = "<!DOCTYPE html><html><head></head><body><h1>A</h1><h2>B</h2></body></html>";
        assert!(
            inspect_html_page(ok_h, "ok.html", ScriptPolicy::Zero, false, dir)
                .0
                .a11y_valid
        );

        let bad_sim = "<!DOCTYPE html><html><head></head><body><h1>Hi</h1>\
            <footer class=\"share-brand\" data-share-template=\"v1\"></footer></body></html>";
        let f2 = check_html_page(bad_sim, "sim.html", ScriptPolicy::SimBoot, true, dir);
        assert!(f2.iter().any(|x| x.rule == "zero-js"));
        assert!(f2.iter().any(|x| x.rule == "live-sim"));
        assert!(f2.iter().any(|x| x.rule == "share-template"));

        let missing_disk = "<!DOCTYPE html><html><head>\
            <script type=\"module\" src=\"/demos/demos_boot.0123456789abcdef.js\"></script>\
            </head><body><h1>Hi</h1></body></html>";
        let f3 = check_html_page(
            missing_disk,
            "demo.html",
            ScriptPolicy::DemosBoot,
            false,
            dir,
        );
        assert!(f3.iter().any(|x| x.message.contains("does not exist")));

        let bad_script = "<!DOCTYPE html><html><head><script src=\"/evil.js\">x</script></head>\
            <body><h1>Hi</h1></body></html>";
        let f4 = check_html_page(bad_script, "demo.html", ScriptPolicy::DemosBoot, false, dir);
        assert!(f4.iter().any(|x| x.rule == "zero-js"));

        let bad_apr = "<!DOCTYPE html><html><head></head><body><h1>Hi</h1></body></html>";
        let f5 = check_html_page(bad_apr, "m.html", ScriptPolicy::AprRtBoot, false, dir);
        assert!(f5.iter().any(|x| x.rule == "live-apr"));
        let f_bashrs = check_html_page(bad_apr, "b.html", ScriptPolicy::BashrsBoot, false, dir);
        assert!(f_bashrs.iter().any(|x| x.rule == "live-bashrs"));
        let f_bio = check_html_page(bad_apr, "bio.html", ScriptPolicy::BioBoot, false, dir);
        assert!(f_bio.iter().any(|x| x.message.contains("Educational")));
        assert!(f_bio
            .iter()
            .any(|x| x.message.contains("data-sim-scenario")));
        let f_tierb = check_html_page(
            bad_apr,
            "simulations/ligand-docking-3d/index.html",
            ScriptPolicy::TierbBoot,
            false,
            dir,
        );
        assert!(f_tierb.iter().any(|x| x.message.contains("Educational")));
        assert!(f_tierb
            .iter()
            .any(|x| x.message.contains("data-sim-scenario")));
        let f_math = check_html_page(bad_apr, "math.html", ScriptPolicy::MathBoot, false, dir);
        assert!(f_math
            .iter()
            .any(|x| x.message.contains("data-sim-step-mode")));
        assert!(f_math.iter().any(|x| x.message.contains("<math>")));
        assert!(f_math.iter().any(|x| x.message.contains(".proof-tree")));
        let f_math2 = check_html_page(bad_apr, "math2.html", ScriptPolicy::Math2Boot, false, dir);
        assert!(f_math2
            .iter()
            .any(|x| x.message.contains("data-sim-scenario")));
        let bad_games = "<!DOCTYPE html><html><head></head><body><h1>Hi</h1>\
            <canvas data-games-mounted=\"1\" tabindex=\"0\"></canvas>\
            <span data-sim-invariant>≤</span></body></html>";
        for policy in [
            ScriptPolicy::Games2dBoot,
            ScriptPolicy::Games3dBoot,
            ScriptPolicy::Dracula3dBoot,
        ] {
            let f_g = check_html_page(bad_games, "game.html", policy, false, dir);
            assert!(f_g
                .iter()
                .any(|x| x.message.contains("section#sim [data-sim-root]")));
            assert!(f_g.iter().any(|x| x.message.contains("no tabindex")));
            assert!(f_g.iter().any(|x| x.message.contains(".kbd-legend")));
            assert!(f_g.iter().any(|x| x.message.contains("<math>")));
            assert!(f_g.iter().any(|x| x.message.contains("data-games-mounted")));
            assert!(f_g.iter().any(|x| x.message.contains("ASCII-only")));
        }

        let missing_blob = "<!DOCTYPE html><html><head></head><body><h1>Hi</h1>\
            <canvas data-apr-model=\"x\" data-apr-url=\"/apr/missing.apr\" data-apr-sha256=\"0\"></canvas>\
            <div data-apr-poster></div><span data-apr-status></span>\
            <span data-apr-metric></span><button data-apr-reset></button></body></html>";
        let f6 = check_html_page(missing_blob, "m.html", ScriptPolicy::AprRtBoot, false, dir);
        assert!(f6.iter().any(|x| x.message.contains("missing .apr blob")));

        let tmp = std::env::temp_dir().join(format!("ipaiml-apr-chk-{}", std::process::id()));
        let _ = fs::create_dir_all(tmp.join("apr"));
        fs::write(tmp.join("apr/bad.apr"), b"bytes").unwrap();
        let bad_sha = "<!DOCTYPE html><html><head></head><body><h1>Hi</h1>\
            <canvas data-apr-model=\"x\" data-apr-url=\"/apr/bad.apr\" data-apr-sha256=\"0\"></canvas>\
            <div data-apr-poster></div><span data-apr-status></span>\
            <span data-apr-metric></span><button data-apr-reset></button></body></html>";
        let f7 = check_html_page(bad_sha, "m.html", ScriptPolicy::AprRtBoot, false, &tmp);
        assert!(f7.iter().any(|x| x.message.contains("mismatch")));

        let bad_gs = "<!DOCTYPE html><html><head></head><body><h1>Hi</h1>\
            <div data-studio-mounted=\"1\"><select data-studio-brain>\
            <option value=\"x\" data-apr-url=\"/apr/bad.apr\" data-sha256=\"0\">x</option>\
            </select></div></body></html>";
        let f8 = check_html_page(bad_gs, "gs.html", ScriptPolicy::GameStudioBoot, false, &tmp);
        assert!(f8.iter().any(|x| x.message.contains("data-studio-mounted")));
        assert!(f8.iter().any(|x| x.message.contains("mismatch")));
        let f9 = check_html_page(
            bad_apr,
            "gs2.html",
            ScriptPolicy::GameStudioBoot,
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
            .any(|x| x.rule == "og-integrity" && x.message.contains("og:image target missing")));

        let bad_og_rel = "<!DOCTYPE html><html><head><link rel=\"canonical\" href=\"https://interactive.paiml.com/a/\"><meta property=\"og:url\" content=\"https://interactive.paiml.com/a/\"><meta property=\"og:image\" content=\"/also-missing.svg\"></head><body><h1>Hi</h1></body></html>";
        let f_og_rel = check_html_page(bad_og_rel, "og2.html", ScriptPolicy::Zero, false, dir);
        assert!(f_og_rel
            .iter()
            .any(|x| x.rule == "og-integrity" && x.message.contains("also-missing.svg")));
    }

    #[test]
    fn catches_mobile_touch_and_fullscreen_violations() {
        let dir = Path::new(".");
        let bad_games = "<!DOCTYPE html><html><head></head><body><h1>Hi</h1></body></html>";
        for policy in [ScriptPolicy::Games2dBoot, ScriptPolicy::Games3dBoot] {
            let f_g = check_html_page(bad_games, "game.html", policy, false, dir);
            assert!(f_g
                .iter()
                .any(|x| x.message.contains("data-sim-fullscreen")));
            assert!(f_g.iter().any(|x| x.message.contains("data-touch-pad")));
            assert!(f_g.iter().any(|x| x.message.contains("ArrowLeft")));
            assert!(f_g.iter().any(|x| x.message.contains("Space")));
        }
        assert_eq!(check_mobile_game_css("").len(), 5);
        assert_eq!(check_mobile_game_css("\\").len(), 6);
    }
}
