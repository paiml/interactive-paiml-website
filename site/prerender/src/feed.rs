//! Machine-readable Content Marketing Bot Feed (`marketing-feed.json`)
//! and human-in-the-loop Markdown draft queue generator (`render_marketing_drafts`).

use crate::content::{
    CheatSheetEntry, Content, FinanceEntry, GameEntry, GameStudioEntry, MapsDatasetLock, MathEntry,
    ModelEntry, NotebookEntry, SimulationEntry, SolutionEntry, TerminalEntry,
};
use crate::html::url_encode;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

const SHARE_TAGLINE: &str = "via interactive.paiml.com | aprender | paiml.com";
const X_MAX_WEIGHTED: usize = 280;
const X_URL_WEIGHT: usize = 23;

#[derive(Serialize, Deserialize)]
struct CtaLinks {
    aprender: String,
    newsletter: String,
    courses: String,
    noahgift: String,
    interactive: String,
    paiml: String,
}

#[derive(Serialize, Deserialize)]
struct FeedItem {
    kind: String,
    id: String,
    slug: String,
    title: String,
    summary: String,
    url: String,
    poster_url: String,
    contract: String,
    receipt_sha256: String,
    embed_capable: bool,
    pack: String,
    share_x_url: String,
    share_linkedin_url: String,
    cta_links: CtaLinks,
}

#[derive(Serialize, Deserialize)]
struct MarketingFeed {
    schema_version: String,
    generated_by: String,
    items: Vec<FeedItem>,
}

#[derive(Serialize)]
struct ApiCatalog {
    schema_version: String,
    api_version: String,
    origin: String,
    generated_by: String,
    item_count: usize,
    embed_capable_count: usize,
    kinds: BTreeMap<String, usize>,
    items: Vec<FeedItem>,
}

#[derive(Serialize)]
struct SurfaceDescriptor {
    id: String,
    transport: String,
    protocol: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    protocol_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    binary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    crate_name: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    endpoints: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    commands: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    tools: Vec<String>,
}

#[derive(Serialize)]
struct ApiSurfaces {
    schema_version: String,
    api_version: String,
    origin: String,
    generated_by: String,
    surfaces: Vec<SurfaceDescriptor>,
}

fn sha256_hex(parts: &[&str]) -> String {
    let mut h = Sha256::new();
    for part in parts {
        h.update(part.as_bytes());
        h.update(b"\n");
    }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn ctas() -> CtaLinks {
    CtaLinks {
        aprender: "https://github.com/paiml/aprender".into(),
        newsletter: "https://noahgift.com/#newsletter".into(),
        courses: "https://noahgift.com/courses/".into(),
        noahgift: "https://noahgift.com/".into(),
        interactive: "https://interactive.paiml.com/".into(),
        paiml: "https://paiml.com/".into(),
    }
}

fn share_urls(title: &str, url: &str) -> (String, String) {
    let tweet = format!("{title} — {SHARE_TAGLINE}");
    let x = format!(
        "https://x.com/intent/tweet?text={}&url={}",
        url_encode(&tweet),
        url_encode(url)
    );
    let li = format!(
        "https://www.linkedin.com/sharing/share-offsite/?url={}",
        url_encode(url)
    );
    (x, li)
}

/// Deterministic 64-hex receipt digest for a verified solution.
pub fn solution_receipt_sha256(s: &SolutionEntry) -> String {
    sha256_hex(&[
        &s.source_code,
        &s.contract_yaml,
        &s.command,
        &s.result_output,
        &s.receipt_version,
    ])
}

/// Deterministic 64-hex receipt digest for a verified cheat sheet.
pub fn cheatsheet_receipt_sha256(s: &CheatSheetEntry) -> String {
    sha256_hex(&[
        &s.contract_toml,
        &s.verified_code,
        &s.command,
        &s.result_output,
        &s.receipt_version,
    ])
}

fn model_item(origin: &str, m: &ModelEntry) -> FeedItem {
    let url = format!("{origin}models/{}/", m.slug);
    let (share_x_url, share_linkedin_url) = share_urls(&m.title, &url);
    FeedItem {
        kind: "model".into(),
        id: m.model_id.clone(),
        slug: m.slug.clone(),
        title: m.title.clone(),
        summary: m.summary.clone(),
        poster_url: format!("{origin}posters/models/{}.svg", m.slug),
        url,
        contract: m.contract.clone(),
        receipt_sha256: sha256_hex(&[&m.model_id, &m.format, &m.cli_run, &m.contract]),
        embed_capable: true,
        pack: "apr_rt".into(),
        share_x_url,
        share_linkedin_url,
        cta_links: ctas(),
    }
}

fn sim_item(origin: &str, s: &SimulationEntry) -> FeedItem {
    let url = format!("{origin}simulations/{}/", s.slug);
    let (share_x_url, share_linkedin_url) = share_urls(&s.title, &url);
    let seed = s.seed.to_string();
    FeedItem {
        kind: "simulation".into(),
        id: s.experiment_id.clone(),
        slug: s.slug.clone(),
        title: s.title.clone(),
        summary: s.summary.clone(),
        poster_url: format!("{origin}posters/simulations/{}.svg", s.slug),
        url,
        contract: s.contract.clone(),
        receipt_sha256: sha256_hex(&[&s.experiment_id, &s.emc_ref, &seed, &s.contract]),
        embed_capable: true,
        pack: s.bundle.clone(),
        share_x_url,
        share_linkedin_url,
        cta_links: ctas(),
    }
}

fn solution_item(origin: &str, s: &SolutionEntry) -> FeedItem {
    let url = format!("{origin}solutions/{}/", s.slug);
    let (share_x_url, share_linkedin_url) = share_urls(&s.title, &url);
    FeedItem {
        kind: "solution".into(),
        id: s.solution_id.clone(),
        slug: s.slug.clone(),
        title: s.title.clone(),
        summary: s.summary.clone(),
        poster_url: format!("{origin}posters/solutions/{}.svg", s.slug),
        url,
        contract: s.contract_yaml.clone(),
        receipt_sha256: solution_receipt_sha256(s),
        embed_capable: false,
        pack: if s.slug == "bashrs-strict-ci-gate" {
            "bashrs".into()
        } else {
            "static".into()
        },
        share_x_url,
        share_linkedin_url,
        cta_links: ctas(),
    }
}

fn cheatsheet_item(origin: &str, s: &CheatSheetEntry) -> FeedItem {
    let url = format!("{origin}cheatsheets/{}/", s.slug);
    let (share_x_url, share_linkedin_url) = share_urls(&s.title, &url);
    FeedItem {
        kind: "cheatsheet".into(),
        id: s.sheet_id.clone(),
        slug: s.slug.clone(),
        title: s.title.clone(),
        summary: s.summary.clone(),
        poster_url: format!("{origin}posters/cheatsheets/{}.svg", s.slug),
        url,
        contract: s.contract_toml.clone(),
        receipt_sha256: cheatsheet_receipt_sha256(s),
        embed_capable: false,
        pack: "static".into(),
        share_x_url,
        share_linkedin_url,
        cta_links: ctas(),
    }
}

/// Deterministic 64-hex receipt digest for a verified math breakthrough.
pub fn math_receipt_sha256(m: &MathEntry) -> String {
    let seed = m.seed.to_string();
    sha256_hex(&[
        &m.math_id,
        &m.citation,
        &m.upstream_url,
        &seed,
        &m.contract,
        &m.contract_yaml,
        &m.invariant_code,
    ])
}

fn math_item(origin: &str, m: &MathEntry) -> FeedItem {
    let url = format!("{origin}math/{}/", m.slug);
    let (share_x_url, share_linkedin_url) = share_urls(&m.title, &url);
    FeedItem {
        kind: "math".into(),
        id: m.math_id.clone(),
        slug: m.slug.clone(),
        title: m.title.clone(),
        summary: m.summary.clone(),
        poster_url: format!("{origin}posters/math/{}.svg", m.slug),
        url,
        contract: m.contract.clone(),
        receipt_sha256: math_receipt_sha256(m),
        embed_capable: true,
        pack: m.bundle.clone(),
        share_x_url,
        share_linkedin_url,
        cta_links: ctas(),
    }
}

fn game_item(origin: &str, g: &GameEntry) -> FeedItem {
    let url = format!("{origin}games/{}/", g.slug);
    let (share_x_url, share_linkedin_url) = share_urls(&g.title, &url);
    let seed = g.seed.to_string();
    let ref_tag = if g.is_3d() { &g.era } else { &g.emc_ref };
    FeedItem {
        kind: "game".into(),
        id: g.game_id.clone(),
        slug: g.slug.clone(),
        title: g.title.clone(),
        summary: g.summary.clone(),
        poster_url: format!("{origin}posters/games/{}.svg", g.slug),
        url,
        contract: g.contract.clone(),
        receipt_sha256: sha256_hex(&[&g.game_id, ref_tag, &seed, &g.contract]),
        embed_capable: true,
        pack: g.bundle.clone(),
        share_x_url,
        share_linkedin_url,
        cta_links: ctas(),
    }
}

/// Deterministic 64-hex receipt digest for the Declarative Game Studio entry.
pub fn studio_receipt_sha256(g: &GameStudioEntry) -> String {
    let seed = g.seed.to_string();
    sha256_hex(&[
        &g.studio_id,
        &g.slug,
        &g.title,
        &seed,
        &g.contract,
        &g.contract_yaml,
    ])
}

fn studio_item(origin: &str, g: &GameStudioEntry) -> FeedItem {
    let url = format!("{origin}games/studio/");
    let (share_x_url, share_linkedin_url) = share_urls(&g.title, &url);
    FeedItem {
        kind: "studio".into(),
        id: g.studio_id.clone(),
        slug: g.slug.clone(),
        title: g.title.clone(),
        summary: g.summary.clone(),
        poster_url: format!("{origin}posters/games/studio.svg"),
        url,
        contract: g.contract.clone(),
        receipt_sha256: studio_receipt_sha256(g),
        embed_capable: true,
        pack: "gamestudio".into(),
        share_x_url,
        share_linkedin_url,
        cta_links: ctas(),
    }
}

fn terminal_item(origin: &str, t: &TerminalEntry) -> FeedItem {
    let url = format!("{origin}terminals/{}/", t.slug);
    let (share_x_url, share_linkedin_url) = share_urls(&t.title, &url);
    FeedItem {
        kind: "terminal".into(),
        id: format!("TERM-{}", t.tool.to_ascii_uppercase()),
        slug: t.slug.clone(),
        title: t.title.clone(),
        summary: format!(
            "Deterministic Canvas2D/WASM terminal loop for `{}` (exit {}).",
            t.command, t.exit_code
        ),
        poster_url: format!("{origin}posters/terminals/{}.svg", t.slug),
        url,
        contract: format!("command: {} | exit_code: {}", t.command, t.exit_code),
        receipt_sha256: t.sha256.clone(),
        embed_capable: true,
        pack: "termsim".into(),
        share_x_url,
        share_linkedin_url,
        cta_links: ctas(),
    }
}

fn finance_item(origin: &str, f: &FinanceEntry) -> FeedItem {
    let url = format!("{origin}finance/{}/", f.slug);
    let (share_x_url, share_linkedin_url) = share_urls(&f.title, &url);
    FeedItem {
        kind: "finance".into(),
        id: f.finance_id.clone(),
        slug: f.slug.clone(),
        title: f.title.clone(),
        summary: f.summary.clone(),
        poster_url: format!("{origin}posters/finance/{}.svg", f.slug),
        url,
        contract: f.contract.clone(),
        receipt_sha256: sha256_hex(&[
            &f.finance_id,
            &f.vintage_date,
            &f.license_spdx,
            &f.dataset_sha256,
            &f.contract,
        ]),
        embed_capable: true,
        pack: f.bundle.clone(),
        share_x_url,
        share_linkedin_url,
        cta_links: ctas(),
    }
}

fn notebook_item(origin: &str, n: &NotebookEntry) -> FeedItem {
    let url = format!("{origin}notebooks/{}/", n.slug);
    let (share_x_url, share_linkedin_url) = share_urls(&n.title, &url);
    FeedItem {
        kind: "notebook".into(),
        id: n.notebook_id.clone(),
        slug: n.slug.clone(),
        title: n.title.clone(),
        summary: n.summary.clone(),
        poster_url: format!("{origin}posters/notebooks/{}.svg", n.slug),
        url,
        contract: n.contract.clone(),
        receipt_sha256: sha256_hex(&[
            &n.notebook_id,
            &n.vintage_date,
            &n.license_spdx,
            &n.dataset_sha256,
            &n.contract,
        ]),
        embed_capable: true,
        pack: n.bundle.clone(),
        share_x_url,
        share_linkedin_url,
        cta_links: ctas(),
    }
}

fn maps_item(origin: &str, m: &MapsDatasetLock) -> FeedItem {
    let title = format!(
        "U.S. Economic Atlas ({}-{})",
        m.year_range[0], m.year_range[1]
    );
    let url = format!("{origin}maps/us-economic-atlas/");
    let (share_x_url, share_linkedin_url) = share_urls(&title, &url);
    FeedItem {
        kind: "map".into(),
        id: "APR-MAP-001".into(),
        slug: "us-economic-atlas".into(),
        title,
        summary: format!(
            "Pure-Rust WASM {} hex choropleth across {} U.S. jurisdictions ({}-{}) with {} US-Gov-PD lenses, OKLab palettes, Alaska {:.2}x inset disclosure, and ecological fallacy methodology.",
            m.projection,
            m.jurisdiction_count,
            m.year_range[0],
            m.year_range[1],
            m.lens.len(),
            m.alaska_inset_linear_scale,
        ),
        poster_url: format!("{origin}posters/maps/us-economic-atlas.svg"),
        url,
        contract: format!(
            "{} | {}..={} | {} jurisdictions | {}",
            m.projection, m.year_range[0], m.year_range[1], m.jurisdiction_count, m.series_mode
        ),
        receipt_sha256: sha256_hex(&[
            &m.atlas_route,
            &m.source_table_sha256,
            &m.wasm_sha256,
            &m.bundle_sha256,
        ]),
        embed_capable: true,
        pack: "maps".into(),
        share_x_url,
        share_linkedin_url,
        cta_links: ctas(),
    }
}

fn collect_feed_items(c: &Content) -> Vec<FeedItem> {
    let origin = &c.site.origin;
    let cap = c.models.len()
        + c.simulations.len()
        + c.solutions.len()
        + c.cheatsheets.len()
        + c.math.len()
        + c.games.len()
        + c.terminals.len()
        + c.finance.len()
        + c.notebooks.len()
        + 2;
    let mut items = Vec::with_capacity(cap);
    items.extend(c.models.iter().map(|m| model_item(origin, m)));
    items.extend(c.simulations.iter().map(|s| sim_item(origin, s)));
    items.extend(c.solutions.iter().map(|sol| solution_item(origin, sol)));
    items.extend(c.cheatsheets.iter().map(|sh| cheatsheet_item(origin, sh)));
    items.extend(c.math.iter().map(|m| math_item(origin, m)));
    items.extend(c.games.iter().map(|g| game_item(origin, g)));
    items.extend(c.terminals.iter().map(|term| terminal_item(origin, term)));
    items.extend(c.finance.iter().map(|f| finance_item(origin, f)));
    items.extend(c.notebooks.iter().map(|n| notebook_item(origin, n)));
    items.push(studio_item(origin, &c.game_studio));
    items.push(maps_item(origin, &c.maps_atlas));
    items
}

/// Emit deterministic `marketing-feed.json` covering all canonical catalog items.
pub fn render_marketing_feed(c: &Content) -> String {
    let feed = MarketingFeed {
        schema_version: "1.0".into(),
        generated_by: "site-prerender".into(),
        items: collect_feed_items(c),
    };
    let mut json = serde_json::to_string_pretty(&feed).expect("feed serializes");
    json.push('\n');
    json
}

/// Emit deterministic `api/v1/catalog.json` with counts, kinds summary, and enriched items.
pub fn render_api_catalog(c: &Content) -> String {
    let items = collect_feed_items(c);
    let item_count = items.len();
    let embed_capable_count = items.iter().filter(|i| i.embed_capable).count();
    let mut kinds = BTreeMap::new();
    for item in &items {
        *kinds.entry(item.kind.clone()).or_insert(0) += 1;
    }
    let catalog = ApiCatalog {
        schema_version: "1.0".into(),
        api_version: "v1".into(),
        origin: c.site.origin.clone(),
        generated_by: "site-prerender".into(),
        item_count,
        embed_capable_count,
        kinds,
        items,
    };
    let mut json = serde_json::to_string_pretty(&catalog).expect("catalog serializes");
    json.push('\n');
    json
}

/// Emit deterministic `api/v1/surfaces.json` describing the public API surfaces.
pub fn render_api_surfaces(c: &Content) -> String {
    let surfaces = vec![
        SurfaceDescriptor {
            id: "static-json".into(),
            transport: "https".into(),
            protocol: "json".into(),
            protocol_version: None,
            binary: None,
            crate_name: None,
            endpoints: vec![
                "/api/v1/catalog.json".into(),
                "/api/v1/surfaces.json".into(),
                "/api/v1/sim-index.json".into(),
                "/marketing-feed.json".into(),
            ],
            commands: Vec::new(),
            tools: Vec::new(),
        },
        SurfaceDescriptor {
            id: "cli".into(),
            transport: "process".into(),
            protocol: "cli".into(),
            protocol_version: None,
            binary: Some("interactive-paiml".into()),
            crate_name: None,
            endpoints: Vec::new(),
            commands: vec![
                "catalog list".into(),
                "catalog get".into(),
                "embed-url".into(),
                "audit".into(),
                "serve".into(),
                "mcp".into(),
            ],
            tools: Vec::new(),
        },
        SurfaceDescriptor {
            id: "http-rest".into(),
            transport: "http".into(),
            protocol: "rest-json".into(),
            protocol_version: None,
            binary: None,
            crate_name: None,
            endpoints: vec![
                "GET /api/v1/catalog.json".into(),
                "GET /api/v1/surfaces.json".into(),
                "GET /api/v1/items".into(),
                "GET /api/v1/items/{slug}".into(),
                "GET /api/v1/embed-url".into(),
                "GET /api/v1/health".into(),
            ],
            commands: Vec::new(),
            tools: Vec::new(),
        },
        SurfaceDescriptor {
            id: "mcp".into(),
            transport: "stdio".into(),
            protocol: "jsonrpc-2.0".into(),
            protocol_version: Some("2024-11-05".into()),
            binary: Some("interactive-paiml".into()),
            crate_name: None,
            endpoints: Vec::new(),
            commands: Vec::new(),
            tools: vec![
                "catalog_list".into(),
                "catalog_get".into(),
                "embed_url".into(),
                "audit_site".into(),
            ],
        },
        SurfaceDescriptor {
            id: "rust-sdk".into(),
            transport: "in-process".into(),
            protocol: "rust".into(),
            protocol_version: None,
            binary: None,
            crate_name: Some("interactive-paiml-sdk".into()),
            endpoints: Vec::new(),
            commands: Vec::new(),
            tools: Vec::new(),
        },
    ];
    let manifest = ApiSurfaces {
        schema_version: "1.0".into(),
        api_version: "v1".into(),
        origin: c.site.origin.clone(),
        generated_by: "site-prerender".into(),
        surfaces,
    };
    let mut json = serde_json::to_string_pretty(&manifest).expect("surfaces serialize");
    json.push('\n');
    json
}

fn days_in_month(year: u32, month: u32) -> u32 {
    const DAYS: [u32; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let leap = (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400);
    let extra = u32::from(month == 2 && leap);
    DAYS.get(month.wrapping_sub(1) as usize)
        .map_or(28, |days| days + extra)
}

fn parse_iso_date(date: &str) -> Option<(u32, u32, u32)> {
    let parts: Vec<&str> = date.split('-').collect();
    if parts.len() != 3 || parts[0].len() != 4 || parts[1].len() != 2 || parts[2].len() != 2 {
        return None;
    }
    let (Ok(y), Ok(m), Ok(d)) = (
        parts[0].parse::<u32>(),
        parts[1].parse::<u32>(),
        parts[2].parse::<u32>(),
    ) else {
        return None;
    };
    (y >= 2000 && (1..=12).contains(&m) && (1..=days_in_month(y, m)).contains(&d))
        .then_some((y, m, d))
}

fn valid_iso_date(date: &str) -> bool {
    parse_iso_date(date).is_some()
}

fn days_since_epoch(year: u32, month: u32, day: u32) -> usize {
    let y = i64::from(year) - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = i64::from(month) + if month > 2 { -3 } else { 9 };
    let doy = (153 * mp + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    (era * 146_097 + doe - 719_468) as usize
}

fn valid_slug(slug: &str) -> bool {
    !slug.is_empty()
        && slug
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn valid_sha256(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Compute X-weighted post length (every `https://...` URL token counts as 23 chars).
pub fn x_weighted_len(text: &str) -> usize {
    let tokens: Vec<&str> = text.split_ascii_whitespace().collect();
    let body: usize = tokens
        .iter()
        .map(|t| {
            if t.starts_with("https://") {
                X_URL_WEIGHT
            } else {
                t.chars().count()
            }
        })
        .sum();
    body + tokens.len().saturating_sub(1)
}

fn truncate_summary(summary: &str, max_chars: usize) -> String {
    if summary.chars().count() <= max_chars {
        return summary.to_string();
    }
    let keep = max_chars.saturating_sub(3);
    let mut out: String = summary.chars().take(keep).collect();
    out.push_str("...");
    out
}

fn format_x_thread(item: &FeedItem, short_sha: &str) -> (String, String) {
    let prefix = format!("Post 1/2: {} ({}) —", item.title, item.id);
    let suffix = format!("sha256:{short_sha} {}", item.url);
    let fixed = x_weighted_len(&prefix) + 1 + x_weighted_len(&suffix) + 1;
    let budget = X_MAX_WEIGHTED.saturating_sub(fixed);
    let summary = truncate_summary(item.summary.trim(), budget);
    let post1 = format!("{prefix} {summary} {suffix}");
    let c = &item.cta_links;
    let post2 = format!(
        "Post 2/2: Code {} | Newsletter {} | Courses {} | Hub {} | Site {} | {}",
        c.aprender, c.newsletter, c.courses, c.interactive, c.noahgift, c.paiml
    );
    (post1, post2)
}

fn format_draft(item: &FeedItem, date: &str) -> String {
    let short_sha = &item.receipt_sha256[..16];
    let contract_line = item.contract.lines().next().unwrap_or("").trim();
    let (x1, x2) = format_x_thread(item, short_sha);
    let c = &item.cta_links;
    let footer = format!(
        "- PAIML Brand & Poster: {poster}\n\
         - Open-source repo (`aprender`): {aprender}\n\
         - Free Newsletter: {newsletter}\n\
         - Courses: {courses}\n\
         - Interactive Hub & Site: {interactive} | {noahgift}\n\
         - PAIML: {paiml}",
        poster = item.poster_url,
        aprender = c.aprender,
        newsletter = c.newsletter,
        courses = c.courses,
        interactive = c.interactive,
        noahgift = c.noahgift,
        paiml = c.paiml,
    );
    format!(
        "# Draft ({date}): {title}\n\n\
         - Kind: `{kind}` | ID: `{id}`\n\
         - Canonical URL: {url}\n\
         - Receipt SHA-256: `{sha}`\n\n\
         ## LinkedIn\n\n\
         {title} ({id}) is live on interactive.paiml.com.\n\n\
         {summary}\n\n\
         Contract check: `{contract_line}` (receipt `sha256:{short_sha}`).\n\n\
         Explore: {url}\n\n\
         {footer}\n\n\
         ## X\n\n\
         {x1}\n\n\
         {x2}\n\n\
         ## Substack\n\n\
         ### {title}\n\n\
         {summary}\n\n\
         Verified contract excerpt:\n\
         ```text\n\
         {contract}\n\
         ```\n\n\
         Receipt SHA-256: `{sha}`\n\n\
         {footer}\n",
        title = item.title,
        kind = item.kind,
        id = item.id,
        url = item.url,
        sha = item.receipt_sha256,
        summary = item.summary,
        contract = item.contract.trim(),
    )
}

fn validate_feed_item(item: &FeedItem, seen: &mut BTreeSet<String>) -> Result<(), String> {
    if !valid_slug(&item.slug) {
        return Err(format!("invalid feed slug '{}'", item.slug));
    }
    if !seen.insert(item.slug.clone()) {
        return Err(format!("duplicate feed slug '{}'", item.slug));
    }
    if !valid_sha256(&item.receipt_sha256) {
        return Err(format!("invalid receipt_sha256 for '{}'", item.slug));
    }
    Ok(())
}

/// Generate ready-to-approve technical Markdown drafts keyed by `<YYYY-MM-DD>/<slug>.md`.
pub fn render_marketing_drafts(
    feed_json: &str,
    date: &str,
) -> Result<BTreeMap<String, String>, String> {
    if !valid_iso_date(date) {
        return Err(format!("invalid date '{date}': expected YYYY-MM-DD"));
    }
    let feed: MarketingFeed =
        serde_json::from_str(feed_json).map_err(|e| format!("marketing-feed.json: {e}"))?;
    let mut seen = BTreeSet::new();
    let mut drafts = BTreeMap::new();
    for item in &feed.items {
        validate_feed_item(item, &mut seen)?;
        let rel = format!("{date}/{}.md", item.slug);
        drafts.insert(rel, format_draft(item, date));
    }
    Ok(drafts)
}

/// Deterministically pick 1 rotating item for `date` (`days_since_epoch % items.len()`).
pub fn pick_daily_marketing_draft(feed_json: &str, date: &str) -> Result<(String, String), String> {
    let Some((y, m, d)) = parse_iso_date(date) else {
        return Err(format!("invalid date '{date}': expected YYYY-MM-DD"));
    };
    let feed: MarketingFeed =
        serde_json::from_str(feed_json).map_err(|e| format!("marketing-feed.json: {e}"))?;
    if feed.items.is_empty() {
        return Err("marketing-feed.json has 0 items".into());
    }
    let mut seen = BTreeSet::new();
    for item in &feed.items {
        validate_feed_item(item, &mut seen)?;
    }
    let idx = days_since_epoch(y, m, d) % feed.items.len();
    let item = &feed.items[idx];
    Ok((format!("{date}/{}.md", item.slug), format_draft(item, date)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::load;
    use std::path::Path;

    #[test]
    fn emits_deterministic_full_item_feed_and_bounded_drafts() {
        let content_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../content");
        let c = load(&content_dir).expect("loads");
        let a = render_marketing_feed(&c);
        let b = render_marketing_feed(&c);
        assert_eq!(a, b);
        let v: serde_json::Value = serde_json::from_str(&a).expect("valid json");
        assert_eq!(v["schema_version"], "1.0");
        let expected = c.models.len()
            + c.simulations.len()
            + c.solutions.len()
            + c.cheatsheets.len()
            + c.math.len()
            + c.games.len()
            + c.terminals.len()
            + c.finance.len()
            + c.notebooks.len()
            + 2;
        assert!(expected >= 175);
        assert_eq!(v["items"].as_array().unwrap().len(), expected);

        let drafts = render_marketing_drafts(&a, "2026-12-06").expect("drafts build");
        assert_eq!(drafts.len(), expected);
        for (path, md) in &drafts {
            assert!(path.starts_with("2026-12-06/"));
            assert!(md.contains("## LinkedIn"));
            assert!(md.contains("## X"));
            assert!(md.contains("## Substack"));
            assert!(!md.to_ascii_lowercase().contains("proven"));
            for line in md.lines() {
                if line.starts_with("Post 1/2:") || line.starts_with("Post 2/2:") {
                    assert!(x_weighted_len(line) <= X_MAX_WEIGHTED);
                }
            }
        }
        assert!(render_marketing_drafts(&a, "2024-02-29").is_ok());
        let (p1, md1) = pick_daily_marketing_draft(&a, "2026-02-28").expect("pick feb");
        let (p2, _) = pick_daily_marketing_draft(&a, "2026-03-01").expect("pick mar");
        assert_ne!(p1, p2);
        assert!(md1.contains("## LinkedIn"));
        assert!(pick_daily_marketing_draft(&a, "bad-date").is_err());
        assert!(pick_daily_marketing_draft("{not json", "2026-12-06").is_err());
        assert!(pick_daily_marketing_draft(
            r#"{"schema_version":"1.0","generated_by":"t","items":[]}"#,
            "2026-12-06"
        )
        .is_err());
        assert_eq!(truncate_summary(&"x".repeat(400), 40).chars().count(), 40);
    }

    #[test]
    fn days_in_month_follows_the_gregorian_calendar() {
        let year_2026: Vec<u32> = (1..=12).map(|m| days_in_month(2026, m)).collect();
        assert_eq!(year_2026, [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]);
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(2000, 2), 29);
        assert_eq!(days_in_month(2100, 2), 28);
        assert_eq!(days_in_month(2024, 0), 28);
        assert_eq!(days_in_month(2024, 13), 28);
    }

    #[test]
    fn rejects_invalid_dates_slugs_duplicates_and_receipts() {
        assert!(!valid_iso_date("bad-date"));
        assert!(!valid_iso_date("abcd-01-01"));
        assert!(!valid_iso_date("1999-01-01"));
        assert!(!valid_iso_date("2026-13-01"));
        assert!(!valid_iso_date("2026-02-29"));
        assert!(!valid_iso_date("2026-04-31"));
        assert!(valid_iso_date("2024-02-29"));
        assert!(render_marketing_drafts("{}", "2026-02-29").is_err());
        assert!(render_marketing_drafts("{not json", "2026-12-06").is_err());

        let sha = "a".repeat(64);
        let make_feed = |slug: &str, rsha: &str, dup: bool| -> String {
            let item = FeedItem {
                kind: "model".into(),
                id: "ID-1".into(),
                slug: slug.into(),
                title: "T".into(),
                summary: "S".into(),
                url: "https://interactive.paiml.com/".into(),
                poster_url: "https://interactive.paiml.com/p.svg".into(),
                contract: "C".into(),
                receipt_sha256: rsha.into(),
                embed_capable: true,
                pack: "apr_rt".into(),
                share_x_url: "https://x.com/".into(),
                share_linkedin_url: "https://linkedin.com/".into(),
                cta_links: ctas(),
            };
            let mut items = vec![item];
            if dup {
                items.push(FeedItem {
                    kind: "model".into(),
                    id: "ID-2".into(),
                    slug: slug.into(),
                    title: "T".into(),
                    summary: "S".into(),
                    url: "https://interactive.paiml.com/".into(),
                    poster_url: "https://interactive.paiml.com/p.svg".into(),
                    contract: "C".into(),
                    receipt_sha256: rsha.into(),
                    embed_capable: true,
                    pack: "apr_rt".into(),
                    share_x_url: "https://x.com/".into(),
                    share_linkedin_url: "https://linkedin.com/".into(),
                    cta_links: ctas(),
                });
            }
            serde_json::to_string(&MarketingFeed {
                schema_version: "1.0".into(),
                generated_by: "t".into(),
                items,
            })
            .unwrap()
        };

        assert!(
            pick_daily_marketing_draft(&make_feed("../../escape", &sha, false), "2026-12-06")
                .is_err()
        );
        assert!(
            render_marketing_drafts(&make_feed("../../escape", &sha, false), "2026-12-06").is_err()
        );
        assert!(render_marketing_drafts(&make_feed("dup-slug", &sha, true), "2026-12-06").is_err());
        assert!(
            render_marketing_drafts(&make_feed("ok-slug", "short", false), "2026-12-06").is_err()
        );
    }

    #[test]
    fn emits_deterministic_api_v1_catalog_and_surfaces() {
        let content_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../content");
        let c = load(&content_dir).expect("loads");
        let api_cat = render_api_catalog(&c);
        assert_eq!(api_cat, render_api_catalog(&c));
        let cv: serde_json::Value = serde_json::from_str(&api_cat).expect("valid catalog");
        assert_eq!(cv["api_version"], "v1");
        let citems = cv["items"].as_array().unwrap();
        assert_eq!(cv["item_count"], citems.len());
        assert!(citems.iter().any(|i| {
            i["slug"] == "us-economic-atlas"
                && i["kind"] == "map"
                && i["pack"] == "maps"
                && i["embed_capable"] == true
        }));
        assert!(citems.iter().any(|i| {
            i["kind"] == "studio" && i["pack"] == "gamestudio" && i["embed_capable"] == true
        }));
        assert!(citems.iter().any(|i| {
            i["slug"] == "bashrs-strict-ci-gate"
                && i["pack"] == "bashrs"
                && i["embed_capable"] == false
        }));
        let api_surf = render_api_surfaces(&c);
        assert_eq!(api_surf, render_api_surfaces(&c));
        let sv: serde_json::Value = serde_json::from_str(&api_surf).expect("valid surfaces");
        assert_eq!(sv["api_version"], "v1");
        assert!(sv["surfaces"].as_array().unwrap().len() >= 4);
    }
}

#[cfg(test)]
mod boundary_pins {
    use super::*;

    #[test]
    fn truncate_summary_keeps_text_at_and_under_max_chars() {
        assert_eq!(truncate_summary(&"x".repeat(40), 40), "x".repeat(40));
        assert_eq!(truncate_summary(&"x".repeat(39), 40), "x".repeat(39));
    }

    #[test]
    fn truncate_summary_cuts_41_chars_to_37_plus_ellipsis() {
        assert_eq!(
            truncate_summary(&"x".repeat(41), 40),
            format!("{}...", "x".repeat(37))
        );
    }

    #[test]
    fn iso_date_accepts_year_2000_and_leap_day_2000() {
        assert!(valid_iso_date("2000-01-01"));
        assert!(valid_iso_date("2000-02-29"));
    }

    #[test]
    fn x_weight_counts_https_token_as_23_and_plain_token_by_length() {
        assert_eq!(x_weighted_len("https://a.b"), 23);
        assert_eq!(x_weighted_len("http://a.b"), 10);
        assert_eq!(x_weighted_len("xhttps://a"), 10);
    }

    #[test]
    fn x_weight_adds_one_separator_between_two_https_tokens() {
        assert_eq!(x_weighted_len("https://a.b https://c.d"), 47);
    }
}
