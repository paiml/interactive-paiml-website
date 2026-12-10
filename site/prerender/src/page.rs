//! Pure-Rust HTML, sitemap, and robots.txt page renderers for interactive.paiml.com.

use crate::content::{
    CheatSheetEntry, CheatSheetPanel, Content, FinanceEntry, GameEntry, MapsDatasetLock, MathEntry,
    ModelEntry, SimulationEntry, SolutionEntry, TerminalEntry, CHEATSHEET_CATEGORIES,
    GAME_CATEGORIES, SIM_DOMAINS, SOLUTION_TOOLS,
};
use crate::feed::{cheatsheet_receipt_sha256, math_receipt_sha256, solution_receipt_sha256};
use crate::html::{el, escape_text, url_encode, El};
use crate::vendor::AprAssets;
use std::collections::BTreeMap;

const SHARE_TAGLINE: &str = "via interactive.paiml.com | aprender | paiml.com";
const DEFAULT_SCRIPTED_CSP: &str = "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; worker-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; object-src 'none'; base-uri 'none'";
const DEFAULT_STATIC_CSP: &str = "default-src 'self'; script-src 'none'; style-src 'self'; img-src 'self' data:; object-src 'none'; base-uri 'none'";
const MAPS_CSP: &str = "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; worker-src 'self'; style-src 'self'; img-src 'self' data:; connect-src 'self' ws://127.0.0.1:* ws://localhost:*; object-src 'none'; base-uri 'none'";

const MAPS_LENS_OPTIONS: &[(&str, &str)] = &[
    ("0", "Median Household Income (2024 USD)"),
    ("1", "Unemployment Rate (U/L)"),
    ("2", "Income Inequality (Gini)"),
    ("3", "Population Density (Pop/ALAND)"),
    ("4", "Renewable Electricity Share [State-Level, N=51]"),
    ("5", "Electricity Gen per Capita [State-Level, N=51]"),
    ("6", "Temp Anomaly vs 1991-2020 Norm (C)"),
    ("7", "Annual Precipitation (mm)"),
];

/// Content-hashed boot script paths keyed by active WASM pack name.
#[derive(Clone, Debug, Default)]
pub struct BootScripts {
    boots: BTreeMap<String, String>,
}

impl BootScripts {
    pub fn new(boots: BTreeMap<String, String>) -> Self {
        Self { boots }
    }

    pub fn get(&self, pack: &str) -> Option<&str> {
        self.boots.get(pack).map(String::as_str)
    }

    pub fn require(&self, pack: &str) -> Result<&str, String> {
        self.get(pack)
            .ok_or_else(|| format!("missing boot script for active pack '{pack}'"))
    }
}

const ORBITAL_PRESETS: &[(&str, &str)] = &[
    ("earth_sun", "Earth-Sun"),
    ("inner_planets", "Inner planets"),
    ("lagrange", "Lagrange L4/L5"),
    ("hohmann", "Hohmann transfer"),
    ("halley_comet", "Eccentric comet"),
    ("binary_star", "Binary star"),
    ("earth_moon", "Earth-Moon"),
    ("trojan_swarm", "Trojan swarm"),
];

const DEMO_PRESETS: &[(&str, &str)] = &[
    ("queueing", "M/M/1 Queue"),
    ("tsp_grasp", "TSP GRASP + 2-opt"),
    ("monte_carlo_pi", "Monte Carlo Pi"),
    ("sir_epidemic", "SIR Epidemic"),
];

fn og_type_for_url(origin: &str, url: &str) -> &'static str {
    let rel = url.strip_prefix(origin).unwrap_or("");
    let mut parts = rel.split('/').filter(|s| !s.is_empty());
    match (parts.next(), parts.next(), parts.next()) {
        (Some(_), Some(_), None) => "article",
        _ => "website",
    }
}

fn default_og_image(origin: &str, url: &str) -> String {
    let rel = url.strip_prefix(origin).unwrap_or("");
    let mut parts = rel.split('/').filter(|s| !s.is_empty());
    match (parts.next(), parts.next(), parts.next()) {
        (Some(sec), Some(slug), None)
            if matches!(
                sec,
                "models"
                    | "simulations"
                    | "solutions"
                    | "cheatsheets"
                    | "math"
                    | "games"
                    | "terminals"
                    | "maps"
                    | "finance"
                    | "notebooks"
            ) =>
        {
            format!("{origin}posters/{sec}/{slug}.png")
        }
        _ => format!("{origin}posters/site-og.png"),
    }
}

fn head(
    c: &Content,
    url: &str,
    title: &str,
    description: &str,
    boot_script: Option<&str>,
    extra_script: Option<&str>,
    csp: Option<&str>,
) -> El {
    let effective_csp = csp.unwrap_or_else(|| {
        if boot_script.is_some() {
            DEFAULT_SCRIPTED_CSP
        } else {
            DEFAULT_STATIC_CSP
        }
    });
    let csp_el = el("meta")
        .attr("http-equiv", "Content-Security-Policy")
        .attr("content", effective_csp);
    let script_el = boot_script.map(|src| {
        el("script")
            .attr("type", "module")
            .attr("src", format!("/{src}"))
    });
    let extra_script_el = extra_script.map(|src| {
        el("script")
            .attr("type", "module")
            .attr("src", format!("/{src}"))
    });
    el("head")
        .child(el("meta").attr("charset", "utf-8"))
        .child(
            el("meta")
                .attr("name", "viewport")
                .attr("content", "width=device-width, initial-scale=1"),
        )
        .child(csp_el)
        .child(el("title").text(title))
        .child(
            el("meta")
                .attr("name", "description")
                .attr("content", description),
        )
        .child(el("link").attr("rel", "canonical").attr("href", url))
        .child(
            el("link")
                .attr("rel", "icon")
                .attr("type", "image/svg+xml")
                .attr("href", "/favicon.svg"),
        )
        .child(
            el("link")
                .attr("rel", "stylesheet")
                .attr("href", "/site.css"),
        )
        .child(
            el("meta")
                .attr("property", "og:site_name")
                .attr("content", &c.site.site_name),
        )
        .child(
            el("meta")
                .attr("property", "og:type")
                .attr("content", og_type_for_url(&c.site.origin, url)),
        )
        .child(
            el("meta")
                .attr("property", "og:title")
                .attr("content", title),
        )
        .child(
            el("meta")
                .attr("property", "og:description")
                .attr("content", description),
        )
        .child(el("meta").attr("property", "og:url").attr("content", url))
        .child(
            el("meta")
                .attr("property", "og:image")
                .attr("content", default_og_image(&c.site.origin, url)),
        )
        .child(
            el("meta")
                .attr("property", "og:image:width")
                .attr("content", crate::poster::OG_PNG_WIDTH.to_string()),
        )
        .child(
            el("meta")
                .attr("property", "og:image:height")
                .attr("content", crate::poster::OG_PNG_HEIGHT.to_string()),
        )
        .child(
            el("meta")
                .attr("property", "og:image:alt")
                .attr("content", title),
        )
        .child(
            el("meta")
                .attr("name", "twitter:card")
                .attr("content", "summary_large_image"),
        )
        .maybe_child(script_el)
        .maybe_child(extra_script_el)
}

fn header(c: &Content) -> El {
    el("header")
        .class("site-header")
        .child(
            el("a")
                .class("skip-link")
                .attr("href", "#main")
                .text("Skip to main content"),
        )
        .child(
            el("div")
                .class("wrap nav-bar")
                .child(
                    el("a")
                        .class("brand-link")
                        .attr("href", "/")
                        .child(el("span").class("brand-dot").text(">_"))
                        .text(&c.site.site_name),
                )
                .child(
                    el("nav")
                        .class("nav-links")
                        .attr("aria-label", "Primary navigation")
                        .child(
                            el("a")
                                .attr("href", "/models/")
                                .text(format!(".apr Models ({})", c.models.len())),
                        )
                        .child(
                            el("a")
                                .attr("href", "/simulations/")
                                .text(format!("Simulations ({})", c.simulations.len())),
                        )
                        .child(
                            el("a")
                                .attr("href", "/solutions/")
                                .text(format!("Solutions ({})", c.solutions.len())),
                        )
                        .child(
                            el("a")
                                .attr("href", "/cheatsheets/")
                                .text(format!("Cheat Sheets ({})", c.cheatsheets.len())),
                        )
                        .child(
                            el("a")
                                .attr("href", "/math/")
                                .text(format!("Math ({})", c.math.len())),
                        )
                        .child(
                            el("a")
                                .attr("href", "/games/")
                                .text(format!("Games ({})", c.games.len())),
                        )
                        .child(el("a").attr("href", "/maps/").text("Maps (1)"))
                        .child(el("a").attr("href", "/finance/").text("Finance"))
                        .child(
                            el("a")
                                .attr("href", "/notebooks/")
                                .text(format!("Notebooks ({})", c.notebooks.len())),
                        )
                        .child(
                            el("a")
                                .attr("href", "/terminals/")
                                .text(format!("Terminals ({})", c.terminals.len())),
                        )
                        .child(
                            el("a")
                                .attr("href", &c.site.crosslink_courses_url)
                                .attr("rel", "noopener")
                                .text("Courses"),
                        )
                        .child(
                            el("a")
                                .attr("href", &c.site.github_org_url)
                                .attr("rel", "noopener")
                                .text("GitHub"),
                        ),
                ),
        )
}

/// Enforced 6-element content marketing share footer rendered on every canonical page.
fn share_brand_footer() -> El {
    el("footer")
        .class("share-brand")
        .attr("data-share-template", "v1")
        .child(
            el("div")
                .class("wrap share-brand-inner")
                .child(
                    el("a")
                        .class("share-brand-logo")
                        .attr("href", "https://paiml.com/")
                        .attr("rel", "noopener")
                        .child(
                            el("img")
                                .attr("src", "/img/paiml-logo.svg")
                                .attr("alt", "PAIML — Pragmatic AI Labs")
                                .attr("width", "192")
                                .attr("height", "32"),
                        ),
                )
                .child(
                    el("nav")
                        .class("share-brand-links")
                        .attr("aria-label", "PAIML Sovereign Stack links")
                        .child(
                            el("a")
                                .attr("href", "https://github.com/paiml/aprender")
                                .attr("rel", "noopener")
                                .text("aprender Repo"),
                        )
                        .child(
                            el("a")
                                .attr("href", "https://noahgift.com/#newsletter")
                                .attr("rel", "noopener")
                                .text("Free Newsletter"),
                        )
                        .child(
                            el("a")
                                .attr("href", "https://noahgift.com/courses/")
                                .attr("rel", "noopener")
                                .text("Courses"),
                        )
                        .child(
                            el("a")
                                .attr("href", "https://interactive.paiml.com/")
                                .text("interactive.paiml.com"),
                        )
                        .child(
                            el("a")
                                .attr("href", "https://noahgift.com/")
                                .attr("rel", "noopener")
                                .text("noahgift.com"),
                        )
                        .child(
                            el("a")
                                .attr("href", "https://paiml.com/")
                                .attr("rel", "noopener")
                                .text("PAIML"),
                        ),
                ),
        )
}

pub(crate) fn share_menu(url: &str, title: &str, label: &str) -> El {
    let tweet_text = format!("{title} — {SHARE_TAGLINE}");
    let x_href = format!(
        "https://x.com/intent/tweet?text={}&url={}",
        url_encode(&tweet_text),
        url_encode(url)
    );
    let li_href = format!(
        "https://www.linkedin.com/sharing/share-offsite/?url={}",
        url_encode(url)
    );
    let mail_body = format!("{title}\n{url}\n\n{SHARE_TAGLINE}");
    let mail_href = format!(
        "mailto:?subject={}&body={}",
        url_encode(&tweet_text),
        url_encode(&mail_body)
    );
    el("details")
        .class("share-menu")
        .child(el("summary").text(label))
        .child(
            el("div")
                .class("share-links")
                .child(
                    el("a")
                        .attr("href", x_href)
                        .attr("rel", "noopener")
                        .text("Share on X"),
                )
                .child(
                    el("a")
                        .attr("href", li_href)
                        .attr("rel", "noopener")
                        .text("LinkedIn"),
                )
                .child(el("a").attr("href", mail_href).text("Email")),
        )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn shell_with_csp_and_export(
    c: &Content,
    url: &str,
    title: &str,
    description: &str,
    boot_script: Option<&str>,
    mp4_boot: Option<&str>,
    csp: Option<&str>,
    main: El,
) -> El {
    el("html")
        .attr("lang", "en")
        .child(head(c, url, title, description, boot_script, mp4_boot, csp))
        .child(
            el("body")
                .child(header(c))
                .child(main)
                .child(share_brand_footer()),
        )
}

pub(crate) fn shell_with_csp(
    c: &Content,
    url: &str,
    title: &str,
    description: &str,
    boot_script: Option<&str>,
    csp: Option<&str>,
    main: El,
) -> El {
    shell_with_csp_and_export(c, url, title, description, boot_script, None, csp, main)
}

pub(crate) fn shell(
    c: &Content,
    url: &str,
    title: &str,
    description: &str,
    boot_script: Option<&str>,
    main: El,
) -> El {
    shell_with_csp(c, url, title, description, boot_script, None, main)
}

pub(crate) fn shell_with_export(
    c: &Content,
    url: &str,
    title: &str,
    description: &str,
    boot_script: Option<&str>,
    mp4_boot: Option<&str>,
    main: El,
) -> El {
    shell_with_csp_and_export(
        c,
        url,
        title,
        description,
        boot_script,
        mp4_boot,
        None,
        main,
    )
}

/// Prerendered page-specific metadata for the client-side `mp4-export-web` bar
/// (`VIDEO-EXPORT-002` / `NASA-ERS-EXPORT-001`).
pub(crate) struct Mp4ExportMeta<'a> {
    pub url: &'a str,
    pub math: &'a str,
    pub static_contract: &'a str,
    pub code_link: &'a str,
}

pub(crate) fn strip_url_scheme(raw: &str) -> &str {
    raw.strip_prefix("https://")
        .or_else(|| raw.strip_prefix("http://"))
        .unwrap_or(raw)
}

fn mp4_burn_checkbox(slug: &str, key: &str, label: &str, checked: bool) -> El {
    let id = format!("mp4-burn-{key}-{slug}");
    let mut input = el("input")
        .attr("type", "checkbox")
        .attr("id", &id)
        .attr("data-mp4-burn", key);
    if checked {
        input = input.attr("checked", "");
    }
    el("span")
        .class("mp4-burn-opt")
        .child(input)
        .child(el("label").attr("for", &id).text(label))
}

/// The `.sim-export-bar` container with its `data-mp4-*` page metadata.
fn mp4_bar_shell(
    slug: &str,
    title: &str,
    canvas_selector: &str,
    hud_selectors: &str,
    meta: &Mp4ExportMeta<'_>,
) -> El {
    let mut bar = el("div")
        .class("sim-export-bar")
        .attr("data-mp4-export-bar", "")
        .attr("data-mp4-slug", slug)
        .attr("data-mp4-title", title)
        .attr("data-mp4-canvas", canvas_selector)
        .attr("data-mp4-hud-selectors", hud_selectors)
        .attr("data-mp4-url", strip_url_scheme(meta.url));
    if !meta.math.trim().is_empty() {
        bar = bar.attr("data-mp4-math", meta.math.trim());
    }
    if !meta.static_contract.trim().is_empty() {
        bar = bar.attr("data-mp4-static-contract", meta.static_contract.trim());
    }
    if !meta.code_link.trim().is_empty() {
        bar = bar.attr(
            "data-mp4-code-link",
            strip_url_scheme(meta.code_link.trim()),
        );
    }
    bar
}

/// The collapsed Overlays panel: Preset select and the five burn-in checkboxes.
fn mp4_burnins(slug: &str, preset_id: &str) -> El {
    el("details")
        .class("mp4-burnins")
        .attr("data-mp4-burnins", "")
        .child(el("summary").text("Overlays"))
        .child(
            el("div")
                .class("mp4-burnin-panel")
                .child(el("label").attr("for", preset_id).text("Preset"))
                .child(
                    el("select")
                        .attr("id", preset_id)
                        .attr("data-mp4-preset", "")
                        .child(
                            el("option")
                                .attr("value", "marketing")
                                .attr("selected", "")
                                .text("Marketing (URL + Live Telemetry + Code Link)"),
                        )
                        .child(
                            el("option")
                                .attr("value", "learner")
                                .text("Learner (URL + Math + Code Link)"),
                        )
                        .child(el("option").attr("value", "nasa").text(
                            "NASA (URL + Math + Static Contract + Live Telemetry + Code Link)",
                        ))
                        .child(
                            el("option")
                                .attr("value", "clean")
                                .text("Clean (brand wordmark only)"),
                        ),
                )
                .child(
                    el("div")
                        .class("mp4-burnin-checks")
                        .child(mp4_burn_checkbox(slug, "url", "Page URL", true))
                        .child(mp4_burn_checkbox(slug, "math", "Math", false))
                        .child(mp4_burn_checkbox(slug, "static", "Static Contract", false))
                        .child(mp4_burn_checkbox(slug, "dynamic", "Live Telemetry", true))
                        .child(mp4_burn_checkbox(slug, "code", "Code Link", true)),
                ),
        )
}

/// Render the dedicated `.sim-export-bar` wrapping flex row below `.sim-controls`
/// for universal 720p30 MP4 export, with 1440p60 as a selectable quality
/// (`VIDEO-EXPORT-002` / `NASA-ERS-EXPORT-001`).
pub(crate) fn mp4_export_bar(
    slug: &str,
    title: &str,
    canvas_selector: &str,
    hud_selectors: &str,
    meta: Mp4ExportMeta<'_>,
) -> El {
    let dur_id = format!("mp4-dur-{slug}");
    let res_id = format!("mp4-res-{slug}");
    let frame_id = format!("mp4-frame-{slug}");
    let bar = mp4_bar_shell(slug, title, canvas_selector, hud_selectors, &meta);
    bar.child(el("label").attr("for", &dur_id).text("Clip"))
        .child(
            el("select")
                .attr("id", &dur_id)
                .attr("data-mp4-duration", "")
                .child(el("option").attr("value", "5").text("5s"))
                .child(
                    el("option")
                        .attr("value", "10")
                        .attr("selected", "")
                        .text("10s"),
                )
                .child(el("option").attr("value", "15").text("15s"))
                .child(el("option").attr("value", "30").text("30s"))
                .child(el("option").attr("value", "manual").text("Manual")),
        )
        .child(el("label").attr("for", &res_id).text("Quality"))
        .child(
            el("select")
                .attr("id", &res_id)
                .attr("data-mp4-resolution", "")
                .child(
                    el("option")
                        .attr("value", "720p30")
                        .attr("selected", "")
                        .text("720p 30fps"),
                )
                .child(el("option").attr("value", "1440p60").text("1440p 60fps"))
                .child(el("option").attr("value", "4k60").text("4K 60fps"))
                .child(el("option").attr("value", "1080p60").text("1080p 60fps")),
        )
        .child(el("label").attr("for", &frame_id).text("Framing"))
        .child(
            el("select")
                .attr("id", &frame_id)
                .attr("data-mp4-framing", "")
                .child(
                    el("option")
                        .attr("value", "hud")
                        .attr("selected", "")
                        .text("HUD + Watermark"),
                )
                .child(
                    el("option")
                        .attr("value", "full")
                        .text("Full Frame (Watermark Strip)"),
                ),
        )
        .child(mp4_burnins(slug, &format!("mp4-preset-{slug}")))
        .child(
            el("button")
                .attr("type", "button")
                .attr("data-mp4-export-trigger", "")
                .text("Download MP4 (720p30)"),
        )
        .child(
            el("button")
                .attr("type", "button")
                .class("mp4-cancel")
                .attr("data-mp4-cancel", "")
                .attr("hidden", "")
                .text("Cancel"),
        )
        .child(
            el("progress")
                .class("mp4-progress")
                .attr("data-mp4-progress", "")
                .attr("max", "100")
                .attr("value", "0")
                .attr("aria-label", "MP4 export progress")
                .attr("hidden", ""),
        )
        .child(
            el("output")
                .attr("aria-live", "polite")
                .attr("data-mp4-output", "")
                .text("720p30 ready"),
        )
}

fn model_card(m: &ModelEntry) -> El {
    crate::models_page::model_card(m, None)
}

fn game_card(g: &GameEntry) -> El {
    let href = format!("/games/{}/", g.slug);
    el("article")
        .class("card")
        .child(
            el("img")
                .class("poster-img")
                .attr("src", format!("/posters/games/{}.svg", g.slug))
                .attr("alt", format!("{} arcade poster", g.title))
                .attr("width", "640")
                .attr("height", "360")
                .attr("loading", "lazy"),
        )
        .child(
            el("div")
                .class("card-meta")
                .child(el("span").class("badge").text(&g.game_id))
                .child(el("span").class("badge live").text(
                    if g.is_3d() || g.bundle == "dracula3d" {
                        "LIVE WEBGL2"
                    } else {
                        "LIVE CANVAS2D"
                    },
                )),
        )
        .child(el("h3").child(el("a").attr("href", &href).text(&g.title)))
        .child(el("p").class("muted").text(&g.summary))
}

fn sim_card(s: &SimulationEntry) -> El {
    let href = format!("/simulations/{}/", s.slug);
    let badge_cls = if s.bundle == "static" {
        "badge"
    } else {
        "badge live"
    };
    let badge_lbl = match (s.bundle.as_str(), s.preset.as_str()) {
        ("static", _) => "CONTRACT + POSTER",
        ("sim" | "agents" | "cloud", _)
        | ("aero", "rocket_ascent_3d" | "boids_swarm_3d")
        | ("tierb", "ligand_docking_3d" | "bouncing_ball_3d")
        | ("chaos", "keplerian_j2" | "figure_eight" | "lorenz") => "LIVE WEBGL2",
        (b, _) if b.starts_with("sim3d-pack-") => "LIVE WEBGL2",
        _ => "LIVE WASM",
    };
    el("article")
        .class("card")
        .child(
            el("img")
                .class("poster-img")
                .attr("src", format!("/posters/simulations/{}.svg", s.slug))
                .attr("alt", format!("{} simulation poster", s.title))
                .attr("width", "640")
                .attr("height", "360")
                .attr("loading", "lazy"),
        )
        .child(
            el("div")
                .class("card-meta")
                .child(el("span").class("badge").text(&s.experiment_id))
                .child(el("span").class(badge_cls).text(badge_lbl)),
        )
        .child(el("h3").child(el("a").attr("href", &href).text(&s.title)))
        .child(el("p").class("muted").text(&s.summary))
}

fn solution_card(s: &SolutionEntry) -> El {
    let href = format!("/solutions/{}/", s.slug);
    el("article")
        .class("card")
        .child(
            el("img")
                .class("poster-img")
                .attr("src", format!("/posters/solutions/{}.svg", s.slug))
                .attr("alt", format!("{} verified solution poster", s.title))
                .attr("width", "640")
                .attr("height", "360")
                .attr("loading", "lazy"),
        )
        .child(
            el("div")
                .class("card-meta")
                .child(el("span").class("badge").text(&s.solution_id))
                .child(el("span").class("badge live").text(&s.tool)),
        )
        .child(el("h3").child(el("a").attr("href", &href).text(&s.title)))
        .child(el("p").class("muted").text(&s.summary))
}

fn cheatsheet_card(s: &CheatSheetEntry) -> El {
    let href = format!("/cheatsheets/{}/", s.slug);
    el("article")
        .class("card")
        .child(
            el("img")
                .class("poster-img")
                .attr("src", format!("/posters/cheatsheets/{}.svg", s.slug))
                .attr("alt", format!("{} cheat sheet preview", s.title))
                .attr("width", "640")
                .attr("height", "360")
                .attr("loading", "lazy"),
        )
        .child(
            el("div")
                .class("card-meta")
                .child(el("span").class("badge").text(&s.sheet_id))
                .child(el("span").class("badge live").text(&s.category)),
        )
        .child(el("h3").child(el("a").attr("href", &href).text(&s.title)))
        .child(el("p").class("muted").text(&s.summary))
}

fn math_card(m: &MathEntry) -> El {
    let href = format!("/math/{}/", m.slug);
    let badge_lbl = if m.bundle == "math2" {
        "LIVE WEBGL2"
    } else {
        "LIVE PROOF WASM"
    };
    el("article")
        .class("card")
        .child(
            el("img")
                .class("poster-img")
                .attr("src", format!("/posters/math/{}.svg", m.slug))
                .attr("alt", format!("{} visual proof poster", m.title))
                .attr("width", "640")
                .attr("height", "360")
                .attr("loading", "lazy"),
        )
        .child(
            el("div")
                .class("card-meta")
                .child(el("span").class("badge").text(&m.math_id))
                .child(el("span").class("badge live").text(badge_lbl)),
        )
        .child(el("h3").child(el("a").attr("href", &href).text(&m.title)))
        .child(el("p").class("muted").text(&m.summary))
}

fn terminal_card(t: &TerminalEntry) -> El {
    let href = format!("/terminals/{}/", t.slug);
    el("article")
        .class("card")
        .child(
            el("img")
                .class("poster-img")
                .attr("src", format!("/posters/terminals/{}.svg", t.slug))
                .attr("alt", format!("{} terminal loop poster", t.title))
                .attr("width", "640")
                .attr("height", "360")
                .attr("loading", "lazy"),
        )
        .child(
            el("div")
                .class("card-meta")
                .child(el("span").class("badge").text(&t.tool))
                .child(el("span").class("badge live").text("LIVE TERMSIM")),
        )
        .child(el("h3").child(el("a").attr("href", &href).text(&t.title)))
        .child(el("p").class("muted").text(format!("$ {}", t.command)))
}

fn featured_terminals_section(c: &Content) -> El {
    let cards: Vec<El> = c.terminals.iter().map(terminal_card).collect();
    el("section")
        .attr("id", "featured-terminals")
        .child(el("h2").text("OSS Terminal Loops (Canvas2D + WASM)"))
        .child(el("p").class("lede").text(format!(
            "{} grounded Sovereign AI Stack CLI sessions replayed deterministically in Rust+WASM with SHA-256 transcript digests and accessible <pre> fallbacks.",
            c.terminals.len()
        )))
        .child(el("div").class("grid").children(cards))
        .child(
            el("div").class("actions").child(
                el("a")
                    .class("button")
                    .attr("href", "/terminals/")
                    .text(format!("View all {} terminal loops", c.terminals.len())),
            ),
        )
}

fn finance_card(f: &FinanceEntry) -> El {
    el("article")
        .class("card")
        .child(
            el("img")
                .class("poster-img")
                .attr("src", format!("/posters/finance/{}.svg", f.slug))
                .attr("alt", format!("{} financial simulation poster", f.title))
                .attr("width", "640")
                .attr("height", "360")
                .attr("loading", "lazy"),
        )
        .child(
            el("span")
                .class("badge")
                .text(format!("{} // {}", f.finance_id, f.license_spdx)),
        )
        .child(
            el("h3").child(
                el("a")
                    .attr("href", format!("/finance/{}/", f.slug))
                    .text(&f.title),
            ),
        )
        .child(el("p").class("muted").text(&f.summary))
}

/// Render the homepage `/index.html`.
pub fn home_page(c: &Content) -> El {
    let featured_models: Vec<El> = c
        .models
        .iter()
        .filter(|m| m.featured)
        .map(model_card)
        .collect();
    let featured_sims: Vec<El> = c
        .simulations
        .iter()
        .filter(|s| s.featured)
        .map(sim_card)
        .collect();
    let featured_solutions: Vec<El> = c
        .solutions
        .iter()
        .filter(|s| s.featured)
        .map(solution_card)
        .collect();
    let featured_sheets: Vec<El> = c
        .cheatsheets
        .iter()
        .filter(|s| s.featured)
        .map(cheatsheet_card)
        .collect();
    let featured_math: Vec<El> = c
        .math
        .iter()
        .filter(|m| m.featured)
        .map(math_card)
        .collect();
    let featured_games: Vec<El> = c
        .games
        .iter()
        .filter(|g| g.featured)
        .map(game_card)
        .collect();
    let featured_finance: Vec<El> = c
        .finance
        .iter()
        .filter(|f| f.featured)
        .map(finance_card)
        .collect();
    let project_cards: Vec<El> = c
        .site
        .project
        .iter()
        .map(|p| {
            el("article")
                .class("card")
                .child(el("span").class("badge").text(&p.badge))
                .child(
                    el("h3").child(
                        el("a")
                            .attr("href", &p.url)
                            .attr("rel", "noopener")
                            .text(&p.name),
                    ),
                )
                .child(el("p").text(&p.tagline))
                .child(el("p").class("muted").text(&p.summary))
        })
        .collect();

    let hero = el("section")
        .attr("id", "hero")
        .child(el("p").class("eyebrow").text(&c.site.hero_eyebrow))
        .child(el("h1").text(&c.site.hero_heading))
        .child(el("p").class("lede").text(&c.site.hero_lede))
        .child(share_menu(
            &c.site.origin,
            &c.site.title,
            "Share interactive.paiml.com",
        ))
        .child(
            el("div")
                .class("actions")
                .child(
                    el("a")
                        .class("button")
                        .attr("href", "/models/")
                        .text(format!("Browse {} .apr Models", c.models.len())),
                )
                .child(
                    el("a")
                        .class("button secondary")
                        .attr("href", "/simulations/")
                        .text(format!("Browse {} Simulations", c.simulations.len())),
                )
                .child(
                    el("a")
                        .class("button secondary")
                        .attr("href", "/games/studio/")
                        .text("Open Game Studio"),
                )
                .child(
                    el("a")
                        .class("button secondary")
                        .attr("href", "/maps/")
                        .text("Explore U.S. Atlas"),
                ),
        );

    let stack = el("section")
        .attr("id", "projects")
        .child(el("h2").text("Sovereign AI Stack Projects"))
        .child(el("div").class("grid").children(project_cards));

    let models_sec = el("section")
        .attr("id", "featured-models")
        .child(el("h2").text("Featured .apr Models"))
        .child(el("p").class("lede").text(&c.site.models_intro))
        .child(el("div").class("grid").children(featured_models))
        .child(
            el("div").class("actions").child(
                el("a")
                    .class("button")
                    .attr("href", "/models/")
                    .text(format!("View all {} .apr models", c.models.len())),
            ),
        );

    let sims_sec = el("section")
        .attr("id", "featured-simulations")
        .child(el("h2").text("Featured Reproducible Simulations"))
        .child(el("p").class("lede").text(&c.site.sims_intro))
        .child(el("div").class("grid").children(featured_sims))
        .child(
            el("div").class("actions").child(
                el("a")
                    .class("button")
                    .attr("href", "/simulations/")
                    .text(format!("View all {} simulations", c.simulations.len())),
            ),
        );

    let sols_sec = el("section")
        .attr("id", "featured-solutions")
        .child(el("h2").text("Verified Open Source Solutions"))
        .child(el("p").class("lede").text(format!(
            "{} receipt-backed Sovereign Stack solutions across bashrs, pmat, pv (aprender-contracts), depyler, xpile, and forjar.",
            c.solutions.len()
        )))
        .child(el("div").class("grid").children(featured_solutions))
        .child(
            el("div").class("actions").child(
                el("a")
                    .class("button")
                    .attr("href", "/solutions/")
                    .text(format!("View all {} verified solutions", c.solutions.len())),
            ),
        );

    let sheets_sec = el("section")
        .attr("id", "featured-cheatsheets")
        .child(el("h2").text("Verified Cheat Sheets"))
        .child(el("p").class("lede").text(format!(
            "{} contract-backed cheat sheets from paiml/cheatsheets with runnable companion code, sheet.contract.toml rules, and SHA-256 receipts.",
            c.cheatsheets.len()
        )))
        .child(el("div").class("grid").children(featured_sheets))
        .child(
            el("div").class("actions").child(
                el("a")
                    .class("button")
                    .attr("href", "/cheatsheets/")
                    .text(format!("View all {} verified cheat sheets", c.cheatsheets.len())),
            ),
        );

    let math_sec = el("section")
        .attr("id", "featured-math")
        .child(el("h2").text("Mathematical Breakthroughs & Live Proofs"))
        .child(el("p").class("lede").text(format!(
            "{} landmark mathematical breakthroughs (Aperiodic Monotile, PFR in Lean 4, Busy Beaver BB(5), E8 Sphere Packing, AlphaTensor 4x4 Rank-47, Score-Based Diffusion SDE + W2 OT) paired with live Rust+WASM visualizations and native MathML.",
            c.math.len()
        )))
        .child(el("div").class("grid").children(featured_math))
        .child(
            el("div").class("actions").child(
                el("a")
                    .class("button")
                    .attr("href", "/math/")
                    .text(format!("Explore all {} math breakthroughs", c.math.len())),
            ),
        );

    let games_sec = el("section")
        .attr("id", "featured-games")
        .child(el("h2").text("Classic Arcade Games (Rust + WASM)"))
        .child(el("p").class("lede").text(format!(
            "{} mathematically verified classic arcade games built in zero-JS Rust+WASM with deterministic AI attract mode, scoped keyboard focus, and falsifiable geometry & dynamics contracts.",
            c.games.len()
        )))
        .child(el("div").class("grid").children(featured_games))
        .child(
            el("div").class("actions").child(
                el("a")
                    .class("button")
                    .attr("href", "/games/")
                    .text(format!("Play all {} arcade games", c.games.len())),
            ),
        );

    let maps_sec = el("section")
        .attr("id", "featured-maps")
        .child(el("h2").text("Interactive Maps & Geospatial Atlases"))
        .child(el("p").class("lede").text("Pure-Rust WASM AlbersUsa hex choropleth exploring 8 U.S. Federal Public Domain (US-Gov-PD) economic, energy, and climate lenses across 50 states + DC (2000-2024)."))
        .child(
            el("div").class("grid").child(
                el("article")
                    .class("card")
                    .child(
                        el("img")
                            .class("poster-img")
                            .attr("src", "/posters/maps/us-economic-atlas.svg")
                            .attr("alt", "U.S. Economic Atlas hex choropleth preview")
                            .attr("width", "640")
                            .attr("height", "360")
                            .attr("loading", "lazy"),
                    )
                    .child(
                        el("div")
                            .class("card-meta")
                            .child(el("span").class("badge").text("APR-MAP-001"))
                            .child(el("span").class("badge live").text("LIVE CANVAS2D"))
                            .child(el("span").class("badge").text("US-Gov-PD")),
                    )
                    .child(
                        el("h3").child(
                            el("a")
                                .attr("href", "/maps/us-economic-atlas/")
                                .text("U.S. Economic Atlas (2000-2024)"),
                        ),
                    )
                    .child(el("p").class("muted").text("8 federal lenses (Census, BLS, EIA, NOAA) with 3-layer offscreen ImageData compositing, OKLab palettes, and cryptographic data lineage.")),
            ),
        )
        .child(
            el("div").class("actions").child(
                el("a")
                    .class("button")
                    .attr("href", "/maps/")
                    .text("Explore Maps gallery"),
            ),
        );

    let finance_sec = el("section")
        .attr("id", "featured-finance")
        .child(el("h2").text("Financial Simulations (Rust + WASM)"))
        .child(el("p").class("lede").text(format!(
            "{} financial simulations with math you can check and break. Some use recorded public series. Others use approximate or synthetic values. Each page says which.",
            c.finance.len()
        )))
        .child(el("div").class("grid").children(featured_finance))
        .child(
            el("div").class("actions").child(
                el("a")
                    .class("button")
                    .attr("href", "/finance/")
                    .text(format!(
                        "Explore all {} financial simulations",
                        c.finance.len()
                    )),
            ),
        );

    let ecosystem = el("section")
        .attr("id", "ecosystem")
        .child(el("h2").text("Related Learning & Research Hubs"))
        .child(
            el("div")
                .class("actions")
                .child(
                    el("a")
                        .class("button secondary")
                        .attr("href", &c.site.crosslink_courses_url)
                        .attr("rel", "noopener")
                        .text(&c.site.crosslink_courses_label),
                )
                .child(
                    el("a")
                        .class("button secondary")
                        .attr("href", &c.site.crosslink_sims_url)
                        .attr("rel", "noopener")
                        .text(&c.site.crosslink_sims_label),
                ),
        );

    let main = el("main")
        .attr("id", "main")
        .class("wrap")
        .child(hero)
        .child(stack)
        .child(models_sec)
        .child(sims_sec)
        .child(sols_sec)
        .child(sheets_sec)
        .child(math_sec)
        .child(games_sec)
        .child(featured_terminals_section(c))
        .child(maps_sec)
        .child(finance_sec)
        .child(crate::notebooks_page::featured_notebooks_section(c))
        .child(ecosystem);

    shell(
        c,
        &c.site.origin,
        &c.site.title,
        &c.site.description,
        None,
        main,
    )
}

/// Render `/simulations/index.html` with 0 scripts and collapsible `<details class="group">`.
pub fn simulations_index_page(c: &Content) -> El {
    let url = format!("{}simulations/", c.site.origin);
    let count = c.simulations.len();
    let title = format!("Reproducible Simulations ({count}) — {}", c.site.site_name);
    let pills = el("div")
        .class("pills")
        .children(SIM_DOMAINS.iter().map(|(key, label)| {
            let count = c.simulations.iter().filter(|s| s.domain == *key).count();
            el("a")
                .attr("href", format!("#domain-{key}"))
                .text(format!("{label} ({count})"))
        }));

    let groups = SIM_DOMAINS.iter().enumerate().map(|(idx, (key, label))| {
        let items: Vec<&SimulationEntry> =
            c.simulations.iter().filter(|s| s.domain == *key).collect();
        let mut details = el("details").class("group");
        if idx == 0 {
            details = details.attr("open", "");
        }
        el("div")
            .class("group-block")
            .attr("id", format!("domain-{key}"))
            .child(el("h2").text(*label))
            .child(
                details
                    .child(el("summary").text(format!(
                        "Expand {} {} simulations",
                        items.len(),
                        label
                    )))
                    .child(
                        el("div")
                            .class("grid")
                            .children(items.into_iter().map(sim_card)),
                    ),
            )
    });

    let main = el("main").attr("id", "main").class("wrap").child(
        el("section")
            .child(
                el("p")
                    .class("eyebrow")
                    .text(format!("CATALOG // {count} REPRODUCIBLE SIMULATIONS")),
            )
            .child(el("h1").text("Reproducible Simulations"))
            .child(el("p").class("lede").text(&c.site.sims_intro))
            .child(share_menu(&url, &title, "Share Simulations Catalog"))
            .child(pills)
            .children(groups),
    );
    shell(c, &url, &title, &c.site.sims_intro, None, main)
}

fn live_controls(s: &SimulationEntry) -> El {
    let is_sim = s.bundle == "sim";
    let presets = if is_sim {
        ORBITAL_PRESETS
    } else {
        DEMO_PRESETS
    };
    let select_preset = el("select")
        .attr("id", "sim-preset")
        .attr("data-sim-action", "preset")
        .children(presets.iter().map(|(val, lbl)| {
            let opt = el("option").attr("value", *val).text(*lbl);
            if *val == s.preset {
                opt.attr("selected", "")
            } else {
                opt
            }
        }));
    let speeds: &[(&str, &str, bool)] = if is_sim {
        &[
            ("6", "0.5x", false),
            ("12", "1x", true),
            ("24", "2x", false),
            ("48", "4x", false),
        ]
    } else {
        &[
            ("1", "0.5x", false),
            ("2", "1x", true),
            ("4", "2x", false),
            ("8", "4x", false),
            ("12", "6x", false),
        ]
    };
    let select_speed = el("select")
        .attr("id", "sim-speed")
        .attr("data-sim-action", "speed")
        .children(speeds.iter().map(|(val, lbl, sel)| {
            let opt = el("option").attr("value", *val).text(*lbl);
            if *sel {
                opt.attr("selected", "")
            } else {
                opt
            }
        }));
    let zoom_in = is_sim.then(|| {
        el("button")
            .attr("type", "button")
            .attr("data-sim-action", "zoom-in")
            .text("Zoom +")
    });
    let zoom_out = is_sim.then(|| {
        el("button")
            .attr("type", "button")
            .attr("data-sim-action", "zoom-out")
            .text("Zoom -")
    });
    el("div")
        .class("sim-controls")
        .child(
            el("button")
                .attr("type", "button")
                .attr("data-sim-action", "toggle-play")
                .attr("aria-pressed", "true")
                .text("Pause"),
        )
        .child(
            el("button")
                .attr("type", "button")
                .attr("data-sim-action", "reset")
                .text("Reset"),
        )
        .child(el("label").attr("for", "sim-preset").text("Preset"))
        .child(select_preset)
        .child(el("label").attr("for", "sim-speed").text("Speed"))
        .child(select_speed)
        .maybe_child(zoom_in)
        .maybe_child(zoom_out)
}

fn live_readouts(s: &SimulationEntry) -> El {
    el("div")
        .class("sim-readouts")
        .attr("aria-live", "polite")
        .child(
            el("p")
                .text("Step / Days: ")
                .child(el("span").attr("data-sim-readout", "sim-days").text("0.0")),
        )
        .child(
            el("p").text("Energy drift: ").child(
                el("span")
                    .attr("data-sim-readout", "energy-drift")
                    .text("0.00e0"),
            ),
        )
        .child(
            el("p").text("Momentum drift: ").child(
                el("span")
                    .attr("data-sim-readout", "angular-momentum-drift")
                    .text("0.00e0"),
            ),
        )
        .child(
            el("p")
                .text("Seed: ")
                .child(el("span").text(s.seed.to_string())),
        )
}

fn fullscreen_button() -> El {
    el("button")
        .attr("type", "button")
        .attr("data-sim-fullscreen", "")
        .attr("aria-pressed", "false")
        .text("Fullscreen")
}

fn touch_key_button(class_name: &str, key: &str, label: &str, symbol: &str) -> El {
    el("button")
        .attr("type", "button")
        .class(class_name)
        .attr("data-touch-key", key)
        .attr("aria-label", label)
        .text(symbol)
}

fn touch_arcade_pad(
    action_sym: &str,
    action_aria: &str,
    extra_action: Option<(&str, &str, &str, &str)>,
) -> El {
    let mut actions = el("div").class("touch-actions").child(touch_key_button(
        "touch-fire",
        "Space",
        action_aria,
        action_sym,
    ));
    if let Some((cls, key, sym, aria)) = extra_action {
        actions = actions.child(touch_key_button(cls, key, aria, sym));
    }
    el("div")
        .class("touch-pad")
        .attr("data-touch-pad", "")
        .attr("role", "group")
        .attr("aria-label", "Touch controls")
        .child(
            el("div")
                .class("touch-dpad")
                .child(touch_key_button("touch-up", "ArrowUp", "Move up", "^"))
                .child(touch_key_button(
                    "touch-left",
                    "ArrowLeft",
                    "Move left",
                    "<",
                ))
                .child(touch_key_button(
                    "touch-down",
                    "ArrowDown",
                    "Move down",
                    "v",
                ))
                .child(touch_key_button(
                    "touch-right",
                    "ArrowRight",
                    "Move right",
                    ">",
                )),
        )
        .child(actions)
}

const DEFAULT_APR_SPECS: &[(&str, &str)] = &[
    (
        "frogger_2d",
        "lane_speed=2.20\nmin_safe_gap=2.40\nhop_cooldown=0.12\nlives=3",
    ),
    (
        "pac_maze_2d",
        "policy_w0=3.20\npolicy_bias=0.25\nastar_weight=1.00\nghost_speed=4.20\nlives=3",
    ),
    (
        "missile_command_2d",
        "blast_radius=36.00\ninterceptor_speed=260.00\nenemy_speed=48.00\nwave_missiles=10",
    ),
    (
        "centipede_2d",
        "centipede_speed=8.00\nlink_stride=1\nmushroom_count=24\nbolt_speed=22.00\nlives=3",
    ),
    (
        "flappy_physics_2d",
        "gravity=980.00\nflap_impulse=340.00\npipe_gap=112.00\npipe_speed=155.00\nlives=3",
    ),
    (
        "galaga_2d",
        "dive_speed=135.00\ndive_span=110.00\ndive_max_y=286.00\nshot_cap=2\nlives=3",
    ),
    (
        "coupled_oscillators_2d",
        "k=4.000\nkc=0.350\nm=1.000\nc=0.000\ne0=2.175",
    ),
    (
        "game_of_life_2d",
        "born_mask=8\nsurvive_mask=12\ntick_hz=12\ngrid_w=48\ngrid_h=28",
    ),
    (
        "mdp_value_iteration",
        "gamma=0.900\nslip_prob=0.200\nstep_cost=-0.040\ngoal_reward=1.000\nsweeps_hz=6",
    ),
    (
        "pid_inverted_pendulum",
        "kp=42.00\nki=2.50\nkd=10.50\npolicy_w0=3.20\npolicy_bias=0.00",
    ),
    (
        "wave_equation_2d",
        "c=12.000\ndt=0.0400\ndx=1.000\ndamping=0.005\nmax_energy=40.000",
    ),
    (
        "reaction_diffusion_gs",
        "f=0.0545\nk=0.0620\ndu=0.1600\ndv=0.0800\ndt=1.000",
    ),
    (
        "grid_2048",
        "spawn_base=2\nmerge_ratio=2\nfour_prob=0.10\ntarget_tile=2048\nai_hz=6.00",
    ),
    (
        "minesweeper_2d",
        "cols=12\nrows=9\nmine_count=16\nclue_offset=0\nai_hz=5.00",
    ),
    (
        "brachistochrone_lab",
        "gravity=9.810\nspan_x=5.000\ndrop_y=2.500\ncurvature=1.000\nfriction=0.000",
    ),
    (
        "mandelbrot_zoom",
        "escape_radius=4.000\ncenter_x=-0.550\ncenter_y=0.000\nzoom=1.000\nmax_iter=64",
    ),
    (
        "tower_defense_2d",
        "tower_dps=12.00\nmax_dps_budget=72.00\ntower_cost=25\nblock_exit=0\nai_hz=4.00",
    ),
    (
        "astar_dijkstra_lab",
        "w=1.000\nstep_cost=1.000\nmud_cost=4.000\nsteps_hz=18.000\nmax_expansions=200",
    ),
    (
        "pinball_2d",
        "restitution=0.90\ngravity=420.00\nbumper_radius=18.00\nmax_ball_speed=520.00\nflipper_omega=16.00",
    ),
    (
        "epidemic_seir_spatial",
        "beta=0.720\nsigma=0.320\ngamma=0.140\ndiff=0.180\ndt=0.250",
    ),
    (
        "heat_runner_2d",
        "diffusion=0.20\ncooling=0.03\nburn=0.60\nsource_heat=0.10",
    ),
    (
        "heat_equation_2d",
        "alpha=0.180\ndt=0.500\ndx=1.000\nt_min=0.000\nt_max=100.000",
    ),
    (
        "raymarch_sdf_3d",
        "step_mult=0.900\nradius=0.900\nblend=0.400\nspin=0.600",
    ),
];

fn default_apr_spec(preset: &str) -> &'static str {
    DEFAULT_APR_SPECS
        .iter()
        .find_map(|&(k, v)| (k == preset).then_some(v))
        .unwrap_or("")
}

fn apr_editor(spec: &str, fix_label: &str) -> El {
    el("details")
        .class("apr-editor")
        .attr("data-apr-editor", "")
        .child(el("summary").text("Editable APR Contract (key=value)"))
        .child(
            el("div")
                .class("apr-editor-body")
                .child(
                    el("label")
                        .attr("for", "apr-spec")
                        .text("Model Parameters (key=value)"),
                )
                .child(
                    el("textarea")
                        .attr("id", "apr-spec")
                        .attr("data-apr-spec", "")
                        .attr("rows", "5")
                        .text(spec),
                )
                .child(
                    el("div").class("apr-editor-actions").child(
                        el("button")
                            .attr("type", "button")
                            .attr("data-apr-fix", "")
                            .text(fix_label),
                    ),
                )
                .child(
                    el("label")
                        .attr("for", "apr-share-url")
                        .text("Shareable Parameter Hash (#p=...)"),
                )
                .child(
                    el("input")
                        .attr("id", "apr-share-url")
                        .attr("type", "text")
                        .attr("readonly", "")
                        .attr("data-apr-share-url", "")
                        .attr("value", ""),
                ),
        )
}

fn wave1_controls(s: &SimulationEntry) -> El {
    let action_btn = match s.bundle.as_str() {
        "agents" => el("button")
            .attr("type", "button")
            .attr("data-sim-inject-fail", "")
            .text("Inject Hydrogen Finding"),
        "cloud" => el("button")
            .attr("type", "button")
            .attr("data-sim-failover", "")
            .text("Trip AZ-1c Failover"),
        _ => el("button")
            .attr("type", "button")
            .attr("data-sim-scenario", "")
            .text("Cycle Scenario"),
    };
    let controls = el("div")
        .class("sim-controls")
        .child(
            el("button")
                .attr("type", "button")
                .attr("data-sim-toggle", "")
                .attr("aria-pressed", "true")
                .text("Pause"),
        )
        .child(
            el("button")
                .attr("type", "button")
                .attr("data-sim-reset", "")
                .text("Reset"),
        )
        .child(action_btn);
    if s.preset == "rocket_ascent_3d" {
        controls.child(
            el("button")
                .attr("type", "button")
                .attr("data-sim-speed", "")
                .text("Speed: 1x"),
        )
    } else {
        controls
    }
}

fn wave1_readouts(s: &SimulationEntry) -> El {
    el("div")
        .class("sim-readouts")
        .attr("aria-live", "polite")
        .child(
            el("p")
                .text("Steps: ")
                .child(el("span").attr("data-sim-steps", "").text("0")),
        )
        .child(
            el("p")
                .text("Invariant: ")
                .child(el("span").attr("data-sim-invariant", "").text("OK")),
        )
        .child(
            el("p")
                .text("Metric: ")
                .child(el("span").attr("data-sim-metric", "").text("0.0")),
        )
        .child(
            el("p")
                .text("Seed: ")
                .child(el("span").text(s.seed.to_string())),
        )
}

fn simulation_stage_canvas(s: &SimulationEntry, poster_src: &str, apr_sha: Option<&str>) -> El {
    let mut canvas = el("canvas")
        .attr("data-sim-canvas", "")
        .attr("data-sim-preset", &s.preset)
        .attr("data-sim-seed", s.seed.to_string())
        .attr("width", "960")
        .attr("height", "540")
        .attr("role", "img")
        .attr("aria-label", format!("{} interactive canvas", s.title));
    if let Some(blob) = s.apr_blob.as_deref() {
        canvas = canvas.attr("data-apr-url", format!("/games-apr/{blob}"));
    }
    if let Some(sha) = apr_sha {
        canvas = canvas.attr("data-apr-sha256", sha);
    }
    el("div").class("sim-stage").child(canvas).child(
        el("div")
            .class("sim-poster")
            .attr("data-sim-poster", "")
            .child(
                el("img")
                    .class("poster-img")
                    .attr("src", poster_src)
                    .attr("alt", format!("{} poster preview", s.title))
                    .attr("width", "640")
                    .attr("height", "360"),
            ),
    )
}

fn simulation_stage_controls(s: &SimulationEntry, is_wave: bool, is_sim_pack: bool) -> El {
    if !is_wave {
        return live_controls(s);
    }
    let controls = wave1_controls(s);
    if is_sim_pack {
        controls.child(fullscreen_button())
    } else {
        controls
    }
}

fn simulation_stage_editor(s: &SimulationEntry) -> El {
    let fix_label = if s.apr_blob.is_some() {
        "Fix .apr Policy & Contract"
    } else {
        "Project to Verified Manifold"
    };
    apr_editor(default_apr_spec(&s.preset), fix_label)
}

fn is_pack_stage(bundle: &str) -> bool {
    bundle.starts_with("sim-pack-")
        || bundle.starts_with("sim3d-pack-")
        || bundle.starts_with("finance-pack-")
}

fn sim_share_url_field(id: &str) -> El {
    el("div")
        .class("apr-editor-body")
        .child(
            el("label")
                .attr("for", id)
                .text("Shareable sim-state-v1 Hash (#s=...)"),
        )
        .child(
            el("input")
                .attr("id", id)
                .attr("type", "text")
                .attr("readonly", "")
                .attr("data-sim-share-url", "")
                .attr("value", ""),
        )
}

fn webos_workbench() -> El {
    const PRESETS: &[(&str, &str)] = &[
        ("0", "cat /var/log/access.log | grep 500 | wc -l"),
        ("1", "yes | head -n 5"),
        ("2", "Fork Bomb (:(){ :|:& };:)"),
        ("3", "512 MB VFS Bomb (dd)"),
        ("4", "Pipe Deadlock"),
    ];
    let preset_row = el("div")
        .class("sim-controls")
        .children(PRESETS.iter().map(|&(idx, lbl)| {
            el("button")
                .attr("type", "button")
                .attr("data-webos-preset", idx)
                .text(lbl)
        }));
    let cmd_row = el("div")
        .class("sim-controls")
        .child(el("label").attr("for", "webos-cmd").text("POSIX Shell"))
        .child(
            el("input")
                .attr("id", "webos-cmd")
                .attr("type", "text")
                .attr("data-webos-cmd", "")
                .attr("value", "cat /var/log/access.log | grep 500 | wc -l"),
        )
        .child(
            el("button")
                .attr("type", "button")
                .attr("data-webos-run", "")
                .text("Run"),
        );
    el("div")
        .class("studio-pane")
        .child(preset_row)
        .child(cmd_row)
        .child(
            el("pre")
                .class("code-block")
                .attr("data-webos-terminal", "")
                .text("Glass Kernel shell ready."),
        )
        .child(sim_share_url_field("webos-share-url"))
}

fn k8s_workbench() -> El {
    const ACTIONS: &[(&str, &str)] = &[
        ("0", "3x Traffic Surge (HPA)"),
        ("1", "Zero-Drop Rolling Update"),
        ("2", "Inject OOMKill Cascade"),
        ("3", "PDB Eviction Deadlock"),
        ("4", "GPU Gang Schedule (4x GPU)"),
    ];
    let row = el("div")
        .class("sim-controls")
        .children(ACTIONS.iter().map(|&(idx, lbl)| {
            el("button")
                .attr("type", "button")
                .attr("data-k8s-action", idx)
                .text(lbl)
        }));
    el("div")
        .class("studio-pane")
        .child(row)
        .child(
            el("pre")
                .class("code-block")
                .attr("data-k8s-log", "")
                .text("Living Rack control loop ready."),
        )
        .child(sim_share_url_field("k8s-share-url"))
}

fn mlops_select_field(id: &str, attr: &'static str, label: &str, options: &[(&str, &str)]) -> El {
    let sel = el("select").attr("id", id).attr(attr, "").children(
        options
            .iter()
            .map(|&(val, txt)| el("option").attr("value", val).text(txt)),
    );
    el("div")
        .class("studio-field")
        .child(el("label").attr("for", id).text(label))
        .child(sel)
}

fn mlops_controls_grid() -> El {
    const MODELS: &[(&str, &str)] = &[
        ("qwen2.5-7b", "Qwen2.5-7B (GQA 28/4, V=152k)"),
        ("qwen2.5-32b", "Qwen2.5-32B (GQA 40/8, V=152k)"),
        ("qwen2.5-72b", "Qwen2.5-72B (GQA 64/8, V=152k)"),
        ("llama-3.1-8b", "Llama-3.1-8B (GQA 32/8, V=128k)"),
        ("llama-3.1-70b", "Llama-3.1-70B (GQA 64/8, V=128k)"),
        ("deepseek-v3", "DeepSeek-V3 (671B/37B MoE+MLA)"),
        ("mistral-7b-v0.3", "Mistral-7B-v0.3 (GQA 32/8)"),
        ("mixtral-8x7b", "Mixtral-8x7B (46.7B/12.9B MoE)"),
        ("gemma-2-9b", "Gemma-2-9B (Sliding+Global)"),
        ("whisper-large-v3", "Whisper-large-v3 (1.55B)"),
    ];
    const GPUS: &[(&str, &str)] = &[
        ("a100-80gb", "NVIDIA A100 80GB SXM (79.15 GiB)"),
        ("h100-80gb", "NVIDIA H100 80GB SXM (79.15 GiB)"),
        ("h200-141gb", "NVIDIA H200 141GB SXM"),
        ("b200-192gb", "NVIDIA B200 192GB SXM"),
        ("rtx-4090", "NVIDIA RTX 4090 (24 GiB)"),
        ("m4-max-128gb", "Apple M4 Max 128GB (96 GiB wired)"),
        ("m3-ultra-192gb", "Apple M3 Ultra 192GB (144 GiB wired)"),
    ];
    const METHODS: &[(&str, &str)] = &[
        ("qlora", "QLoRA (NF4 Double-Quant + BF16 Embed)"),
        ("lora", "LoRA (r=16 All-Linear)"),
        ("full-ft", "Full Fine-Tune (AMP AdamW 16 B/p)"),
        ("dpo", "DPO (Zero-Copy LoRA Ref)"),
    ];
    const QUANTS: &[(&str, &str)] = &[
        ("q4_k_m", "Q4_K_M (4.89 bpp)"),
        ("bf16", "BF16 (16.0 bpp)"),
        ("fp8", "FP8 (8.0 bpp)"),
        ("q8_0", "Q8_0 (8.5 bpp)"),
        ("iq4_xs", "IQ4_XS (4.25 bpp)"),
    ];
    const SHARDS: &[(&str, &str)] = &[
        ("zero3", "ZeRO-3 / FSDP"),
        ("zero2", "ZeRO-2"),
        ("zero1", "ZeRO-1"),
        ("none", "None (Single GPU)"),
    ];
    const BATCHES: &[(&str, &str)] =
        &[("4", "4"), ("1", "1"), ("2", "2"), ("8", "8"), ("16", "16")];
    const SEQS: &[(&str, &str)] = &[
        ("4096", "4096"),
        ("2048", "2048"),
        ("8192", "8192"),
        ("32768", "32768"),
    ];
    const DPS: &[(&str, &str)] = &[
        ("1", "1 GPU"),
        ("2", "2 GPUs"),
        ("4", "4 GPUs"),
        ("8", "8 GPUs"),
        ("16", "16 GPUs"),
    ];

    el("div")
        .class("studio-sliders")
        .child(mlops_select_field(
            "mlops-model",
            "data-mlops-model",
            "Open-Weight Model (10)",
            MODELS,
        ))
        .child(mlops_select_field(
            "mlops-gpu",
            "data-mlops-gpu",
            "GPU Target (7)",
            GPUS,
        ))
        .child(mlops_select_field(
            "mlops-method",
            "data-mlops-method",
            "Training Method",
            METHODS,
        ))
        .child(mlops_select_field(
            "mlops-quant",
            "data-mlops-quant",
            "Inference Quant",
            QUANTS,
        ))
        .child(mlops_select_field(
            "mlops-shard",
            "data-mlops-shard",
            "Sharding",
            SHARDS,
        ))
        .child(mlops_select_field(
            "mlops-batch",
            "data-mlops-batch",
            "Micro-Batch",
            BATCHES,
        ))
        .child(mlops_select_field(
            "mlops-seq",
            "data-mlops-seq",
            "Context Length",
            SEQS,
        ))
        .child(mlops_select_field(
            "mlops-dp",
            "data-mlops-dp",
            "Data Parallel",
            DPS,
        ))
}

fn mlops_workbench() -> El {
    const EXPORTS: &[(&str, &str)] = &[
        ("accelerate", "HF accelerate_config.yaml"),
        ("trl", "trl SFTConfig / LoraConfig (Python)"),
        ("vllm", "vllm serve CLI Command"),
        ("entrenar", "Training settings summary (TOML)"),
        ("k8s", "Kubernetes GPU Job YAML"),
        ("receipt", "SHA-256 FinOps Receipt (.md)"),
        ("classic", "Classic MLOps: Eval Leakage & Feature Store"),
    ];
    let hf_details = el("details")
        .class("apr-editor")
        .child(el("summary").text("Paste Custom Hugging Face config.json"))
        .child(
            el("div")
                .class("apr-editor-body")
                .child(el("label").attr("for", "mlops-hf-json").text("HF config.json Payload"))
                .child(
                    el("textarea")
                        .attr("id", "mlops-hf-json")
                        .attr("data-mlops-hf-json", "")
                        .attr("rows", "4")
                        .text("{\"model_type\":\"qwen2\",\"num_hidden_layers\":28,\"hidden_size\":3584,\"num_attention_heads\":28,\"num_key_value_heads\":4,\"intermediate_size\":18944,\"vocab_size\":152064}"),
                )
                .child(
                    el("div").class("apr-editor-actions").child(
                        el("button")
                            .attr("type", "button")
                            .attr("data-mlops-parse-hf", "")
                            .text("Parse HF config.json"),
                    ),
                )
                .child(
                    el("p")
                        .class("muted")
                        .attr("data-mlops-hf-status", "")
                        .text("Ready: paste Hugging Face config.json to inspect custom models."),
                ),
        );
    let export_details = el("details")
        .class("apr-editor")
        .attr("open", "")
        .child(el("summary").text("6-Artifact Export Run Pack & sim-state-v1 Share"))
        .child(
            el("div")
                .class("apr-editor-body")
                .child(mlops_select_field(
                    "mlops-export-kind",
                    "data-mlops-export-kind",
                    "Export Artifact",
                    EXPORTS,
                ))
                .child(
                    el("pre")
                        .class("code-block")
                        .attr("data-mlops-export-out", "")
                        .text("Loading export run pack..."),
                )
                .child(sim_share_url_field("mlops-share-url")),
        );
    el("div")
        .class("studio-pane")
        .child(mlops_controls_grid())
        .child(hf_details)
        .child(export_details)
}

fn flagship_workbench(bundle: &str) -> Option<El> {
    match bundle {
        "webos" => Some(webos_workbench()),
        "k8s" => Some(k8s_workbench()),
        "mlops" => Some(mlops_workbench()),
        _ => None,
    }
}

/// Render the interactive simulation canvas stage, controls, readouts, and `.apr` editor.
fn simulation_live_stage(s: &SimulationEntry, poster_src: &str, apr_sha: Option<&str>) -> El {
    let is_wave = !matches!(s.bundle.as_str(), "sim" | "demos");
    let is_sim_pack = is_pack_stage(&s.bundle);
    let controls = simulation_stage_controls(s, is_wave, is_sim_pack);
    let readouts = if is_wave {
        wave1_readouts(s)
    } else {
        live_readouts(s)
    };
    let stage = simulation_stage_canvas(s, poster_src, apr_sha);
    let hud_sel = if is_wave {
        "[data-sim-invariant],[data-sim-metric]"
    } else {
        "[data-sim-readout=\"sim-days\"],[data-sim-readout=\"energy-drift\"]"
    };
    let page_url = format!("interactive.paiml.com/simulations/{}/", s.slug);
    let static_contract = format!("{} | {}", s.experiment_id, s.emc_ref);
    let code_link = s.apr_blob.as_deref().map_or_else(
        || format!("paiml/aprender ({})", s.bundle),
        |b| format!("games-apr/{b}"),
    );
    let export_bar = mp4_export_bar(
        &s.slug,
        &s.title,
        "canvas[data-sim-canvas]",
        hud_sel,
        Mp4ExportMeta {
            url: &page_url,
            math: &s.equation_label,
            static_contract: &static_contract,
            code_link: &code_link,
        },
    );
    let mut root = el("div").attr("data-sim-root", "");
    if is_sim_pack {
        root = root.class("sim-stage-wrap");
    }
    root = root
        .child(stage)
        .child(controls)
        .child(export_bar)
        .child(readouts);
    if let Some(wb) = flagship_workbench(&s.bundle) {
        root = root.child(wb);
    }
    if is_sim_pack {
        root = root.child(simulation_stage_editor(s));
    }
    root
}

/// Render `/simulations/<slug>/index.html`.
pub fn simulation_detail_page(
    c: &Content,
    s: &SimulationEntry,
    boots: &BootScripts,
    apr_sha: Option<&str>,
) -> El {
    let url = format!("{}simulations/{}/", c.site.origin, s.slug);
    let title = format!("{} ({}) — {}", s.title, s.experiment_id, c.site.site_name);
    let poster_src = format!("/posters/simulations/{}.svg", s.slug);

    let boot = boots.get(&s.bundle);

    let stage_block = if boot.is_some() {
        simulation_live_stage(s, &poster_src, apr_sha)
    } else {
        el("img")
            .class("poster-img")
            .attr("src", &poster_src)
            .attr("alt", format!("{} simulation poster", s.title))
            .attr("width", "640")
            .attr("height", "360")
    };

    let meta = el("dl")
        .class("meta-grid")
        .child(
            el("div")
                .class("meta-item")
                .child(el("dt").text("EMC Reference"))
                .child(el("dd").text(&s.emc_ref)),
        )
        .child(
            el("div")
                .class("meta-item")
                .child(el("dt").text("Deterministic Seed"))
                .child(el("dd").text(s.seed.to_string())),
        )
        .child(
            el("div")
                .class("meta-item")
                .child(el("dt").text("Runtime Bundle"))
                .child(el("dd").text(&s.bundle)),
        );

    let main = el("main").attr("id", "main").class("wrap").child(
        el("section")
            .child(
                el("p")
                    .class("eyebrow")
                    .text(format!("{} // {}", s.experiment_id, s.domain)),
            )
            .child(el("h1").text(&s.title))
            .child(el("p").class("lede").text(&s.summary))
            .child(share_menu(&url, &title, "Share this simulation"))
            .child(stage_block)
            .child(meta)
            .child(el("h2").text("Governing Equation"))
            .child(
                el("div")
                    .class("math-box")
                    .child(el("p").class("muted").text(&s.equation_label))
                    .raw(&s.equation_mathml),
            )
            .child(el("h2").text("Verification Contract & Falsification"))
            .child(el("p").text(&s.contract))
            .child(el("p").class("muted").text(&s.falsification))
            .child(
                el("div").class("actions").child(
                    el("a")
                        .class("button secondary")
                        .attr("href", "/simulations/")
                        .text(format!("All {} simulations", c.simulations.len())),
                ),
            ),
    );
    let mp4_boot = boot.and_then(|_| boots.get("mp4-export"));
    shell_with_export(c, &url, &title, &s.summary, boot, mp4_boot, main)
}

/// Render `/solutions/index.html` with 0 scripts and collapsible `<details class="group">`.
pub fn solutions_index_page(c: &Content) -> El {
    let url = format!("{}solutions/", c.site.origin);
    let count = c.solutions.len();
    let title = format!(
        "Verified Open Source Solutions ({count}) — {}",
        c.site.site_name
    );
    let intro = format!(
        "{count} runnable, contract-verified Sovereign Stack solutions with deterministic SHA-256 build receipts across bashrs, pmat, aprender-contracts (pv), depyler, xpile, and forjar."
    );
    let pills =
        el("div")
            .class("pills")
            .children(SOLUTION_TOOLS.iter().map(|(stem, tool, label)| {
                let count = c.solutions.iter().filter(|s| s.tool == *tool).count();
                el("a")
                    .attr("href", format!("#tool-{stem}"))
                    .text(format!("{label} ({count})"))
            }));

    let groups = SOLUTION_TOOLS
        .iter()
        .enumerate()
        .map(|(idx, (stem, tool, label))| {
            let items: Vec<&SolutionEntry> =
                c.solutions.iter().filter(|s| s.tool == *tool).collect();
            let mut details = el("details").class("group");
            if idx == 0 {
                details = details.attr("open", "");
            }
            el("div")
                .class("group-block")
                .attr("id", format!("tool-{stem}"))
                .child(el("h2").text(*label))
                .child(
                    details
                        .child(el("summary").text(format!(
                            "Expand {} {} solutions",
                            items.len(),
                            tool
                        )))
                        .child(
                            el("div")
                                .class("grid")
                                .children(items.into_iter().map(solution_card)),
                        ),
                )
        });

    let main = el("main").attr("id", "main").class("wrap").child(
        el("section")
            .child(
                el("p")
                    .class("eyebrow")
                    .text(format!("CATALOG // {count} VERIFIED SOLUTIONS")),
            )
            .child(el("h1").text("Open Source Solutions Gallery"))
            .child(el("p").class("lede").text(&intro))
            .child(share_menu(&url, &title, "Share Solutions Gallery"))
            .child(pills)
            .children(groups),
    );
    shell(c, &url, &title, &intro, None, main)
}

fn bashrs_playground(initial: &str) -> El {
    el("div")
        .attr("data-bashrs-playground", "")
        .child(el("h2").text("Live bashrs Shell Lint-Breaker Playground (WASM)"))
        .child(
            el("div")
                .class("sim-controls")
                .child(
                    el("button")
                        .attr("type", "button")
                        .attr("data-bashrs-preset", "rm-rf-cve")
                        .text("rm -rf CVE"),
                )
                .child(
                    el("button")
                        .attr("type", "button")
                        .attr("data-bashrs-preset", "eval-inject")
                        .text("eval Inject"),
                )
                .child(
                    el("button")
                        .attr("type", "button")
                        .attr("data-bashrs-preset", "unquoted-var")
                        .text("Unquoted Var"),
                )
                .child(
                    el("button")
                        .attr("type", "button")
                        .attr("data-bashrs-preset", "strict-header")
                        .text("Strict Header"),
                )
                .child(
                    el("button")
                        .attr("type", "button")
                        .attr("data-bashrs-autofix", "")
                        .text("Auto-Fix"),
                )
                .child(
                    el("button")
                        .attr("type", "button")
                        .attr("data-bashrs-reset", "")
                        .text("Reset"),
                ),
        )
        .child(
            el("label")
                .attr("for", "bashrs-input")
                .text("Shell script input"),
        )
        .child(
            el("textarea")
                .attr("id", "bashrs-input")
                .class("playground-textarea")
                .attr("data-bashrs-input", "")
                .text(initial),
        )
        .child(
            el("div")
                .class("sim-readouts")
                .attr("aria-live", "polite")
                .child(
                    el("p").text("Status: ").child(
                        el("span")
                            .attr("data-bashrs-status", "")
                            .text("Loading bashrs WASM..."),
                    ),
                )
                .child(
                    el("p")
                        .text("Receipt: ")
                        .child(el("span").attr("data-bashrs-receipt", "").text("--")),
                ),
        )
        .child(
            el("pre")
                .class("code-block")
                .attr("data-bashrs-output", "")
                .text("Diagnostics appear here once bashrs WASM mounts."),
        )
}

/// Render `/solutions/<slug>/index.html` with Before -> After -> Contract -> Receipt (and live bashrs WASM on `bashrs-strict-ci-gate`).
pub fn solution_detail_page(c: &Content, s: &SolutionEntry, bashrs_boot: &str) -> El {
    let url = format!("{}solutions/{}/", c.site.origin, s.slug);
    let title = format!("{} ({}) — {}", s.title, s.solution_id, c.site.site_name);
    let receipt_sha = solution_receipt_sha256(s);
    let verified_cli = c
        .receipts
        .get(&s.slug)
        .map_or(s.receipt_version.as_str(), |r| r.tool_version.as_str());
    let is_live_bashrs = s.slug == "bashrs-strict-ci-gate";
    let boot = is_live_bashrs.then_some(bashrs_boot);
    let playground = is_live_bashrs.then(|| bashrs_playground(&s.before_code));

    let receipt = el("dl")
        .class("meta-grid")
        .child(
            el("div")
                .class("meta-item")
                .child(el("dt").text("Verified CLI Version"))
                .child(el("dd").text(verified_cli)),
        )
        .child(
            el("div")
                .class("meta-item")
                .child(el("dt").text("Receipt SHA-256"))
                .child(el("dd").text(&receipt_sha)),
        )
        .child(
            el("div")
                .class("meta-item")
                .child(el("dt").text("Source Repository"))
                .child(
                    el("dd").child(
                        el("a")
                            .attr("href", &s.repo_url)
                            .attr("rel", "noopener")
                            .text(&s.repo_url),
                    ),
                ),
        );

    let main = el("main").attr("id", "main").class("wrap").child(
        el("section")
            .child(
                el("p")
                    .class("eyebrow")
                    .text(format!("{} // {}", s.solution_id, s.tool)),
            )
            .child(el("h1").text(&s.title))
            .child(el("p").class("lede").text(&s.summary))
            .child(
                el("p")
                    .class("notice")
                    .text(format!("Measured delta: {}", s.benchmark_delta)),
            )
            .child(share_menu(&url, &title, "Share this verified solution"))
            .child(
                el("img")
                    .class("poster-img")
                    .attr("src", format!("/posters/solutions/{}.svg", s.slug))
                    .attr("alt", format!("{} receipt poster", s.title))
                    .attr("width", "640")
                    .attr("height", "360"),
            )
            .child(receipt)
            .maybe_child(playground)
            .child(el("h2").text("Before (Failing Anti-Pattern)"))
            .child(el("pre").class("code-block before").text(&s.before_code))
            .child(el("h2").text("After (Verified Code)"))
            .child(el("pre").class("code-block").text(&s.source_code))
            .child(el("h2").text("Verification Contract"))
            .child(el("pre").class("code-block").text(&s.contract_yaml))
            .child(el("h2").text("Verified CLI Command & Output"))
            .child(
                el("pre")
                    .class("code-block")
                    .text(format!("$ {}\n{}", s.command, s.result_output)),
            )
            .child(
                el("div").class("actions").child(
                    el("a")
                        .class("button secondary")
                        .attr("href", "/solutions/")
                        .text(format!("All {} verified solutions", c.solutions.len())),
                ),
            ),
    );
    shell(c, &url, &title, &s.summary, boot, main)
}

/// Render `/cheatsheets/index.html` with 0 scripts and collapsible `<details class="group">`.
pub fn cheatsheets_index_page(c: &Content) -> El {
    let url = format!("{}cheatsheets/", c.site.origin);
    let count = c.cheatsheets.len();
    let title = format!("Verified Cheat Sheets ({count}) — {}", c.site.site_name);
    let intro = "Contract-verified cheat sheets from paiml/cheatsheets with runnable companion code, sheet.contract.toml rules, and deterministic SHA-256 build receipts.";
    let pills = el("div")
        .class("pills")
        .children(CHEATSHEET_CATEGORIES.iter().map(|(cat, label)| {
            let count = c.cheatsheets.iter().filter(|s| s.category == *cat).count();
            el("a")
                .attr("href", format!("#cat-{cat}"))
                .text(format!("{label} ({count})"))
        }));

    let groups = CHEATSHEET_CATEGORIES
        .iter()
        .enumerate()
        .map(|(idx, (cat, label))| {
            let items: Vec<&CheatSheetEntry> = c
                .cheatsheets
                .iter()
                .filter(|s| s.category == *cat)
                .collect();
            let mut details = el("details").class("group");
            if idx == 0 {
                details = details.attr("open", "");
            }
            el("div")
                .class("group-block")
                .attr("id", format!("cat-{cat}"))
                .child(el("h2").text(*label))
                .child(
                    details
                        .child(el("summary").text(format!(
                            "Expand {} {} sheets",
                            items.len(),
                            label
                        )))
                        .child(
                            el("div")
                                .class("grid")
                                .children(items.into_iter().map(cheatsheet_card)),
                        ),
                )
        });

    let main = el("main").attr("id", "main").class("wrap").child(
        el("section")
            .child(
                el("p")
                    .class("eyebrow")
                    .text(format!("CATALOG // {count} VERIFIED CHEAT SHEETS")),
            )
            .child(el("h1").text("Verified Cheat Sheets Gallery"))
            .child(el("p").class("lede").text(intro))
            .child(share_menu(&url, &title, "Share Cheat Sheets Gallery"))
            .child(pills)
            .children(groups),
    );
    shell(c, &url, &title, intro, None, main)
}

fn cheatsheet_panel(p: &CheatSheetPanel) -> El {
    let rows = el("dl")
        .class("sheet-rows")
        .children(p.rows.iter().map(|r| {
            el("div")
                .class("sheet-row")
                .child(el("dt").class("sheet-cmd").child(el("code").text(&r.cmd)))
                .child(el("dd").class("sheet-desc").text(&r.desc))
        }));
    let snippet = p
        .snippet
        .as_deref()
        .map(|code| el("pre").class("code-block sheet-snippet").text(code));
    el("section")
        .class("sheet-panel")
        .child(
            el("div")
                .class("sheet-panel-head")
                .child(el("h2").text(&p.heading))
                .child(el("span").class("sheet-badge").text(&p.badge)),
        )
        .child(rows)
        .maybe_child(snippet)
}

/// Render `/cheatsheets/<slug>/index.html` (0 scripts) with structured panels, contract, and receipt.
pub fn cheatsheet_detail_page(c: &Content, s: &CheatSheetEntry) -> El {
    let url = format!("{}cheatsheets/{}/", c.site.origin, s.slug);
    let title = format!("{} ({}) — {}", s.title, s.sheet_id, c.site.site_name);
    let receipt_sha = cheatsheet_receipt_sha256(s);
    let verified_cli = c
        .receipts
        .get(&s.slug)
        .map_or(s.receipt_version.as_str(), |r| r.tool_version.as_str());

    let board = el("div")
        .class("cheatsheet-board")
        .attr("data-cheatsheet-board", "")
        .children(s.panels.iter().map(cheatsheet_panel));

    let receipt = el("dl")
        .class("meta-grid")
        .child(
            el("div")
                .class("meta-item")
                .child(el("dt").text("Verified CLI Version"))
                .child(el("dd").text(verified_cli)),
        )
        .child(
            el("div")
                .class("meta-item")
                .child(el("dt").text("Receipt SHA-256"))
                .child(el("dd").text(&receipt_sha)),
        )
        .child(
            el("div")
                .class("meta-item")
                .child(el("dt").text("Cheat Sheet Source"))
                .child(
                    el("dd").child(
                        el("a")
                            .attr("href", &s.sheet_url)
                            .attr("rel", "noopener")
                            .text(&s.sheet_url),
                    ),
                ),
        );

    let main = el("main").attr("id", "main").class("wrap").child(
        el("section")
            .child(
                el("p")
                    .class("eyebrow")
                    .text(format!("{} // {}", s.sheet_id, s.category)),
            )
            .child(el("h1").text(&s.title))
            .child(el("p").class("lede").text(&s.summary))
            .child(share_menu(&url, &title, "Share this cheat sheet"))
            .child(board)
            .child(receipt)
            .child(el("h2").text("Verified Companion Code"))
            .child(el("pre").class("code-block").text(&s.verified_code))
            .child(el("h2").text("sheet.contract.toml"))
            .child(el("pre").class("code-block").text(&s.contract_toml))
            .child(el("h2").text("Verified Output & SHA-256 Receipt"))
            .child(
                el("pre")
                    .class("code-block")
                    .text(format!("$ {}\n{}", s.command, s.result_output)),
            )
            .child(
                el("div")
                    .class("actions")
                    .child(
                        el("a")
                            .class("button")
                            .attr("href", &s.sheet_url)
                            .attr("rel", "noopener")
                            .text("Open on GitHub (paiml/cheatsheets)"),
                    )
                    .child(
                        el("a")
                            .class("button secondary")
                            .attr("href", "/cheatsheets/")
                            .text(format!("All {} verified cheat sheets", c.cheatsheets.len())),
                    ),
            ),
    );
    shell(c, &url, &title, &s.summary, None, main)
}

/// Render `/math/index.html` (0 scripts).
pub fn math_index_page(c: &Content) -> El {
    let url = format!("{}math/", c.site.origin);
    let count = c.math.len();
    let title = format!(
        "Mathematical Breakthroughs & Live Proofs ({count}) — {}",
        c.site.site_name
    );
    let intro = "Landmark mathematical breakthroughs (2016-2024) paired with live Rust+WASM visualizations, native Presentation MathML, structured proof trees, upstream citations, and executable Rust/pv invariant receipts.";
    let main = el("main").attr("id", "main").class("wrap").child(
        el("section")
            .child(
                el("p")
                    .class("eyebrow")
                    .text(format!("CATALOG // {count} FORMAL MATH BREAKTHROUGHS")),
            )
            .child(el("h1").text("Mathematical Breakthroughs, Proofs & Live Simulations"))
            .child(el("p").class("lede").text(intro))
            .child(share_menu(&url, &title, "Share Math Breakthroughs"))
            .child(el("h2").text("Wave 1 & Wave 2 Breakthroughs"))
            .child(
                el("div")
                    .class("grid")
                    .children(c.math.iter().map(math_card)),
            ),
    );
    shell(c, &url, &title, intro, None, main)
}

/// Render `/math/<slug>/index.html` with live WASM canvas, native MathML, proof-tree, upstream citation, and Rust/`pv` receipt.
pub fn math_detail_page(c: &Content, m: &MathEntry, math_boot: &str, mp4_boot: &str) -> El {
    let url = format!("{}math/{}/", c.site.origin, m.slug);
    let title = format!("{} ({}) — {}", m.title, m.math_id, c.site.site_name);
    let poster_src = format!("/posters/math/{}.svg", m.slug);
    let receipt_sha = math_receipt_sha256(m);
    let receipt = c.receipts.get(&m.slug);
    let verified_tool = receipt.map_or("pv + rustc", |r| r.tool_version.as_str());
    let cli_out_sha = receipt.map_or("pending", |r| r.cli_output_sha256.as_str());
    let action_btn = if m.bundle == "math2" {
        el("button")
            .attr("type", "button")
            .attr("data-sim-scenario", "")
            .text("Cycle Scenario")
    } else {
        el("button")
            .attr("type", "button")
            .attr("data-sim-step-mode", "")
            .text("Step Mode")
    };

    let stage = el("div")
        .attr("data-sim-root", "")
        .child(
            el("div")
                .class("sim-stage")
                .child(
                    el("canvas")
                        .attr("data-sim-canvas", "")
                        .attr("data-sim-preset", &m.preset)
                        .attr("width", "960")
                        .attr("height", "540")
                        .attr("role", "img")
                        .attr(
                            "aria-label",
                            format!("{} interactive proof visualization", m.title),
                        ),
                )
                .child(
                    el("div")
                        .class("sim-poster")
                        .attr("data-sim-poster", "")
                        .child(
                            el("img")
                                .class("poster-img")
                                .attr("src", &poster_src)
                                .attr("alt", format!("{} visual proof poster", m.title))
                                .attr("width", "640")
                                .attr("height", "360"),
                        ),
                ),
        )
        .child(
            el("div")
                .class("sim-controls")
                .child(
                    el("button")
                        .attr("type", "button")
                        .attr("data-sim-toggle", "")
                        .attr("aria-pressed", "true")
                        .text("Pause"),
                )
                .child(
                    el("button")
                        .attr("type", "button")
                        .attr("data-sim-reset", "")
                        .text("Reset"),
                )
                .child(action_btn),
        )
        .child({
            let page_url = format!("interactive.paiml.com/math/{}/", m.slug);
            let static_contract = format!("{} | {}", m.math_id, m.contract);
            mp4_export_bar(
                &m.slug,
                &m.title,
                "canvas[data-sim-canvas]",
                "[data-sim-invariant],[data-sim-metric]",
                Mp4ExportMeta {
                    url: &page_url,
                    math: &m.equation_label,
                    static_contract: &static_contract,
                    code_link: &m.upstream_url,
                },
            )
        })
        .child(
            el("div")
                .class("sim-readouts")
                .attr("aria-live", "polite")
                .child(
                    el("p")
                        .text("Steps: ")
                        .child(el("span").attr("data-sim-steps", "").text("0")),
                )
                .child(
                    el("p")
                        .text("Invariant: ")
                        .child(el("span").attr("data-sim-invariant", "").text("OK")),
                )
                .child(
                    el("p")
                        .text("Metric: ")
                        .child(el("span").attr("data-sim-metric", "").text("0.0")),
                ),
        );

    let receipt_meta = el("dl")
        .class("meta-grid")
        .child(
            el("div")
                .class("meta-item")
                .child(el("dt").text("Verified Rust + pv Tool"))
                .child(el("dd").text(verified_tool)),
        )
        .child(
            el("div")
                .class("meta-item")
                .child(el("dt").text("Receipt SHA-256"))
                .child(el("dd").text(&receipt_sha)),
        )
        .child(
            el("div")
                .class("meta-item")
                .child(el("dt").text("CLI Output SHA-256"))
                .child(el("dd").text(cli_out_sha)),
        )
        .child(
            el("div")
                .class("meta-item")
                .child(el("dt").text("Upstream Citation"))
                .child(
                    el("dd").child(
                        el("a")
                            .attr("href", &m.upstream_url)
                            .attr("rel", "noopener")
                            .text(&m.upstream_url),
                    ),
                ),
        );

    let proof_nodes = m.proof_tree.iter().map(|step| el("li").text(step));

    let main = el("main").attr("id", "main").class("wrap").child(
        el("section")
            .child(
                el("p")
                    .class("eyebrow")
                    .text(format!("{} // FORMAL PROOF + WASM", m.math_id)),
            )
            .child(el("h1").text(&m.title))
            .child(el("p").class("lede").text(&m.summary))
            .child(el("p").class("muted").text(&m.citation))
            .child(share_menu(
                &url,
                &title,
                "Share this mathematical breakthrough",
            ))
            .child(stage)
            .child(el("h2").text("Formal Theorem Statement"))
            .child(
                el("div")
                    .class("math-box")
                    .child(el("p").class("muted").text(&m.equation_label))
                    .raw(&m.equation_mathml),
            )
            .child(el("h2").text("Structured Proof Tree"))
            .child(el("ol").class("proof-tree").children(proof_nodes))
            .child(el("h2").text("Formal Excerpt & Upstream Reference"))
            .child(el("pre").class("code-block").text(&m.proof_excerpt))
            .child(el("h2").text("Verification Contract & Executable Receipt"))
            .child(el("p").text(&m.contract))
            .child(receipt_meta)
            .child(el("pre").class("code-block").text(&m.contract_yaml))
            .child(el("pre").class("code-block").text(&m.invariant_code))
            .child(
                el("div").class("actions").child(
                    el("a")
                        .class("button secondary")
                        .attr("href", "/math/")
                        .text(format!("All {} math breakthroughs", c.math.len())),
                ),
            ),
    );
    shell_with_export(
        c,
        &url,
        &title,
        &m.summary,
        Some(math_boot),
        Some(mp4_boot),
        main,
    )
}

/// Render `/games/index.html` (`ScriptPolicy::Zero`).
pub fn games_index_page(c: &Content) -> El {
    let url = format!("{}games/", c.site.origin);
    let count = c.games.len();
    let title = format!("Classic Arcade Games ({count}) — {}", c.site.site_name);
    let intro = "Classic arcade titles compiled from pure Rust to WebAssembly with deterministic seeded AI attract mode, HiDPI phosphor-vector glow, scoped keyboard focus, Presentation MathML invariants, and zero hand-written JavaScript.";
    let sections = GAME_CATEGORIES.iter().map(|(cat, label)| {
        let cards = c
            .games
            .iter()
            .filter(|g| g.category_key() == *cat)
            .map(game_card);
        el("section")
            .attr("id", format!("category-{cat}"))
            .child(el("h2").text(*label))
            .child(el("div").class("grid").children(cards))
    });
    let mut main = el("main").attr("id", "main").class("wrap").child(
        el("section")
            .child(
                el("p")
                    .class("eyebrow")
                    .text(format!("CATALOG // {count} ARCADE WASM GAMES")),
            )
            .child(el("h1").text("Classic & 3D Arcade Games in Rust & WASM"))
            .child(el("p").class("lede").text(intro))
            .child(share_menu(&url, &title, "Share Classic Arcade Games"))
            .child(
                el("div").class("actions").child(
                    el("a")
                        .class("button")
                        .attr("href", "/games/studio/")
                        .text("Launch Declarative Game Studio (2D+3D + .apr)"),
                ),
            ),
    );
    for sec in sections {
        main = main.child(sec);
    }
    shell(c, &url, &title, intro, None, main)
}

fn game_detail_controls(g: &GameEntry) -> El {
    el("div")
        .class("sim-controls")
        .child(
            el("button")
                .attr("type", "button")
                .attr("data-sim-toggle", "")
                .attr("aria-pressed", "true")
                .text("Pause"),
        )
        .child(
            el("button")
                .attr("type", "button")
                .attr("data-sim-reset", "")
                .text("Reset"),
        )
        .child(
            el("button")
                .attr("type", "button")
                .attr("data-sim-scenario", "")
                .text("Human / AI"),
        )
        .child(fullscreen_button())
        .child(
            el("a")
                .class("button secondary")
                .attr("data-sim-remix", "")
                .attr("href", format!("/games/studio/#remix={}", g.slug))
                .text("Edit / Remix"),
        )
}

fn game_detail_canvas(g: &GameEntry, poster_src: &str, apr_sha: Option<&str>) -> El {
    let mut canvas = el("canvas")
        .attr("data-sim-canvas", "")
        .attr("data-sim-preset", &g.preset)
        .attr("data-sim-seed", g.seed.to_string())
        .attr("width", "960")
        .attr("height", "540")
        .attr("tabindex", "0")
        .attr("role", "img")
        .attr(
            "aria-label",
            format!("{} interactive arcade canvas", g.title),
        );
    if let Some(blob) = g.apr_blob.as_deref() {
        canvas = canvas.attr("data-apr-url", format!("/games-apr/{blob}"));
    }
    if let Some(sha) = apr_sha {
        canvas = canvas.attr("data-apr-sha256", sha);
    }
    el("div").class("sim-stage").child(canvas).child(
        el("div")
            .class("sim-poster")
            .attr("data-sim-poster", "")
            .child(
                el("img")
                    .class("poster-img")
                    .attr("src", poster_src)
                    .attr("alt", format!("{} poster preview", g.title))
                    .attr("width", "640")
                    .attr("height", "360"),
            ),
    )
}

type TouchExtra = (&'static str, &'static str, &'static str, &'static str);
type TouchMapEntry = (&'static str, &'static str, &'static str, Option<TouchExtra>);

fn touch_pinball_pad() -> El {
    el("div")
        .class("touch-pad")
        .attr("data-touch-pad", "")
        .attr("role", "group")
        .attr("aria-label", "Pinball touch controls")
        .child(el("div").class("touch-actions").child(touch_key_button(
            "touch-flag",
            "ArrowLeft",
            "Left flipper",
            "L-FLIP",
        )))
        .child(
            el("div")
                .class("touch-actions")
                .child(touch_key_button(
                    "touch-fire",
                    "Space",
                    "Charge and launch plunger",
                    "PLUNGE",
                ))
                .child(touch_key_button(
                    "touch-flag",
                    "ArrowRight",
                    "Right flipper",
                    "R-FLIP",
                )),
        )
}

fn game_touch_pad_for(preset: &str) -> El {
    if preset == "pinball_2d" {
        return touch_pinball_pad();
    }
    const MAP: &[TouchMapEntry] = &[
        ("missile_command_2d", "FIRE", "Fire counter-missile", None),
        ("centipede_2d", "FIRE", "Fire laser bolt", None),
        ("flappy_physics_2d", "FLAP", "Flap impulse upward", None),
        ("galaga_2d", "FIRE", "Fire plasma shot", None),
        ("heat_runner_2d", "NEXT", "Start next round", None),
        ("grid_2048", "STEP", "Step optimal merge", None),
        ("tunnel_runner_3d", "FOLD", "Fold or unfold the probe", None),
        (
            "minesweeper_2d",
            "REVEAL",
            "Reveal cell at cursor",
            Some(("touch-flag", "f", "FLAG", "Toggle flag at cursor")),
        ),
        (
            "tower_defense_2d",
            "PLACE",
            "Place tower at cursor",
            Some(("touch-flag", "u", "UPGRADE", "Upgrade tower at cursor")),
        ),
    ];
    let (_, sym, aria, extra) = MAP
        .iter()
        .find(|&&(p, _, _, _)| p == preset)
        .copied()
        .unwrap_or(("", "FIRE", "Fire or Action", None));
    touch_arcade_pad(sym, aria, extra)
}

fn game_detail_stage(g: &GameEntry, poster_src: &str, apr_sha: Option<&str>) -> El {
    let controls = game_detail_controls(g);
    el("div")
        .class("sim-stage-wrap game-stage-wrap")
        .attr("data-sim-root", "")
        .attr("tabindex", "0")
        .attr("role", "region")
        .attr("aria-label", format!("{} controls", g.title))
        .child(game_detail_canvas(g, poster_src, apr_sha))
        .child(game_touch_pad_for(&g.preset))
        .child(controls)
        .child({
            let page_url = format!("interactive.paiml.com/games/{}/", g.slug);
            let static_contract = if g.emc_ref.is_empty() {
                format!("{} | {}", g.game_id, g.contract)
            } else {
                format!("{} | {}", g.emc_ref, g.contract)
            };
            let code_link = g.apr_blob.as_deref().map_or_else(
                || format!("paiml/aprender ({})", g.bundle),
                |b| format!("games-apr/{b}"),
            );
            mp4_export_bar(
                &g.slug,
                &g.title,
                "canvas[data-sim-canvas]",
                "[data-sim-invariant],[data-sim-metric]",
                Mp4ExportMeta {
                    url: &page_url,
                    math: &g.equation_label,
                    static_contract: &static_contract,
                    code_link: &code_link,
                },
            )
        })
        .child(
            el("div")
                .class("kbd-legend")
                .attr("aria-label", "Keyboard controls")
                .children(g.controls.iter().map(|ctrl| {
                    el("span")
                        .child(el("kbd").text(&ctrl.key))
                        .text(format!(" {}", ctrl.action))
                })),
        )
        .child(
            el("div")
                .class("sim-readouts")
                .attr("aria-live", "polite")
                .child(
                    el("p")
                        .text("Steps: ")
                        .child(el("span").attr("data-sim-steps", "").text("0")),
                )
                .child(
                    el("p")
                        .text("Invariant: ")
                        .child(el("span").attr("data-sim-invariant", "").text("OK")),
                )
                .child(
                    el("p")
                        .text("Metric: ")
                        .child(el("span").attr("data-sim-metric", "").text("0.0")),
                ),
        )
}

fn game_detail_meta_labels(g: &GameEntry) -> (&'static str, &str, &'static str, &str, String) {
    if g.is_3d() {
        (
            "Arcade Era",
            g.era_label(),
            "Genre",
            g.genre_label(),
            format!("{} // {} // {}", g.game_id, g.era_label(), g.genre_label()),
        )
    } else {
        (
            "EMC Reference",
            g.emc_ref.as_str(),
            "Category",
            g.category.as_str(),
            format!("{} // ARCADE WASM", g.game_id),
        )
    }
}

/// Render `/games/<slug>/index.html` with live WASM arcade stage, scoped keyboard focus, and MathML contract.
pub fn game_detail_page(
    c: &Content,
    g: &GameEntry,
    boots: &BootScripts,
    apr_sha: Option<&str>,
) -> El {
    let url = format!("{}games/{}/", c.site.origin, g.slug);
    let title = format!("{} ({}) — {}", g.title, g.game_id, c.site.site_name);
    let poster_src = format!("/posters/games/{}.svg", g.slug);
    let is_arcade_pack =
        g.bundle.starts_with("arcade-pack-") || g.bundle.starts_with("arcade3d-pack-");
    let mut stage = game_detail_stage(g, &poster_src, apr_sha);
    if is_arcade_pack {
        let fix_label = if g.apr_blob.is_some() {
            "Fix .apr Policy & Contract"
        } else {
            "Project to Verified Manifold"
        };
        stage = stage.child(apr_editor(default_apr_spec(&g.preset), fix_label));
    }
    let (primary_dt, primary_dd, secondary_dt, secondary_dd, eyebrow) = game_detail_meta_labels(g);
    let meta = game_detail_meta(g, primary_dt, primary_dd, secondary_dt, secondary_dd);
    let main = el("main")
        .attr("id", "main")
        .class("wrap game-page")
        .child(
            el("section")
                .class("game-hero")
                .child(el("p").class("eyebrow").text(eyebrow))
                .child(el("h1").text(&g.title))
                .child(el("p").class("lede").text(&g.summary))
                .child(share_menu(&url, &title, "Share this arcade game")),
        )
        .child(
            el("section")
                .attr("id", "sim")
                .class("game-hero")
                .child(el("h2").text("Interactive Arcade Stage"))
                .child(stage),
        )
        .child(game_detail_contract_section(c, g, meta));
    let boot = boots.get(&g.bundle);
    let mp4_boot = boot.and_then(|_| boots.get("mp4-export"));
    shell_with_export(c, &url, &title, &g.summary, boot, mp4_boot, main)
}

fn game_detail_meta(
    g: &GameEntry,
    primary_dt: &str,
    primary_dd: &str,
    secondary_dt: &str,
    secondary_dd: &str,
) -> El {
    el("dl")
        .class("meta-grid")
        .child(
            el("div")
                .class("meta-item")
                .child(el("dt").text(primary_dt))
                .child(el("dd").text(primary_dd)),
        )
        .child(
            el("div")
                .class("meta-item")
                .child(el("dt").text(secondary_dt))
                .child(el("dd").text(secondary_dd)),
        )
        .child(
            el("div")
                .class("meta-item")
                .child(el("dt").text("Deterministic Seed"))
                .child(el("dd").text(g.seed.to_string())),
        )
        .child(
            el("div")
                .class("meta-item")
                .child(el("dt").text("Runtime Bundle"))
                .child(el("dd").text(&g.bundle)),
        )
}

fn game_detail_contract_section(c: &Content, g: &GameEntry, meta: El) -> El {
    el("section")
        .child(meta)
        .child(el("h2").text("Governing Invariant & Equation"))
        .child(
            el("div")
                .class("math-box")
                .child(el("p").class("muted").text(&g.equation_label))
                .raw(&g.equation_mathml),
        )
        .child(el("h2").text("Verification Contract & Falsification"))
        .child(el("p").text(&g.contract))
        .child(el("p").class("muted").text(&g.falsification))
        .child(
            el("div")
                .class("actions")
                .child(
                    el("a")
                        .class("button")
                        .attr("href", &g.course_url)
                        .attr("rel", "noopener")
                        .text(&g.course_label),
                )
                .child(
                    el("a")
                        .class("button secondary")
                        .attr("href", "/games/")
                        .text(format!("All {} arcade games", c.games.len())),
                ),
        )
}

/// Render `/terminals/index.html` with 0 scripts.
pub fn terminals_index_page(c: &Content) -> El {
    let url = format!("{}terminals/", c.site.origin);
    let count = c.terminals.len();
    let title = format!("OSS Terminal Loops ({count}) — {}", c.site.site_name);
    let intro = format!(
        "{count} grounded Sovereign AI Stack CLI transcripts captured from installed OSS binaries and replayed deterministically in Canvas2D/WASM."
    );
    let cards: Vec<El> = c.terminals.iter().map(terminal_card).collect();
    let main = el("main").attr("id", "main").class("wrap").child(
        el("section")
            .child(
                el("p")
                    .class("eyebrow")
                    .text(format!("CATALOG // {count} TERMINAL LOOPS")),
            )
            .child(el("h1").text("OSS Terminal Loops Gallery"))
            .child(el("p").class("lede").text(&intro))
            .child(share_menu(&url, &title, "Share Terminals Gallery"))
            .child(el("h2").text("Grounded Sovereign Stack CLI Sessions"))
            .child(el("div").class("grid").children(cards)),
    );
    shell(c, &url, &title, &intro, None, main)
}

fn terminal_speed_select() -> El {
    el("select")
        .attr("id", "term-speed")
        .attr("data-sim-speed", "")
        .child(el("option").attr("value", "0.5").text("0.5x"))
        .child(
            el("option")
                .attr("value", "1")
                .attr("selected", "")
                .text("1x"),
        )
        .child(el("option").attr("value", "2").text("2x"))
        .child(el("option").attr("value", "4").text("4x"))
}

fn terminal_controls() -> El {
    el("div")
        .class("sim-controls")
        .child(
            el("button")
                .attr("type", "button")
                .attr("data-sim-toggle", "")
                .attr("aria-pressed", "true")
                .text("Pause"),
        )
        .child(
            el("button")
                .attr("type", "button")
                .attr("data-sim-step", "")
                .text("Step"),
        )
        .child(
            el("button")
                .attr("type", "button")
                .attr("data-sim-reset", "")
                .text("Reset"),
        )
        .child(el("label").attr("for", "term-speed").text("Speed"))
        .child(terminal_speed_select())
        .child(
            el("button")
                .attr("type", "button")
                .attr("data-sim-copy", "")
                .text("Copy Command"),
        )
        .child(
            el("button")
                .attr("type", "button")
                .attr("data-sim-fullscreen", "")
                .attr("aria-pressed", "false")
                .text("Fullscreen"),
        )
}

fn terminal_readouts() -> El {
    el("div")
        .class("sim-readouts")
        .attr("aria-live", "polite")
        .child(
            el("p")
                .text("Playback: ")
                .child(el("span").attr("data-sim-readout", "").text("ready")),
        )
        .child(
            el("p").text("Telemetry: ").child(
                el("span")
                    .attr("data-sim-metric", "")
                    .text("boot=0ms draw=0.0ms"),
            ),
        )
}

fn terminal_stage(t: &TerminalEntry) -> El {
    el("div")
        .class("sim-stage-wrap")
        .attr("data-sim-root", "")
        .attr(
            "data-term-tape-url",
            format!("/terminals/{}/tape.termtape", t.slug),
        )
        .attr("tabindex", "0")
        .attr("role", "region")
        .attr("aria-label", format!("{} terminal simulation", t.title))
        .child(
            el("div")
                .class("sim-stage")
                .child(
                    el("canvas")
                        .attr("data-sim-canvas", "")
                        .attr("width", "640")
                        .attr("height", "360")
                        .attr("role", "img")
                        .attr("aria-label", format!("{} terminal canvas", t.title)),
                )
                .child(
                    el("div")
                        .class("sim-poster")
                        .attr("data-sim-poster", "")
                        .child(
                            el("img")
                                .attr("src", format!("/posters/terminals/{}.svg", t.slug))
                                .attr("alt", format!("{} terminal poster", t.title))
                                .attr("width", "640")
                                .attr("height", "360"),
                        ),
                ),
        )
        .child(terminal_controls())
        .child({
            let page_url = format!("interactive.paiml.com/terminals/{}/", t.slug);
            let static_contract = format!("TERM | {} | exit={}", t.tool, t.exit_code);
            let code_link = format!("$ {}", t.command);
            mp4_export_bar(
                &t.slug,
                &t.title,
                "canvas[data-sim-canvas]",
                "[data-sim-readout],[data-sim-metric]",
                Mp4ExportMeta {
                    url: &page_url,
                    math: "",
                    static_contract: &static_contract,
                    code_link: &code_link,
                },
            )
        })
        .child(terminal_readouts())
}

fn terminal_meta(t: &TerminalEntry) -> El {
    el("dl")
        .class("meta-grid")
        .child(
            el("div")
                .class("meta-item")
                .child(el("dt").text("CLI Tool"))
                .child(el("dd").text(&t.tool)),
        )
        .child(
            el("div")
                .class("meta-item")
                .child(el("dt").text("Command"))
                .child(el("dd").text(&t.command)),
        )
        .child(
            el("div")
                .class("meta-item")
                .child(el("dt").text("Exit Code"))
                .child(el("dd").text(t.exit_code.to_string())),
        )
        .child(
            el("div")
                .class("meta-item")
                .child(el("dt").text("Transcript SHA-256"))
                .child(el("dd").text(&t.sha256)),
        )
}

/// Render `/terminals/<slug>/index.html` booting `termsim_web` with a grounded `<pre>` fallback.
pub fn terminal_detail_page(
    c: &Content,
    t: &TerminalEntry,
    termsim_boot: &str,
    mp4_boot: &str,
) -> El {
    let url = format!("{}terminals/{}/", c.site.origin, t.slug);
    let title = format!("{} ({}) — {}", t.title, t.tool, c.site.site_name);
    let summary = format!(
        "Grounded {} CLI session (`{}`) replayed in Canvas2D/WASM with SHA-256 digest verification.",
        t.tool, t.command
    );
    let transcript = format!("$ {}\n{}", t.command, t.output.trim_end());
    let main = el("main")
        .attr("id", "main")
        .class("wrap")
        .child(
            el("section")
                .child(
                    el("p")
                        .class("eyebrow")
                        .text(format!("TERM // {}", t.tool.to_ascii_uppercase())),
                )
                .child(el("h1").text(&t.title))
                .child(el("p").class("lede").text(&summary))
                .child(share_menu(&url, &title, "Share this terminal loop")),
        )
        .child(
            el("section")
                .attr("id", "sim")
                .child(el("h2").text("Live Deterministic Terminal Stage"))
                .child(terminal_stage(t)),
        )
        .child(
            el("section")
                .child(el("h2").text("Grounded Transcript & Digest"))
                .child(terminal_meta(t))
                .child(el("pre").class("code-block").text(&transcript))
                .child(
                    el("div").class("actions").child(
                        el("a")
                            .class("button secondary")
                            .attr("href", "/terminals/")
                            .text(format!("All {} terminal loops", c.terminals.len())),
                    ),
                ),
        );
    shell_with_export(
        c,
        &url,
        &title,
        &summary,
        Some(termsim_boot),
        Some(mp4_boot),
        main,
    )
}

/// Render `/finance/index.html` (0 scripts).
pub fn finance_index_page(c: &Content) -> El {
    let url = format!("{}finance/", c.site.origin);
    let count = c.finance.len();
    let title = format!("Financial Simulations ({count}) — {}", c.site.site_name);
    let intro = "Financial simulations in Rust and WASM, with math you can check and break. Some use recorded public series. Others use approximate or synthetic values. Each page says which.";
    let main = el("main").attr("id", "main").class("wrap").child(
        el("section")
            .child(
                el("p")
                    .class("eyebrow")
                    .text(format!("CATALOG // {count} FINANCIAL SIMULATIONS")),
            )
            .child(el("h1").text("Financial Simulations"))
            .child(el("p").class("lede").text(intro))
            .child(share_menu(&url, &title, "Share Financial Simulations"))
            .child(
                el("p")
                    .class("muted")
                    .text("Educational simulation only - not investment advice"),
            )
            .child(el("h2").text("All simulations"))
            .child(
                el("div")
                    .class("grid")
                    .children(c.finance.iter().map(finance_card)),
            ),
    );
    shell(c, &url, &title, intro, None, main)
}

fn finance_live_stage(f: &FinanceEntry, poster_src: &str) -> El {
    let canvas = el("canvas")
        .attr("data-sim-canvas", "")
        .attr("data-sim-preset", &f.preset)
        .attr("data-sim-seed", f.seed.to_string())
        .attr("width", "960")
        .attr("height", "540")
        .attr("role", "img")
        .attr(
            "aria-label",
            format!("{} interactive financial canvas", f.title),
        );
    let stage = el("div").class("sim-stage").child(canvas).child(
        el("div")
            .class("sim-poster")
            .attr("data-sim-poster", "")
            .child(
                el("img")
                    .class("poster-img")
                    .attr("src", poster_src)
                    .attr("alt", format!("{} poster preview", f.title))
                    .attr("width", "640")
                    .attr("height", "360"),
            ),
    );
    let controls = el("div")
        .class("sim-controls")
        .child(
            el("button")
                .attr("type", "button")
                .attr("data-sim-toggle", "")
                .attr("aria-pressed", "true")
                .text("Pause"),
        )
        .child(
            el("button")
                .attr("type", "button")
                .attr("data-sim-reset", "")
                .text("Reset"),
        )
        .child(
            el("button")
                .attr("type", "button")
                .attr("data-sim-scenario", "")
                .text("Cycle Scenario"),
        )
        .child(fullscreen_button());
    let readouts = el("div")
        .class("sim-readouts")
        .attr("aria-live", "polite")
        .child(
            el("p")
                .text("Steps: ")
                .child(el("span").attr("data-sim-steps", "").text("0")),
        )
        .child(
            el("p")
                .text("Invariant: ")
                .child(el("span").attr("data-sim-invariant", "").text("OK")),
        )
        .child(
            el("p")
                .text("Metric: ")
                .child(el("span").attr("data-sim-metric", "").text("0.0")),
        )
        .child(
            el("p")
                .text("Seed: ")
                .child(el("span").text(f.seed.to_string())),
        );
    el("div")
        .class("sim-stage-wrap")
        .attr("data-sim-root", "")
        .child(stage)
        .child(controls)
        .child({
            let page_url = format!("interactive.paiml.com/finance/{}/", f.slug);
            let static_contract = format!("{} | {}", f.finance_id, f.contract);
            let code_link = f.citations.iter().find(|c| !c.url.is_empty()).map_or_else(
                || format!("{} | {}", f.license_spdx, f.vintage_label()),
                |c| c.url.clone(),
            );
            mp4_export_bar(
                &f.slug,
                &f.title,
                "canvas[data-sim-canvas]",
                "[data-sim-invariant],[data-sim-metric]",
                Mp4ExportMeta {
                    url: &page_url,
                    math: &f.equation_label,
                    static_contract: &static_contract,
                    code_link: &code_link,
                },
            )
        })
        .child(readouts)
        .child(apr_editor(&f.default_spec, "Repair Financial Contract"))
}

/// Render `/finance/<slug>/index.html`.
pub fn finance_detail_page(
    c: &Content,
    f: &FinanceEntry,
    finance_boot: &str,
    mp4_boot: &str,
) -> El {
    let url = format!("{}finance/{}/", c.site.origin, f.slug);
    let title = format!("{} ({}) — {}", f.title, f.finance_id, c.site.site_name);
    let poster_src = format!("/posters/finance/{}.svg", f.slug);

    let cite_rows: Vec<El> = f
        .citations
        .iter()
        .map(|cite| {
            let source_cell = if cite.url.is_empty() {
                el("td").text(&cite.label)
            } else {
                el("td").child(
                    el("a")
                        .attr("href", &cite.url)
                        .attr("rel", "noopener")
                        .text(&cite.label),
                )
            };
            el("tr")
                .attr("data-finance-citation", "")
                .child(source_cell)
                .child(el("td").child(el("code").text(&cite.license)))
        })
        .collect();

    let meta = el("dl")
        .class("meta-grid")
        .child(
            el("div")
                .class("meta-item")
                .child(el("dt").text("Data Vintage"))
                .child(
                    el("dd")
                        .attr("data-finance-vintage", "")
                        .text(f.vintage_label()),
                ),
        )
        .child(
            el("div")
                .class("meta-item")
                .child(el("dt").text("License (SPDX)"))
                .child(
                    el("dd")
                        .attr("data-finance-license", "")
                        .text(&f.license_spdx),
                ),
        )
        .child(
            el("div")
                .class("meta-item")
                .child(el("dt").text("Dataset SHA-256"))
                .child(
                    el("dd").child(
                        el("code")
                            .attr("data-finance-sha256", "")
                            .text(&f.dataset_sha256),
                    ),
                ),
        )
        .child(
            el("div")
                .class("meta-item")
                .child(el("dt").text("WASM Bundle"))
                .child(el("dd").child(el("code").text(&f.bundle))),
        )
        .child(
            el("div")
                .class("meta-item")
                .child(el("dt").text("Mathematical Contract"))
                .child(el("dd").text(&f.contract)),
        )
        .child(
            el("div")
                .class("meta-item")
                .child(el("dt").text("Falsification & Repair"))
                .child(el("dd").text(&f.falsification)),
        );

    let main = el("main")
        .attr("id", "main")
        .class("wrap")
        .child(
            el("nav")
                .class("breadcrumb")
                .attr("aria-label", "Breadcrumb")
                .child(el("a").attr("href", "/").text("Home"))
                .text(" / ")
                .child(el("a").attr("href", "/finance/").text("Finance"))
                .text(format!(" / {}", f.finance_id)),
        )
        .child(
            el("section")
                .child(
                    el("p")
                        .class("eyebrow")
                        .text(format!("{} // {}", f.finance_id, f.license_spdx)),
                )
                .child(el("h1").text(&f.title))
                .child(el("p").class("lede").text(&f.summary))
                .child(share_menu(&url, &title, &format!("Share {}", f.title)))
                .child(finance_live_stage(f, &poster_src))
                .child(
                    el("p")
                        .class("muted")
                        .attr("data-finance-disclaimer", "")
                        .text(&f.disclaimer),
                ),
        )
        .child(
            el("section")
                .child(el("h2").text("Governing Equation & Verification Contract"))
                .child(
                    el("div")
                        .class("equation-box")
                        .child(el("p").class("muted").text(&f.equation_label))
                        .raw(&f.equation_mathml),
                )
                .child(meta),
        )
        .child(
            el("section")
                .child(el("h2").text("Data Sources & Citations"))
                .child(
                    el("table")
                        .class("data-table")
                        .attr("data-finance-citations", "")
                        .child(
                            el("thead").child(
                                el("tr")
                                    .child(el("th").text("Source or method"))
                                    .child(el("th").text("License")),
                            ),
                        )
                        .child(el("tbody").children(cite_rows)),
                ),
        );

    shell_with_export(
        c,
        &url,
        &title,
        &f.summary,
        Some(finance_boot),
        Some(mp4_boot),
        main,
    )
}

/// Render `/404.html`.
pub fn not_found_page(c: &Content) -> El {
    let url = format!("{}404.html", c.site.origin);
    let title = format!("404 Not Found — {}", c.site.site_name);
    let main = el("main").attr("id", "main").class("wrap").child(
        el("section")
            .child(el("p").class("eyebrow").text("HTTP 404"))
            .child(el("h1").text("Resource Not Found"))
            .child(el("p").class("lede").text("The requested .apr model or simulation route does not exist on interactive.paiml.com."))
            .child(
                el("div")
                    .class("actions")
                    .child(el("a").class("button").attr("href", "/").text("Back to Home"))
                    .child(el("a").class("button secondary").attr("href", "/models/").text("Browse .apr Models"))
                    .child(el("a").class("button secondary").attr("href", "/simulations/").text("Browse Simulations"))
                    .child(el("a").class("button secondary").attr("href", "/solutions/").text("Browse Solutions"))
                    .child(el("a").class("button secondary").attr("href", "/cheatsheets/").text("Browse Cheat Sheets"))
                    .child(el("a").class("button secondary").attr("href", "/math/").text("Browse Math"))
                    .child(el("a").class("button secondary").attr("href", "/games/").text("Browse Games"))
                    .child(el("a").class("button secondary").attr("href", "/games/studio/").text("Open Game Studio"))
                    .child(el("a").class("button secondary").attr("href", "/maps/").text("Browse Maps"))
                    .child(el("a").class("button secondary").attr("href", "/finance/").text("Browse Finance"))
                    .child(el("a").class("button secondary").attr("href", "/terminals/").text("Browse Terminals")),
            ),
    );
    shell(
        c,
        &url,
        &title,
        "Page not found on interactive.paiml.com.",
        None,
        main,
    )
}

/// Render `/sitemap.xml` listing all canonical URLs.
fn studio_select(
    id: &str,
    data_attr: &'static str,
    label: &str,
    opts: &[(&str, &str)],
    default_val: &str,
) -> El {
    let mut s = el("select").attr("id", id).attr(data_attr, "");
    for &(val, text) in opts {
        let mut opt = el("option").attr("value", val).text(text);
        if val == default_val {
            opt = opt.attr("selected", "");
        }
        s = s.child(opt);
    }
    el("div")
        .class("studio-field")
        .child(el("label").attr("for", id).text(label))
        .child(s)
}

fn studio_slider(
    id: &str,
    data_attr: &'static str,
    val_key: &str,
    label: &str,
    bounds: (&str, &str, &str, &str),
) -> El {
    let (min_v, max_v, step_v, init_v) = bounds;
    el("div")
        .class("studio-field")
        .child(
            el("label")
                .attr("for", id)
                .text(format!("{label}: "))
                .child(el("span").attr("data-studio-val", val_key).text(init_v)),
        )
        .child(
            el("input")
                .class("studio-slider")
                .attr("id", id)
                .attr(data_attr, "")
                .attr("type", "range")
                .attr("min", min_v)
                .attr("max", max_v)
                .attr("step", step_v)
                .attr("value", init_v),
        )
}

fn studio_brain_select(game_aprs: &AprAssets) -> El {
    let mut brain_sel = el("select")
        .attr("id", "studio-brain")
        .attr("data-studio-brain", "");
    for (slug, sha) in &game_aprs.hashes {
        let mut opt = el("option")
            .attr("value", slug)
            .attr("data-apr-url", format!("/games-apr/{slug}.apr"))
            .attr("data-sha256", sha)
            .text(format!("{slug} (APR1 412B)"));
        if slug == "game-hunter" {
            opt = opt.attr("selected", "");
        }
        brain_sel = brain_sel.child(opt);
    }
    brain_sel
}

fn attach_studio_spec_controls(pane: El) -> El {
    pane.child(studio_select(
        "studio-template",
        "data-studio-template",
        "Starter Template",
        &[
            ("elastic_duel", "2D Elastic Duel"),
            ("torus_hunter", "2D Torus Hunter"),
            ("pillar_boss_3d", "3D Pillar Boss Arena"),
            ("blank_sandbox", "Blank Primitives Sandbox"),
        ],
        "pillar_boss_3d",
    ))
    .child(studio_select(
        "studio-proj",
        "data-studio-proj",
        "Projection (Unified WebGL2)",
        &[
            ("ortho_2d", "2D Ortho"),
            ("perspective_3d", "3D Perspective"),
        ],
        "perspective_3d",
    ))
    .child(studio_select(
        "studio-topo",
        "data-studio-topo",
        "Topology",
        &[
            ("bounded_box", "Bounded Box"),
            ("flat_torus", "Flat Torus [0, L)"),
            ("gothic_nave", "Gothic Nave (4 Pillars)"),
        ],
        "gothic_nave",
    ))
    .child(studio_select(
        "studio-phys",
        "data-studio-phys",
        "Physics Solver",
        &[
            ("swept_elastic", "Swept-AABB Elastic"),
            ("gravity_thrust", "Gravity + Thrust"),
            ("se2_ray_los", "SE(2) + Ray-Cylinder LOS"),
        ],
        "se2_ray_los",
    ))
    .child(studio_slider(
        "studio-relics",
        "data-studio-relics",
        "relics",
        "Relics / Phase",
        ("0", "6", "1", "3"),
    ))
    .child(studio_slider(
        "studio-boss",
        "data-studio-boss",
        "boss",
        "Boss Phases",
        ("0", "3", "1", "3"),
    ))
    .child(studio_slider(
        "studio-speed",
        "data-studio-speed",
        "speed",
        "Entity Speed",
        ("4", "20", "1", "9"),
    ))
    .child(studio_slider(
        "studio-obstacle",
        "data-studio-obstacle",
        "obstacle",
        "Pillar Radius",
        ("0.0", "2.2", "0.1", "1.1"),
    ))
}

fn studio_builder_pane(game_aprs: &AprAssets) -> El {
    let brain_sel = studio_brain_select(game_aprs);
    let pane = el("aside")
        .class("studio-pane")
        .attr("aria-label", "Declarative Spec Builder and .apr Workbench")
        .child(el("h2").text("Declarative Spec & .apr Workbench"));
    attach_studio_spec_controls(pane).child(
        el("div")
            .class("studio-workbench")
            .child(el("h3").text(".apr PolicyMlp Workbench (APR1 412 B)"))
            .child(
                el("div")
                    .class("studio-field")
                    .child(
                        el("label")
                            .attr("for", "studio-brain")
                            .text("Pre-Trained .apr Brain"),
                    )
                    .child(brain_sel),
            )
            .child(
                el("p").class("muted").text("Digest: ").child(
                    el("span")
                        .attr("data-studio-brain-sha", "")
                        .text("sha256:--"),
                ),
            )
            .child(
                el("p")
                    .class("muted")
                    .attr("aria-live", "polite")
                    .attr("data-studio-brain-status", "")
                    .text("Loading .apr binary..."),
            )
            .child(
                el("div")
                    .class("studio-btn-row")
                    .child(
                        el("button")
                            .attr("type", "button")
                            .attr("data-studio-train", "")
                            .text("Train +50 Episodes"),
                    )
                    .child(
                        el("button")
                            .attr("type", "button")
                            .attr("data-studio-imitate", "")
                            .text("Imitate Me"),
                    )
                    .child(
                        el("button")
                            .attr("type", "button")
                            .attr("data-studio-export-apr", "")
                            .text("Export .apr"),
                    ),
            )
            .child(
                el("div")
                    .class("studio-btn-row")
                    .child(
                        el("button")
                            .attr("type", "button")
                            .attr("data-studio-export-spec", "")
                            .text("Export Spec JSON"),
                    )
                    .child(
                        el("button")
                            .attr("type", "button")
                            .attr("data-studio-export-contract", "")
                            .text("Export pv Contract"),
                    ),
            ),
    )
}

fn studio_contracts_table() -> El {
    let rows = [
        ("studio-bounds-v1", "bounds", "Bounded / [0, L) Torus"),
        ("studio-pillar-v1", "pillar", "Circle-Pillar Exclusion"),
        ("studio-swept-v1", "swept", "Swept-AABB TOI"),
        ("studio-speed-v1", "speed", "Velocity Norm Bound"),
        ("studio-relic-v1", "relic", "Relic Conservation"),
        ("studio-los-v1", "los", "Ray-Cylinder LOS"),
    ]
    .into_iter()
    .map(|(id, key, name)| {
        let is_na = key == "swept";
        let mut btn = el("button")
            .attr("type", "button")
            .attr("data-studio-mutant", key)
            .attr("aria-pressed", "false")
            .text("Break It");
        if is_na {
            btn = btn.attr("disabled", "");
        }
        el("tr")
            .child(
                el("td")
                    .child(el("code").text(id))
                    .child(el("div").class("muted").text(name)),
            )
            .child(el("td").attr("data-contract-status", key).text(if is_na {
                "N/A"
            } else {
                "PASS"
            }))
            .child(el("td").attr("data-contract-detail", key).text(if is_na {
                "N/A (non-elastic)"
            } else {
                "OK"
            }))
            .child(el("td").child(btn))
    });
    el("div").class("contract-table-wrap").child(
        el("table")
            .class("contract-table")
            .child(
                el("thead").child(
                    el("tr")
                        .child(el("th").text("Contract"))
                        .child(el("th").text("Status"))
                        .child(el("th").text("Live Check"))
                        .child(el("th").text("Mutant")),
                ),
            )
            .child(el("tbody").children(rows)),
    )
}

/// Render `/games/studio/index.html` Declarative Dual-Pane Game Studio page.
pub fn studio_page(c: &Content, game_aprs: &AprAssets, studio_boot: &str, mp4_boot: &str) -> El {
    let g = &c.game_studio;
    let url = format!("{}games/studio/", c.site.origin);
    let title = format!("{} ({}) — {}", g.title, g.studio_id, c.site.site_name);
    let stage = el("section")
        .attr("id", "sim")
        .attr("aria-label", "Live Game Studio Viewport and Contracts")
        .child(el("h2").text("Live WebGL2 Viewport & Contract Verifier"))
        .child(
            el("div")
                .class("sim-stage-wrap")
                .attr("data-sim-root", "")
                .attr("data-sim-preset", "pillar_boss_3d")
                .attr("tabindex", "0")
                .attr("role", "region")
                .attr("aria-label", "Declarative Game Studio interactive stage")
                .child(
                    el("div")
                        .class("sim-stage")
                        .child(
                            el("canvas")
                                .attr("data-sim-canvas", "")
                                .attr("data-sim-preset", "pillar_boss_3d")
                                .attr("width", "960")
                                .attr("height", "540")
                                .attr("tabindex", "0")
                                .attr("role", "img")
                                .attr(
                                    "aria-label",
                                    "Unified 2D and 3D WebGL2 Game Studio viewport",
                                ),
                        )
                        .child(
                            el("div")
                                .class("sim-poster")
                                .attr("data-sim-poster", "")
                                .child(
                                    el("img")
                                        .class("poster-img")
                                        .attr("src", "/posters/games/studio.svg")
                                        .attr("alt", "Declarative Dual-Pane Game Studio preview")
                                        .attr("width", "640")
                                        .attr("height", "360"),
                                ),
                        ),
                )
                .child(touch_arcade_pad("FIRE", "Fire or Action", None))
                .child(
                    el("div")
                        .class("sim-controls")
                        .child(
                            el("button")
                                .attr("type", "button")
                                .attr("data-sim-toggle", "")
                                .attr("aria-pressed", "true")
                                .text("Pause"),
                        )
                        .child(
                            el("button")
                                .attr("type", "button")
                                .attr("data-sim-reset", "")
                                .text("Reset"),
                        )
                        .child(
                            el("button")
                                .attr("type", "button")
                                .attr("data-sim-scenario", "")
                                .attr("aria-pressed", "true")
                                .text("Mode: AI"),
                        )
                        .child(fullscreen_button()),
                )
                .child({
                    let static_contract = format!("{} | {}", g.studio_id, g.contract);
                    mp4_export_bar(
                        &g.slug,
                        &g.title,
                        "canvas[data-sim-canvas]",
                        "[data-sim-invariant],[data-sim-metric]",
                        Mp4ExportMeta {
                            url: "interactive.paiml.com/games/studio/",
                            math: &g.equation_label,
                            static_contract: &static_contract,
                            code_link: "github.com/paiml/aprender (gamestudio)",
                        },
                    )
                })
                .child(
                    el("div")
                        .class("sim-readouts")
                        .attr("aria-live", "polite")
                        .child(
                            el("p")
                                .text("Steps: ")
                                .child(el("span").attr("data-sim-steps", "").text("0")),
                        )
                        .child(
                            el("p").text("Invariant: ").child(
                                el("span")
                                    .attr("data-sim-invariant", "")
                                    .text("OK (5/5 PASS)"),
                            ),
                        )
                        .child(
                            el("p").text("Telemetry: ").child(
                                el("span")
                                    .attr("data-sim-metric", "")
                                    .text("score=0 hp=3 charge=0/3 v=0.00"),
                            ),
                        )
                        .child(
                            el("p")
                                .text("Seed: ")
                                .child(el("span").text(g.seed.to_string())),
                        ),
                )
                .child(
                    el("p")
                        .class("kbd-legend")
                        .child(el("kbd").text("WASD"))
                        .text(" / ")
                        .child(el("kbd").text("Arrows"))
                        .text(" Move · ")
                        .child(el("kbd").text("Space"))
                        .text(" Beam · ")
                        .child(el("kbd").text("P"))
                        .text(" Pause · ")
                        .child(el("kbd").text("R"))
                        .text(" Reset · ")
                        .child(el("kbd").text("M"))
                        .text(" AI/Human · ")
                        .child(el("kbd").text("Esc"))
                        .text(" Blur · Drag/Wheel Orbit"),
                ),
        )
        .child(el("h3").text("6 Primitive-Gated Contracts & Break-It Mutants"))
        .child(
            el("div")
                .class("table-scroll")
                .child(studio_contracts_table()),
        )
        .child(el("h3").text("Exported Spec / pv validate YAML Preview"))
        .child(
            el("pre")
                .class("code-block")
                .attr("data-studio-preview", "")
                .text(&g.contract_yaml),
        );

    let main = el("main").attr("id", "main").class("wrap game-page").child(
        el("article")
            .child(
                el("div")
                    .class("game-hero")
                    .child(
                        el("p")
                            .class("eyebrow")
                            .text(format!("{} // 2D+3D WEBGL2 + APR1 STUDIO", g.studio_id)),
                    )
                    .child(el("h1").text(&g.title))
                    .child(el("p").class("lede").text(&g.summary))
                    .child(share_menu(&url, &title, "Share Declarative Game Studio")),
            )
            .child(
                el("section")
                    .class("studio-grid")
                    .attr("data-studio-app", "")
                    .child(studio_builder_pane(game_aprs))
                    .child(stage),
            )
            .child(el("h2").text("Verification Equation & Contract Schema"))
            .child(
                el("div")
                    .class("math-box")
                    .child(el("p").class("muted").text(&g.equation_label))
                    .raw(&g.equation_mathml),
            )
            .child(el("p").text(format!("Contract source: {}", g.contract)))
            .child(
                el("div")
                    .class("actions")
                    .child(
                        el("a")
                            .class("button secondary")
                            .attr("href", "/games/")
                            .text("All 2D Arcade Games"),
                    )
                    .child(
                        el("a")
                            .class("button secondary")
                            .attr("href", "/simulations/")
                            .text("All Simulations"),
                    )
                    .child(
                        el("a")
                            .class("button secondary")
                            .attr("href", "/models/")
                            .text("All .apr Models"),
                    ),
            ),
    );
    shell_with_export(
        c,
        &url,
        &title,
        &g.summary,
        Some(studio_boot),
        Some(mp4_boot),
        main,
    )
}

/// Render `/maps/index.html` (0 scripts, strict CSP, gallery landing page).
pub fn maps_index_page(c: &Content) -> El {
    let url = format!("{}maps/", c.site.origin);
    let title = format!(
        "Interactive Maps & Geospatial Atlases — {}",
        c.site.site_name
    );
    let desc = "Pure-Rust WASM AlbersUsa hex choropleth maps backed by U.S. Federal Public Domain (US-Gov-PD) datasets with cryptographic source checksums.";
    let m = &c.maps_atlas;
    let lens_cards: Vec<El> = m
        .lens
        .iter()
        .map(|l| {
            let res_badge = if l.spatial_resolution == "state_level_only_n51" {
                "[State-Level, N=51]"
            } else {
                "County Hex + State (N=51)"
            };
            el("article")
                .class("card")
                .child(
                    el("div")
                        .class("card-meta")
                        .child(el("span").class("badge").text(&l.palette))
                        .child(el("span").class("badge").text(res_badge))
                        .child(el("span").class("badge").text(&l.license_spdx)),
                )
                .child(el("h3").text(&l.slug))
                .child(el("p").class("muted").text(format!(
                    "{} ({}) — scale {}, aggregation {}",
                    l.agency, l.dataset_id, l.scale, l.aggregation_mode
                )))
        })
        .collect();
    let main = el("main")
        .attr("id", "main")
        .class("wrap")
        .child(
            el("section")
                .child(el("p").class("eyebrow").text("APR-MAP-001 // GEOSPATIAL WASM"))
                .child(el("h1").text("Interactive Maps & Geospatial Atlases"))
                .child(el("p").class("lede").text(desc))
                .child(share_menu(&url, &title, "Share Maps Gallery")),
        )
        .child(
            el("section")
                .attr("id", "featured-atlas")
                .child(el("h2").text("Shipped Atlases"))
                .child(
                    el("div").class("grid").child(
                        el("article")
                            .class("card")
                            .child(
                                el("img")
                                    .class("poster-img")
                                    .attr("src", "/posters/maps/us-economic-atlas.svg")
                                    .attr("alt", "U.S. Economic Atlas hex choropleth preview")
                                    .attr("width", "640")
                                    .attr("height", "360")
                                    .attr("loading", "lazy"),
                            )
                            .child(
                                el("div")
                                    .class("card-meta")
                                    .child(el("span").class("badge").text("APR-MAP-001"))
                                    .child(el("span").class("badge live").text("LIVE CANVAS2D"))
                                    .child(el("span").class("badge").text(format!(
                                        "{}-{}",
                                        m.year_range[0], m.year_range[1]
                                    ))),
                            )
                            .child(
                                el("h3").child(
                                    el("a")
                                        .attr("href", "/maps/us-economic-atlas/")
                                        .text("U.S. Economic Atlas (50 States + DC)"),
                                ),
                            )
                            .child(el("p").class("muted").text("8 US-Gov-PD federal lenses with 3-layer offscreen ImageData compositing, OKLab LUTs, 0.35x Alaska inset disclosure, and loopback-only live delta feed.")),
                    ),
                ),
        )
        .child(
            el("section")
                .attr("id", "lenses")
                .child(el("h2").text("8 US-Gov-PD Federal Lenses"))
                .child(el("div").class("grid").children(lens_cards)),
        );
    shell_with_csp(c, &url, &title, desc, None, None, main)
}

fn maps_atlas_controls(m: &MapsDatasetLock) -> El {
    let mut lens_select = el("select")
        .attr("id", "maps-lens-select")
        .attr("data-maps-lens", "");
    for &(val, label) in MAPS_LENS_OPTIONS {
        let mut opt = el("option").attr("value", val).text(label);
        if val == "0" {
            opt = opt.attr("selected", "");
        }
        lens_select = lens_select.child(opt);
    }
    el("div")
        .class("sim-controls")
        .child(el("label").attr("for", "maps-lens-select").text("Lens"))
        .child(lens_select)
        .child(
            el("div")
                .class("maps-year-group")
                .child(
                    el("label")
                        .attr("for", "maps-year-slider")
                        .text("Year ")
                        .child(el("span").attr("data-maps-year-label", "").text("2024")),
                )
                .child(
                    el("input")
                        .attr("type", "range")
                        .attr("id", "maps-year-slider")
                        .attr("data-maps-year", "")
                        .attr("min", m.year_range[0].to_string())
                        .attr("max", m.year_range[1].to_string())
                        .attr("step", "1")
                        .attr("value", m.year_range[1].to_string()),
                ),
        )
        .child(
            el("button")
                .attr("type", "button")
                .attr("data-maps-play", "")
                .attr("aria-pressed", "false")
                .text("Play"),
        )
        .child(
            el("button")
                .attr("type", "button")
                .attr("data-maps-zoom-in", "")
                .attr("aria-label", "Zoom in")
                .text("+"),
        )
        .child(
            el("button")
                .attr("type", "button")
                .attr("data-maps-zoom-out", "")
                .attr("aria-label", "Zoom out")
                .text("-"),
        )
        .child(
            el("button")
                .attr("type", "button")
                .attr("data-maps-reset", "")
                .text("Reset"),
        )
        .child(
            el("span")
                .class("badge")
                .attr("data-maps-status", "")
                .text("Offline: static bundle"),
        )
}

fn maps_atlas_stage_col(m: &MapsDatasetLock) -> El {
    let stage = el("div")
        .class("sim-stage maps-stage")
        .child(
            el("canvas")
                .attr("role", "img")
                .attr(
                    "aria-label",
                    "U.S. Economic Atlas 50-state plus DC hex choropleth",
                )
                .attr("width", "960")
                .attr("height", "560"),
        )
        .child(
            el("div")
                .class("sim-poster")
                .attr("data-maps-poster", "")
                .child(
                    el("img")
                        .class("poster-img")
                        .attr("src", "/posters/maps/us-economic-atlas.svg")
                        .attr("alt", "U.S. Economic Atlas choropleth preview")
                        .attr("width", "640")
                        .attr("height", "360"),
                ),
        );
    let kbd_legend = el("div")
        .class("kbd-legend")
        .child(el("kbd").text("Space"))
        .child(el("span").text("Play/Pause"))
        .child(el("kbd").text("Left/Right"))
        .child(el("span").text("Step Year"))
        .child(el("kbd").text("1-8"))
        .child(el("span").text("Switch Lens"))
        .child(el("kbd").text("+/-/0"))
        .child(el("span").text("Zoom / Reset View"))
        .child(el("kbd").text("Shift+Click"))
        .child(el("span").text("Brush Hex"))
        .child(el("kbd").text("Esc"))
        .child(el("span").text("Clear Selection"));
    el("div")
        .class("maps-stage-col")
        .child(maps_atlas_controls(m))
        .child({
            let static_contract = format!(
                "APR-MAP-001 | {} | {}-{}",
                m.projection, m.year_range[0], m.year_range[1]
            );
            mp4_export_bar(
                "us-economic-atlas",
                "U.S. Economic Atlas",
                "[data-maps-atlas] canvas",
                "[data-maps-status],[data-maps-stats]",
                Mp4ExportMeta {
                    url: "interactive.paiml.com/maps/us-economic-atlas/",
                    math: "Albers Equal-Area Conic (US-Gov-PD, n=51)",
                    static_contract: &static_contract,
                    code_link: "github.com/paiml/aprender (maps)",
                },
            )
        })
        .child(stage)
        .child(
            el("p").class("notice maps-disclosure").text(format!(
                "Projection disclosure ({}): Alaska inset scaled {}x linear ({}x area); spatial weights use true geographic ALAND (km2). Missing series (2000-2005 ACS B19083 Gini) render with 45-degree diagonal NA hatching.",
                m.projection, m.alaska_inset_linear_scale, m.alaska_inset_area_scale
            )),
        )
        .child(
            el("div").class("sim-readouts").child(
                el("p")
                    .attr("data-maps-stats", "")
                    .text("Median Household Income (2024 USD) | n=51 | 2000-2024 US-Gov-PD"),
            ),
        )
        .child(kbd_legend)
}

fn maps_atlas_dock() -> El {
    let sort_btn = |key: &str, label: &str| {
        el("th").child(
            el("button")
                .attr("type", "button")
                .attr("data-maps-sort", key)
                .text(label),
        )
    };
    el("aside")
        .class("maps-dock")
        .attr("aria-label", "Jurisdiction rankings and methodology")
        .child(el("h2").text("Jurisdiction Rankings (50 States + DC)"))
        .child(
            el("div")
                .class("card-meta")
                .child(el("span").class("badge").text("[State-Level, N=51]"))
                .child(el("span").class("badge").text("EIA Energy Lenses")),
        )
        .child(
            el("div").class("table-scroll").child(
                el("table")
                    .class("contract-table maps-table")
                    .child(
                        el("thead").child(
                            el("tr")
                                .child(el("th").text("#"))
                                .child(sort_btn("state", "State"))
                                .child(sort_btn("value", "Value"))
                                .child(sort_btn("yoy", "YoY")),
                        ),
                    )
                    .child(
                        el("tbody").attr("data-maps-table-body", "").child(
                            el("tr")
                                .child(el("td").text("1"))
                                .child(el("td").text("US"))
                                .child(el("td").text("--"))
                                .child(el("td").text("--")),
                        ),
                    ),
            ),
        )
        .child(
            el("p").class("notice maps-disclosure").text(
                "Methodology disclosure: Ecological fallacy & Simpson's paradox apply to aggregated spatial units; Census ACS estimates carry 90% MOE; EIA electricity lenses (Renewable Share, MWh per Capita) are [State-Level, N=51] only.",
            ),
        )
}

fn maps_atlas_lineage(m: &MapsDatasetLock) -> El {
    let lens_rows: Vec<El> = m
        .lens
        .iter()
        .map(|l| {
            let res = if l.spatial_resolution == "state_level_only_n51" {
                "[State-Level, N=51]"
            } else {
                "County Hex + State (N=51)"
            };
            el("tr")
                .child(el("td").text(&l.slug))
                .child(el("td").text(&l.agency))
                .child(el("td").text(&l.dataset_id))
                .child(el("td").text(res))
                .child(el("td").text(format!("{} / {}", l.scale, l.palette)))
        })
        .collect();
    let meta_item = |label: &str, val: String| {
        el("div")
            .class("meta-item")
            .child(el("dt").text(label))
            .child(el("dd").text(val))
    };
    el("section")
        .attr("id", "data-lineage")
        .child(el("h2").text("Data Lineage & Source Checksums (US-Gov-PD)"))
        .child(
            el("dl")
                .class("meta-grid")
                .child(meta_item(
                    "Projection & Crosswalk",
                    format!(
                        "{} | {} | CPI Base {}",
                        m.projection, m.fips_crosswalk_vintage, m.cpi_base_year
                    ),
                ))
                .child(meta_item(
                    "Source Table SHA-256",
                    m.source_table_sha256.clone(),
                ))
                .child(meta_item("WASM SHA-256", m.wasm_sha256.clone()))
                .child(meta_item("Bundle SHA-256", m.bundle_sha256.clone())),
        )
        .child(
            el("div").class("table-scroll").child(
                el("table")
                    .class("contract-table")
                    .child(
                        el("thead").child(
                            el("tr")
                                .child(el("th").text("Lens"))
                                .child(el("th").text("Agency"))
                                .child(el("th").text("Dataset ID"))
                                .child(el("th").text("Resolution"))
                                .child(el("th").text("Scale / Palette")),
                        ),
                    )
                    .child(el("tbody").children(lens_rows)),
            ),
        )
}

/// Render `/maps/us-economic-atlas/index.html` booting `/maps/maps_boot.<16hex>.js` with strict CSP.
pub fn maps_atlas_page(c: &Content, maps_boot: &str, mp4_boot: &str) -> El {
    let url = format!("{}maps/us-economic-atlas/", c.site.origin);
    let title = format!("U.S. Economic Atlas (2000-2024) — {}", c.site.site_name);
    let desc = "Pure-Rust WASM AlbersUsa hex choropleth across 50 states + DC (2000-2024) with 8 US-Gov-PD lenses, OKLab palettes, Alaska 0.35x inset disclosure, and ecological fallacy methodology.";
    let main = el("main")
        .attr("id", "main")
        .class("wrap")
        .child(
            el("section")
                .child(
                    el("p")
                        .class("eyebrow")
                        .text("APR-MAP-001 // PURE-RUST WASM ATLAS"),
                )
                .child(el("h1").text("U.S. Economic Atlas (2000-2024)"))
                .child(el("p").class("lede").text(desc))
                .child(share_menu(&url, &title, "Share U.S. Economic Atlas")),
        )
        .child(
            el("section")
                .attr("id", "atlas")
                .class("maps-layout")
                .attr("data-maps-atlas", "")
                .attr("tabindex", "0")
                .attr("role", "region")
                .attr(
                    "aria-label",
                    "U.S. Economic Atlas interactive hex choropleth",
                )
                .child(maps_atlas_stage_col(&c.maps_atlas))
                .child(maps_atlas_dock()),
        )
        .child(maps_atlas_lineage(&c.maps_atlas));

    shell_with_csp_and_export(
        c,
        &url,
        &title,
        desc,
        Some(maps_boot),
        Some(mp4_boot),
        Some(MAPS_CSP),
        main,
    )
}

fn push_section_urls<'a>(
    urls: &mut Vec<String>,
    origin: &str,
    section: &str,
    slugs: impl Iterator<Item = &'a str>,
) {
    urls.push(format!("{origin}{section}/"));
    for slug in slugs {
        urls.push(format!("{origin}{section}/{slug}/"));
    }
}

/// Render `/sitemap.xml` listing all canonical URLs.
pub fn sitemap_xml(c: &Content) -> String {
    let cap = 11 + c.product_count();
    let mut urls = Vec::with_capacity(cap);
    let o = &c.site.origin;
    urls.push(o.clone());
    push_section_urls(
        &mut urls,
        o,
        "models",
        c.models.iter().map(|m| m.slug.as_str()),
    );
    push_section_urls(
        &mut urls,
        o,
        "simulations",
        c.simulations.iter().map(|s| s.slug.as_str()),
    );
    push_section_urls(
        &mut urls,
        o,
        "solutions",
        c.solutions.iter().map(|s| s.slug.as_str()),
    );
    push_section_urls(
        &mut urls,
        o,
        "cheatsheets",
        c.cheatsheets.iter().map(|s| s.slug.as_str()),
    );
    push_section_urls(&mut urls, o, "math", c.math.iter().map(|m| m.slug.as_str()));
    push_section_urls(
        &mut urls,
        o,
        "games",
        c.games.iter().map(|g| g.slug.as_str()),
    );
    urls.push(format!("{o}games/studio/"));
    urls.push(format!("{o}maps/"));
    urls.push(format!("{o}maps/us-economic-atlas/"));
    push_section_urls(
        &mut urls,
        o,
        "terminals",
        c.terminals.iter().map(|t| t.slug.as_str()),
    );
    push_section_urls(
        &mut urls,
        o,
        "finance",
        c.finance.iter().map(|f| f.slug.as_str()),
    );
    push_section_urls(
        &mut urls,
        o,
        "notebooks",
        c.notebooks.iter().map(|n| n.slug.as_str()),
    );
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n");
    for u in urls {
        out.push_str("  <url><loc>");
        out.push_str(&escape_text(&u));
        out.push_str("</loc></url>\n");
    }
    out.push_str("</urlset>\n");
    out
}

/// Render `/robots.txt`.
pub fn robots_txt(c: &Content) -> String {
    format!(
        "User-agent: *\nAllow: /\nSitemap: {}sitemap.xml\n",
        c.site.origin
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn test_boot_map() -> BTreeMap<String, String> {
        [
            ("sim", "s"),
            ("demos", "d"),
            ("agents", "a"),
            ("cloud", "c"),
            ("apr_rt", "r"),
            ("bashrs", "b"),
            ("math", "m"),
            ("math2", "m2"),
            ("energy", "e"),
            ("bio", "i"),
            ("aero", "o"),
            ("tierb", "t"),
            ("chaos", "h"),
            ("quant", "q"),
            ("opt", "p"),
            ("labs", "l"),
            ("games2d", "g2"),
            ("games3d", "g3"),
            ("dracula3d", "gd"),
            ("gamestudio", "g"),
            ("maps", "mp"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
    }

    #[test]
    fn fallback_static_render_paths_remain_sound() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../content");
        let c = crate::content::load(&root).expect("real content");
        let _ = crate::html::render_doc(&crate::models_page::model_detail_page(
            &c,
            &c.models[0],
            &"a".repeat(64),
            &std::collections::BTreeMap::new(),
            "apr_rt/boot.js",
            "mp4-export/mp4_export_boot.0123456789abcdef.js",
        ));
        let mut s = c.simulations[0].clone();
        s.bundle = "static".into();
        let boots_map = test_boot_map();
        let boots = BootScripts::new(boots_map.clone());
        assert!(boots.require("sim").is_ok());
        assert!(boots.require("missing").is_err());

        let mut s3d = s.clone();
        s3d.bundle = "sim3d-pack-01".into();
        let card3d = crate::html::render_doc(&el("div").child(sim_card(&s3d)));
        assert!(card3d.contains("LIVE WEBGL2"));
        let card = crate::html::render_doc(&el("div").child(sim_card(&s)));
        assert!(card.contains("CONTRACT + POSTER"));
        let page_html = crate::html::render_doc(&simulation_detail_page(&c, &s, &boots, None));
        assert!(page_html.contains("posters/simulations/"));
        let mut s_apr = s.clone();
        s_apr.bundle = "sim-pack-02".into();
        s_apr.preset = "pid_inverted_pendulum".into();
        s_apr.apr_blob = Some("cartpole-policy.apr".into());
        let mut boots_with_sp02 = boots_map;
        boots_with_sp02.insert("sim-pack-02".into(), "sp02".into());
        let sp02_boots = BootScripts::new(boots_with_sp02);
        let sapr_html = crate::html::render_doc(&simulation_detail_page(
            &c,
            &s_apr,
            &sp02_boots,
            Some(&"b".repeat(64)),
        ));
        assert!(sapr_html.contains("data-apr-url=\"/games-apr/cartpole-policy.apr\""));
        assert!(sapr_html.contains("Fix .apr Policy &amp; Contract"));
    }

    #[test]
    fn game_pages_and_default_apr_specs_remain_sound() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../content");
        let c = crate::content::load(&root).expect("real content");
        let boots = BootScripts::new(test_boot_map());
        let games_idx = crate::html::render_doc(&games_index_page(&c));
        assert!(games_idx.contains("games/pong/"));
        assert!(games_idx.contains("games/battlezone-3d/"));
        assert!(games_idx.contains("games/dracula-boss-3d/"));
        assert!(games_idx.contains("LIVE CANVAS2D"));
        assert!(games_idx
            .contains("og:image\" content=\"https://interactive.paiml.com/posters/site-og.png\""));
        assert!(games_idx.contains("og:type\" content=\"website\""));
        assert!(games_idx.contains("twitter:card\" content=\"summary_large_image\""));
        assert!(games_idx.contains("og:image:width\" content=\"1200\""));
        assert!(games_idx.contains("og:image:height\" content=\"630\""));
        assert!(games_idx.contains("og:image:alt\" content=\""));
        let g3d = c.games.iter().find(|g| g.is_3d()).unwrap();
        let g2d = c
            .games
            .iter()
            .find(|g| !g.is_3d() && g.apr_blob.is_none())
            .unwrap();
        let drac = c.games.iter().find(|g| g.bundle == "dracula3d").unwrap();
        let g_apr = c.games.iter().find(|g| g.apr_blob.is_some()).unwrap();
        assert!(
            crate::html::render_doc(&game_detail_page(&c, g3d, &boots, None))
                .contains("data-sim-root")
        );
        let g2_html = crate::html::render_doc(&game_detail_page(&c, g2d, &boots, None));
        assert!(g2_html.contains("kbd-legend"));
        assert!(g2_html.contains("EMC Reference"));
        let d_html = crate::html::render_doc(&game_detail_page(&c, drac, &boots, None));
        assert!(d_html.contains("games/dracula-boss-3d/"));
        assert!(d_html.contains("/gd"));
        assert!(
            g2_html.contains("og:image\" content=\"https://interactive.paiml.com/posters/games/")
        );
        assert!(g2_html.contains(".png\""));
        assert!(g2_html.contains("og:type\" content=\"article\""));
        let nb_og = default_og_image(
            &c.site.origin,
            "https://interactive.paiml.com/notebooks/anscombe-simpson-paradox/",
        );
        assert_eq!(
            nb_og,
            "https://interactive.paiml.com/posters/notebooks/anscombe-simpson-paradox.png"
        );
        let gapr_html =
            crate::html::render_doc(&game_detail_page(&c, g_apr, &boots, Some(&"a".repeat(64))));
        assert!(gapr_html.contains("Fix .apr Policy &amp; Contract"));
        assert!(gapr_html.contains("data-apr-url=\"/games-apr/pac-maze-ghost.apr\""));
        for (preset, needle) in [
            ("frogger_2d", "min_safe_gap"),
            ("pac_maze_2d", "policy_w0="),
            ("missile_command_2d", "blast_radius="),
            ("centipede_2d", "link_stride="),
            ("flappy_physics_2d", "pipe_gap="),
            ("galaga_2d", "dive_max_y="),
            ("coupled_oscillators_2d", "e0="),
            ("game_of_life_2d", "born_mask="),
            ("mdp_value_iteration", "gamma="),
            ("pid_inverted_pendulum", "kp="),
            ("wave_equation_2d", "max_energy="),
            ("reaction_diffusion_gs", "du="),
            ("grid_2048", "merge_ratio="),
            ("minesweeper_2d", "mine_count="),
            ("brachistochrone_lab", "curvature="),
            ("mandelbrot_zoom", "escape_radius="),
            ("tower_defense_2d", "max_dps_budget="),
            ("astar_dijkstra_lab", "mud_cost="),
            ("pinball_2d", "restitution="),
            ("epidemic_seir_spatial", "diff="),
            ("heat_runner_2d", "source_heat="),
            ("heat_equation_2d", "alpha="),
            ("raymarch_sdf_3d", "step_mult="),
        ] {
            assert!(
                default_apr_spec(preset).contains(needle),
                "{preset} missing {needle}"
            );
        }
        assert_eq!(default_apr_spec("unknown"), "");
        let maps_idx = crate::html::render_doc(&maps_index_page(&c));
        assert!(maps_idx.contains("/maps/us-economic-atlas/"));
        assert!(maps_idx.contains("Content-Security-Policy"));
        let maps_pg = crate::html::render_doc(&maps_atlas_page(
            &c,
            "maps/maps_boot.0123456789abcdef.js",
            "mp4-export/mp4_export_boot.0123456789abcdef.js",
        ));
        assert!(maps_pg.contains("data-maps-atlas"));
        assert!(maps_pg.contains("0.35x"));
        assert!(maps_pg.contains("[State-Level, N=51]"));
        assert!(maps_pg.contains("Ecological fallacy"));
        assert!(!maps_pg.to_ascii_lowercase().contains("proven"));
        let cs_html = crate::html::render_doc(&cheatsheet_detail_page(&c, &c.cheatsheets[0]));
        assert!(cs_html.contains("data-cheatsheet-board"));
        assert!(cs_html.contains("class=\"sheet-panel\""));
        assert!(!cs_html.contains("class=\"poster-img\""));
        assert!(cs_html
            .contains("og:image\" content=\"https://interactive.paiml.com/posters/cheatsheets/"));
    }

    #[test]
    fn pack_game_touch_pads_render_expected_controls() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../content");
        let c = crate::content::load(&root).expect("real content");
        let boots = BootScripts::new(BTreeMap::new());
        let expected: &[(&str, &[&str])] = &[
            ("missile_command_2d", &[">FIRE</button>"]),
            ("centipede_2d", &[">FIRE</button>"]),
            ("flappy_physics_2d", &[">FLAP</button>"]),
            ("galaga_2d", &[">FIRE</button>"]),
            ("heat_runner_2d", &[">NEXT</button>"]),
            ("grid_2048", &[">STEP</button>"]),
            ("tunnel_runner_3d", &[">FOLD</button>"]),
            ("minesweeper_2d", &[">REVEAL</button>", ">FLAG</button>"]),
            (
                "tower_defense_2d",
                &[">PLACE</button>", ">UPGRADE</button>"],
            ),
            (
                "pinball_2d",
                &[">L-FLIP</button>", ">R-FLIP</button>", ">PLUNGE</button>"],
            ),
        ];
        for (preset, tokens) in expected {
            let g = c
                .games
                .iter()
                .find(|g| g.preset == *preset)
                .expect("expected game preset shipped");
            let html = crate::html::render_doc(&game_detail_page(&c, g, &boots, None));
            for tok in *tokens {
                assert!(html.contains(tok), "{preset} missing {tok}");
            }
        }
        let minimal_bar = crate::html::render_doc(&mp4_export_bar(
            "minimal-sim",
            "Minimal",
            "canvas",
            "",
            Mp4ExportMeta {
                url: "https://interactive.paiml.com/simulations/minimal/",
                math: "",
                static_contract: "",
                code_link: "",
            },
        ));
        assert!(minimal_bar.contains("data-mp4-url=\"interactive.paiml.com/simulations/minimal/\""));
        assert!(!minimal_bar.contains("data-mp4-math"));
        assert!(!minimal_bar.contains("data-mp4-static-contract"));
        assert!(!minimal_bar.contains("data-mp4-code-link"));
    }

    /// The flagship pages claim no more than their simulations do.
    #[test]
    fn flagship_text_matches_what_the_simulations_do() {
        let bench = crate::html::render_doc(&mlops_workbench());
        assert!(bench.contains("SHA-256 FinOps Receipt"));
        assert!(!bench.contains("Signed"), "the receipt hash has no key");
        let labs = include_str!("../../content/simulations/labs.toml");
        assert!(!labs.contains("bin-packing"), "the scheduler spreads pods");
        assert!(!labs.contains("Exact GiB"), "memory sizes are estimates");
        assert!(labs.contains("simulated ZRAM"));
    }
}
