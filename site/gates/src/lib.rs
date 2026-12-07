//! Full-site conformance gate for interactive.paiml.com.

pub mod checks;
pub mod links;
pub mod shacl;

use checks::{
    check_marketing_feed, check_mobile_game_css, check_palette_colors, check_svg_poster, gz_len,
    inspect_html_page, Finding, ScriptPolicy,
};
use links::{collect_page_links, verify_links_lock};
use regex::Regex;
use sha2::{Digest, Sha256};
use shacl::{
    validate_site, AprFact, BundleFact, BundleTier, PageFact, PosterFact, ReceiptFact,
    SiteTelemetry,
};
use site_prerender::content::{self, Content, ReceiptLockEntry};
use site_prerender::feed::{
    cheatsheet_receipt_sha256, math_receipt_sha256, solution_receipt_sha256,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

const MAX_PAGE_GZ: usize = 800 * 1024;
const MAX_WASM_GZ: usize = 65 * 1024;
const MAX_MATH2_WASM_GZ: usize = 50 * 1024;
const MAX_GAMES2D_WASM_GZ: usize = 55 * 1024;
const MAX_GAMES3D_WASM_GZ: usize = 57 * 1024;
const MAX_GAME_BUNDLE_GZ: usize = 65_000;

fn check_io<T>(path: &Path, res: Result<T, std::io::Error>) -> Result<T, String> {
    res.map_err(|e| format!("{}: {e}", path.display()))
}

fn read_text(path: &Path) -> Result<String, String> {
    check_io(path, fs::read_to_string(path))
}

fn read_bytes(path: &Path) -> Result<Vec<u8>, String> {
    check_io(path, fs::read(path))
}

fn find_single_wasm_gz(dir: &Path, prefix: &str, findings: &mut Vec<Finding>) -> usize {
    let Ok(entries) = fs::read_dir(dir) else {
        findings.push(Finding::new("budget", prefix, "missing bundle directory"));
        return 0;
    };
    let boot_re = Regex::new(&format!(r"^{prefix}_boot\.[0-9a-f]{{16}}\.js$")).expect("valid");
    let web_re = Regex::new(&format!(r"^{prefix}_web\.[0-9a-f]{{16}}\.js$")).expect("valid");
    let (mut wasm_count, mut raw_len, mut total_gz) = (0usize, 0usize, 0usize);
    let (mut has_boot, mut has_web) = (false, false);

    for entry in entries.flatten() {
        let p = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        has_boot |= boot_re.is_match(&name);
        has_web |= web_re.is_match(&name);
        if p.extension().and_then(|e| e.to_str()) == Some("wasm") {
            let bytes = fs::read(&p).unwrap_or_default();
            wasm_count += 1;
            raw_len += bytes.len();
            let gz = gz_len(&bytes);
            if gz > MAX_WASM_GZ {
                findings.push(Finding::new(
                    "budget",
                    p.display().to_string(),
                    format!("WASM gz {gz} B exceeds {MAX_WASM_GZ} B"),
                ));
            }
            total_gz += gz;
        }
    }
    if wasm_count != 1 || raw_len == 0 || !has_boot || !has_web {
        findings.push(Finding::new(
            "budget",
            prefix,
            format!("bundle incomplete (wasm={wasm_count}, raw={raw_len}, boot={has_boot}, web={has_web})"),
        ));
    }
    total_gz
}

fn check_page_budget(
    rel: &str,
    html_bytes: &[u8],
    shared_gz: usize,
    extra_gz: usize,
    findings: &mut Vec<Finding>,
) {
    let total = gz_len(html_bytes) + shared_gz + extra_gz;
    if total > MAX_PAGE_GZ {
        findings.push(Finding::new(
            "budget",
            rel,
            format!("page transfer {total} B exceeds {MAX_PAGE_GZ} B"),
        ));
    }
}

fn check_game_bundle_gz(
    dir: &Path,
    name: &str,
    wasm_gz: usize,
    max_wasm_gz: usize,
    findings: &mut Vec<Finding>,
) -> usize {
    if wasm_gz > max_wasm_gz {
        findings.push(Finding::new(
            "budget",
            name,
            format!("{name} WASM gz {wasm_gz} B exceeds {max_wasm_gz} B"),
        ));
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    let mut bundle_gz = 0usize;
    for entry in entries.flatten() {
        let p = entry.path();
        bundle_gz += match p.extension().and_then(|e| e.to_str()) {
            Some("js" | "wasm") => gz_len(&fs::read(&p).unwrap_or_default()),
            _ => 0,
        };
    }
    if bundle_gz > MAX_GAME_BUNDLE_GZ {
        findings.push(Finding::new(
            "budget",
            name,
            format!("{name} bundle .js+.wasm gz {bundle_gz} B exceeds {MAX_GAME_BUNDLE_GZ} B"),
        ));
    }
    bundle_gz
}

fn expected_canonical_urls(c: &Content) -> Vec<String> {
    let o = &c.site.origin;
    let cap = 8
        + c.models.len()
        + c.simulations.len()
        + c.solutions.len()
        + c.cheatsheets.len()
        + c.math.len()
        + c.games.len();
    let mut urls = Vec::with_capacity(cap);
    urls.push(o.clone());
    urls.push(format!("{o}models/"));
    urls.extend(c.models.iter().map(|m| format!("{o}models/{}/", m.slug)));
    urls.push(format!("{o}simulations/"));
    urls.extend(
        c.simulations
            .iter()
            .map(|s| format!("{o}simulations/{}/", s.slug)),
    );
    urls.push(format!("{o}solutions/"));
    urls.extend(
        c.solutions
            .iter()
            .map(|s| format!("{o}solutions/{}/", s.slug)),
    );
    urls.push(format!("{o}cheatsheets/"));
    urls.extend(
        c.cheatsheets
            .iter()
            .map(|s| format!("{o}cheatsheets/{}/", s.slug)),
    );
    urls.push(format!("{o}math/"));
    urls.extend(c.math.iter().map(|m| format!("{o}math/{}/", m.slug)));
    urls.push(format!("{o}games/"));
    urls.extend(c.games.iter().map(|g| format!("{o}games/{}/", g.slug)));
    urls.push(format!("{o}games/studio/"));
    urls
}

fn check_sitemap(
    built_dir: &Path,
    c: &Content,
    findings: &mut Vec<Finding>,
) -> Result<(usize, bool), String> {
    let robots = read_text(&built_dir.join("robots.txt"))?;
    let robots_valid = !robots.trim().is_empty();
    if !robots_valid {
        findings.push(Finding::new("sitemap", "robots.txt", "robots.txt is empty"));
    }
    let xml = read_text(&built_dir.join("sitemap.xml"))?;
    let expected = expected_canonical_urls(c);
    let locs = xml.matches("<loc>").count();
    if locs != expected.len() {
        findings.push(Finding::new(
            "sitemap",
            "sitemap.xml",
            format!("expected {} <loc> entries, found {locs}", expected.len()),
        ));
    }
    for url in &expected {
        let tag = format!("<loc>{url}</loc>");
        if !xml.contains(&tag) {
            findings.push(Finding::new(
                "sitemap",
                "sitemap.xml",
                format!("missing canonical URL {url}"),
            ));
        }
    }
    Ok((locs, robots_valid))
}

fn collect_tree(
    root: &Path,
    cur: &Path,
    out: &mut BTreeMap<String, Vec<u8>>,
) -> Result<(), String> {
    for entry in check_io(cur, fs::read_dir(cur))? {
        let path = check_io(cur, entry)?.path();
        if path.is_dir() {
            collect_tree(root, &path, out)?;
        } else {
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .to_string();
            out.insert(rel, read_bytes(&path)?);
        }
    }
    Ok(())
}

fn compare_trees(
    tree_a: &BTreeMap<String, Vec<u8>>,
    tree_b: &BTreeMap<String, Vec<u8>>,
) -> Vec<Finding> {
    if tree_a == tree_b {
        Vec::new()
    } else {
        vec![Finding::new(
            "determinism",
            "site/public",
            "two clean builds produced non-identical bytes",
        )]
    }
}

/// Verify byte-identical determinism across two independent builds.
pub fn check_determinism(site_dir: &Path) -> Result<Vec<Finding>, String> {
    let pid = std::process::id();
    let dir_a = std::env::temp_dir().join(format!("ipaiml-det-a-{pid}"));
    let dir_b = std::env::temp_dir().join(format!("ipaiml-det-b-{pid}"));
    site_prerender::build(site_dir, &dir_a)?;
    site_prerender::build(site_dir, &dir_b)?;
    let mut tree_a = BTreeMap::new();
    let mut tree_b = BTreeMap::new();
    collect_tree(&dir_a, &dir_a, &mut tree_a)?;
    collect_tree(&dir_b, &dir_b, &mut tree_b)?;
    let _ = fs::remove_dir_all(&dir_a);
    let _ = fs::remove_dir_all(&dir_b);
    Ok(compare_trees(&tree_a, &tree_b))
}

struct GateAccum<'a> {
    built_dir: &'a Path,
    shared_gz: usize,
    allowed: &'a BTreeSet<String>,
    pages: Vec<PageFact>,
    posters: Vec<PosterFact>,
    receipts: Vec<ReceiptFact>,
    ext_urls: BTreeSet<String>,
    findings: Vec<Finding>,
}

impl<'a> GateAccum<'a> {
    fn check_page(
        &mut self,
        rel: &str,
        policy: ScriptPolicy,
        req_share: bool,
        extra_gz: usize,
    ) -> Result<(), String> {
        let html = read_text(&self.built_dir.join(rel))?;
        let (m, pf) = inspect_html_page(&html, rel, policy, req_share, self.built_dir);
        self.findings.extend(pf);
        let broken_internal_links = collect_page_links(
            &m.doc,
            rel,
            self.built_dir,
            &mut self.ext_urls,
            &mut self.findings,
        );
        check_page_budget(
            rel,
            html.as_bytes(),
            self.shared_gz,
            extra_gz,
            &mut self.findings,
        );
        self.pages.push(PageFact {
            path: rel.to_string(),
            scripted: !matches!(policy, ScriptPolicy::Zero),
            bytes: html.len(),
            script_count: m.script_count,
            forbidden_script_count: m.forbidden_script_count,
            inline_handler_count: m.inline_handler_count,
            proven_literal_count: m.proven_literal_count,
            og_complete: m.og_complete,
            a11y_valid: m.a11y_valid,
            share_footer_count: m.share_footer_count,
            broken_internal_links,
        });
        Ok(())
    }

    fn check_poster(&mut self, rel: &str) -> Result<usize, String> {
        let svg = read_text(&self.built_dir.join(rel))?;
        let sf = check_svg_poster(&svg, rel, self.allowed);
        let valid = sf.is_empty();
        self.findings.extend(sf);
        self.posters.push(PosterFact {
            path: rel.to_string(),
            bytes: svg.len(),
            valid,
        });
        Ok(gz_len(svg.as_bytes()))
    }
}

fn verify_top_pages(acc: &mut GateAccum<'_>) -> Result<(), String> {
    for (rel, req_share) in [
        ("index.html", true),
        ("models/index.html", true),
        ("simulations/index.html", true),
        ("solutions/index.html", true),
        ("cheatsheets/index.html", true),
        ("math/index.html", true),
        ("games/index.html", true),
        ("404.html", false),
    ] {
        acc.check_page(rel, ScriptPolicy::Zero, req_share, 0)?;
    }
    Ok(())
}

fn check_apr_sha256sums(
    site_dir: &Path,
    built_dir: &Path,
    findings: &mut Vec<Finding>,
) -> Result<Vec<AprFact>, String> {
    let mut facts = Vec::new();
    for (lock_rel, built_subdir) in [
        ("assets/apr/SHA256SUMS", "apr"),
        ("assets/games-apr/SHA256SUMS", "games-apr"),
    ] {
        let raw = read_text(&site_dir.join(lock_rel))?;
        for line in raw.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let (expected, file) = line
                .split_once(char::is_whitespace)
                .map(|(h, f)| (h, f.trim()))
                .unwrap_or((line, ""));
            let actual_hex = fs::read(built_dir.join(built_subdir).join(file))
                .map(|bytes| {
                    Sha256::digest(&bytes)
                        .iter()
                        .map(|b| format!("{b:02x}"))
                        .collect::<String>()
                })
                .unwrap_or_default();
            let ok = actual_hex == expected;
            if !ok {
                findings.push(Finding::new(
                    "apr-sha256",
                    format!("{built_subdir}/{file}"),
                    format!("SHA-256 mismatch or missing built {built_subdir}/{file}"),
                ));
            }
            facts.push(AprFact {
                file: format!("{built_subdir}/{file}"),
                sha_valid: ok,
            });
        }
    }
    Ok(facts)
}

fn is_hex64(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

const SHEET_TOOLS: [(&str, &str); 6] = [
    ("claude-code-recap", "bashrs"),
    ("bashrs-pmat-workflow", "bashrs"),
    ("claude-code", "pmat"),
    ("depyler-python-to-rust", "depyler"),
    ("xpile-polyglot-transpile", "xpile"),
    ("forjar-iac-converge", "forjar"),
];

fn expected_sheet_tool(slug: &str) -> &'static str {
    SHEET_TOOLS
        .iter()
        .find_map(|&(s, t)| (s == slug).then_some(t))
        .unwrap_or("pv")
}

fn game_gate_spec(
    bundle: &str,
    games2d_wasm_gz: usize,
    games3d_wasm_gz: usize,
    dracula3d_wasm_gz: usize,
) -> (ScriptPolicy, usize) {
    match bundle {
        "games3d" => (ScriptPolicy::Games3dBoot, games3d_wasm_gz),
        "dracula3d" => (ScriptPolicy::Dracula3dBoot, dracula3d_wasm_gz),
        _ => (ScriptPolicy::Games2dBoot, games2d_wasm_gz),
    }
}

fn check_receipt_lock(
    slug: &str,
    expected_kind: &str,
    expected_tool: &str,
    expected_sha: &str,
    entry: Option<&ReceiptLockEntry>,
    findings: &mut Vec<Finding>,
) -> ReceiptFact {
    let Some(r) = entry else {
        findings.push(Finding::new(
            "receipt-lock",
            "receipts.lock.toml",
            format!("missing receipt lock for '{slug}'"),
        ));
        return ReceiptFact {
            slug: slug.to_string(),
            exit_code: 1,
            sha_valid: false,
        };
    };
    let before = findings.len();
    if r.kind != expected_kind || r.tool != expected_tool {
        findings.push(Finding::new(
            "receipt-lock",
            "receipts.lock.toml",
            format!(
                "'{slug}' kind/tool mismatch (got {}/{}, expected {expected_kind}/{expected_tool})",
                r.kind, r.tool
            ),
        ));
    }
    if r.exit_code != 0 || r.tool_version.trim().is_empty() {
        findings.push(Finding::new(
            "receipt-lock",
            "receipts.lock.toml",
            format!("'{slug}' non-zero exit_code or empty tool_version"),
        ));
    }
    if r.content_sha256 != expected_sha || !is_hex64(&r.cli_output_sha256) {
        findings.push(Finding::new(
            "receipt-lock",
            "receipts.lock.toml",
            format!("'{slug}' content_sha256 mismatch or invalid cli_output_sha256"),
        ));
    }
    ReceiptFact {
        slug: slug.to_string(),
        exit_code: u64::from(r.exit_code.max(0) as u32),
        sha_valid: findings.len() == before,
    }
}

fn collect_all_bundles(
    built_dir: &Path,
    findings: &mut Vec<Finding>,
) -> (BTreeMap<&'static str, usize>, Vec<BundleFact>) {
    let specs: [(&'static str, BundleTier); 20] = [
        ("sim", BundleTier::Standard),
        ("demos", BundleTier::Standard),
        ("agents", BundleTier::Standard),
        ("cloud", BundleTier::Standard),
        ("apr_rt", BundleTier::Compact),
        ("bashrs", BundleTier::Standard),
        ("math", BundleTier::Standard),
        ("math2", BundleTier::Compact),
        ("energy", BundleTier::Standard),
        ("bio", BundleTier::Standard),
        ("aero", BundleTier::Standard),
        ("tierb", BundleTier::Standard),
        ("chaos", BundleTier::Compact),
        ("quant", BundleTier::Compact),
        ("opt", BundleTier::Compact),
        ("labs", BundleTier::Compact),
        ("games2d", BundleTier::Games2d),
        ("games3d", BundleTier::Games3d),
        ("dracula3d", BundleTier::Games3d),
        ("gamestudio", BundleTier::Standard),
    ];
    let mut map = BTreeMap::new();
    let mut facts = Vec::with_capacity(specs.len());
    for (name, tier) in specs {
        let dir = built_dir.join(name);
        let before = findings.len();
        let wasm_gz = find_single_wasm_gz(&dir, name, findings);
        let total_gz = match tier {
            BundleTier::Compact => {
                if wasm_gz > MAX_MATH2_WASM_GZ {
                    findings.push(Finding::new(
                        "budget",
                        name,
                        format!("{name} WASM gz {wasm_gz} B exceeds {MAX_MATH2_WASM_GZ} B"),
                    ));
                }
                wasm_gz
            }
            BundleTier::Games2d => {
                check_game_bundle_gz(&dir, name, wasm_gz, MAX_GAMES2D_WASM_GZ, findings)
            }
            BundleTier::Games3d => {
                check_game_bundle_gz(&dir, name, wasm_gz, MAX_GAMES3D_WASM_GZ, findings)
            }
            BundleTier::Standard => wasm_gz,
        };
        map.insert(name, wasm_gz);
        facts.push(BundleFact {
            prefix: name.to_string(),
            tier,
            wasm_gz_bytes: wasm_gz,
            total_gz_bytes: total_gz,
            clean: findings.len() == before,
        });
    }
    (map, facts)
}

fn sim_policy_and_gz(bundle: &str, gz: &BTreeMap<&'static str, usize>) -> (ScriptPolicy, usize) {
    match bundle {
        "sim" => (ScriptPolicy::SimBoot, gz["sim"]),
        "demos" => (ScriptPolicy::DemosBoot, gz["demos"]),
        "agents" => (ScriptPolicy::AgentsBoot, gz["agents"]),
        "cloud" => (ScriptPolicy::CloudBoot, gz["cloud"]),
        "energy" => (ScriptPolicy::EnergyBoot, gz["energy"]),
        "bio" => (ScriptPolicy::BioBoot, gz["bio"]),
        "aero" => (ScriptPolicy::AeroBoot, gz["aero"]),
        "tierb" => (ScriptPolicy::TierbBoot, gz["tierb"]),
        "chaos" => (ScriptPolicy::ChaosBoot, gz["chaos"]),
        "quant" => (ScriptPolicy::QuantBoot, gz["quant"]),
        "opt" => (ScriptPolicy::OptBoot, gz["opt"]),
        _ => (ScriptPolicy::LabsBoot, gz["labs"]),
    }
}

/// Run the complete conformance gate over `built_dir` against `site_dir/content`.
pub fn verify(site_dir: &Path, built_dir: &Path) -> Result<Vec<Finding>, String> {
    verify_with_nt(site_dir, built_dir, None)
}

/// Run the full conformance gate plus SHACL validation, optionally emitting N-Triples to `nt_out`.
pub fn verify_with_nt(
    site_dir: &Path,
    built_dir: &Path,
    nt_out: Option<&Path>,
) -> Result<Vec<Finding>, String> {
    let c = content::load(&site_dir.join("content"))?;
    let allowed: BTreeSet<String> = c.tokens.palette().into_iter().collect();
    let mut findings = Vec::new();

    let css = read_text(&built_dir.join("site.css"))?;
    findings.extend(check_palette_colors(&css, "site.css", &allowed));
    findings.extend(check_mobile_game_css(&css));
    let fav = read_text(&built_dir.join("favicon.svg"))?;
    findings.extend(check_svg_poster(&fav, "favicon.svg", &allowed));
    let shared_gz =
        gz_len(css.as_bytes()) + gz_len(&read_bytes(&built_dir.join("img/paiml-logo.svg"))?);

    let (wasm_gz, bundle_facts) = collect_all_bundles(built_dir, &mut findings);
    let aprs = check_apr_sha256sums(site_dir, built_dir, &mut findings)?;

    let mut acc = GateAccum {
        built_dir,
        shared_gz,
        allowed: &allowed,
        pages: Vec::new(),
        posters: Vec::new(),
        receipts: Vec::new(),
        ext_urls: BTreeSet::new(),
        findings,
    };

    verify_top_pages(&mut acc)?;

    for m in &c.models {
        let svg_gz = acc.check_poster(&format!("posters/models/{}.svg", m.slug))?;
        let path = format!("models/{}/index.html", m.slug);
        let extra = svg_gz + wasm_gz["apr_rt"];
        acc.check_page(&path, ScriptPolicy::AprRtBoot, true, extra)?;
    }

    for s in &c.simulations {
        let svg_gz = acc.check_poster(&format!("posters/simulations/{}.svg", s.slug))?;
        let (policy, wg) = sim_policy_and_gz(&s.bundle, &wasm_gz);
        let path = format!("simulations/{}/index.html", s.slug);
        acc.check_page(&path, policy, true, svg_gz + wg)?;
    }

    for sol in &c.solutions {
        let tool = if sol.tool == "aprender-contracts" {
            "pv"
        } else {
            sol.tool.as_str()
        };
        let rf = check_receipt_lock(
            &sol.slug,
            "solution",
            tool,
            &solution_receipt_sha256(sol),
            c.receipts.get(&sol.slug),
            &mut acc.findings,
        );
        acc.receipts.push(rf);
        let svg_gz = acc.check_poster(&format!("posters/solutions/{}.svg", sol.slug))?;
        let (policy, wg) = if sol.slug == "bashrs-strict-ci-gate" {
            (ScriptPolicy::BashrsBoot, wasm_gz["bashrs"])
        } else {
            (ScriptPolicy::Zero, 0)
        };
        let path = format!("solutions/{}/index.html", sol.slug);
        acc.check_page(&path, policy, true, svg_gz + wg)?;
    }

    for sh in &c.cheatsheets {
        let rf = check_receipt_lock(
            &sh.slug,
            "cheatsheet",
            expected_sheet_tool(&sh.slug),
            &cheatsheet_receipt_sha256(sh),
            c.receipts.get(&sh.slug),
            &mut acc.findings,
        );
        acc.receipts.push(rf);
        let svg_gz = acc.check_poster(&format!("posters/cheatsheets/{}.svg", sh.slug))?;
        let path = format!("cheatsheets/{}/index.html", sh.slug);
        acc.check_page(&path, ScriptPolicy::Zero, true, svg_gz)?;
    }

    for m in &c.math {
        let rf = check_receipt_lock(
            &m.slug,
            "math",
            "pv",
            &math_receipt_sha256(m),
            c.receipts.get(&m.slug),
            &mut acc.findings,
        );
        acc.receipts.push(rf);
        let svg_gz = acc.check_poster(&format!("posters/math/{}.svg", m.slug))?;
        let (policy, wg) = if m.bundle == "math2" {
            (ScriptPolicy::Math2Boot, wasm_gz["math2"])
        } else {
            (ScriptPolicy::MathBoot, wasm_gz["math"])
        };
        let path = format!("math/{}/index.html", m.slug);
        acc.check_page(&path, policy, true, svg_gz + wg)?;
    }

    for g in &c.games {
        let svg_gz = acc.check_poster(&format!("posters/games/{}.svg", g.slug))?;
        let path = format!("games/{}/index.html", g.slug);
        let (policy, wg) = game_gate_spec(
            &g.bundle,
            wasm_gz["games2d"],
            wasm_gz["games3d"],
            wasm_gz["dracula3d"],
        );
        acc.check_page(&path, policy, true, svg_gz + wg)?;
    }

    let gs_svg_gz = acc.check_poster("posters/games/studio.svg")?;
    let gs_extra = gs_svg_gz + wasm_gz["gamestudio"];
    let (gs_path, gs_pol) = ("games/studio/index.html", ScriptPolicy::GameStudioBoot);
    acc.check_page(gs_path, gs_pol, true, gs_extra)?;

    let feed_raw = read_text(&built_dir.join("marketing-feed.json"))?;
    let expected_feed = c.models.len()
        + c.simulations.len()
        + c.solutions.len()
        + c.cheatsheets.len()
        + c.math.len()
        + c.games.len()
        + 1;
    let (feed_items, feed_findings) = check_marketing_feed(&feed_raw, expected_feed);
    acc.findings.extend(feed_findings);

    let (sitemap_urls, robots_valid) = check_sitemap(built_dir, &c, &mut acc.findings)?;
    let links = verify_links_lock(site_dir, &acc.ext_urls, &mut acc.findings)?;
    let det_findings = check_determinism(site_dir)?;
    let feed_deterministic =
        det_findings.is_empty() && feed_raw == site_prerender::feed::render_marketing_feed(&c);
    acc.findings.extend(det_findings);

    let telemetry = SiteTelemetry {
        sitemap_urls,
        feed_items,
        robots_valid,
        feed_deterministic,
        pages: acc.pages,
        bundles: bundle_facts,
        posters: acc.posters,
        links,
        receipts: acc.receipts,
        aprs,
    };
    acc.findings.extend(validate_site(&telemetry, nt_out)?);
    Ok(acc.findings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_site_passes_all_gates_and_determinism() {
        let site = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let out = std::env::temp_dir().join(format!("ipaiml-gate-ok-{}", std::process::id()));
        site_prerender::build(&site, &out).expect("build succeeds");
        let findings = verify(&site, &out).expect("verify runs");
        assert!(findings.is_empty(), "unexpected findings: {findings:?}");
        let det = check_determinism(&site).expect("determinism runs");
        assert!(det.is_empty(), "determinism findings: {det:?}");

        // Exercise failure paths cleanly.
        assert!(read_text(&out.join("missing.html")).is_err());
        let mut f = Vec::new();
        find_single_wasm_gz(&out.join("nonexistent"), "missing", &mut f);
        assert_eq!(f.len(), 1);
        check_page_budget("big.html", b"x", MAX_PAGE_GZ + 1, 0, &mut f);
        assert_eq!(f.len(), 2);

        let big_wasm_dir = out.join("bigwasm");
        fs::create_dir_all(&big_wasm_dir).unwrap();
        let mut state: u64 = 0x1234_5678_9abc_def0;
        let noisy: Vec<u8> = (0..90_000)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                state as u8
            })
            .collect();
        fs::write(big_wasm_dir.join("huge.wasm"), &noisy).unwrap();
        find_single_wasm_gz(&big_wasm_dir, "bigwasm", &mut f);
        assert!(f.len() >= 4); // exceeds MAX_WASM_GZ + missing boot/web

        let mut ta = BTreeMap::new();
        ta.insert("a".into(), b"1".to_vec());
        let mut tb = BTreeMap::new();
        tb.insert("a".into(), b"2".to_vec());
        assert_eq!(compare_trees(&ta, &tb).len(), 1);

        let mut rf = Vec::new();
        check_receipt_lock("x", "solution", "bashrs", &"a".repeat(64), None, &mut rf);
        let bad_lock = ReceiptLockEntry {
            slug: "x".into(),
            kind: "cheatsheet".into(),
            tool: "pmat".into(),
            tool_version: " ".into(),
            exit_code: 1,
            content_sha256: "bad".into(),
            cli_output_sha256: "short".into(),
        };
        check_receipt_lock(
            "x",
            "solution",
            "bashrs",
            &"a".repeat(64),
            Some(&bad_lock),
            &mut rf,
        );
        assert_eq!(rf.len(), 4);

        fs::write(out.join("robots.txt"), " ").unwrap();
        fs::write(out.join("sitemap.xml"), "<urlset></urlset>").unwrap();
        for entry in fs::read_dir(out.join("math2")).unwrap().flatten() {
            if entry.path().extension().and_then(|e| e.to_str()) == Some("wasm") {
                fs::write(entry.path(), &noisy).unwrap();
            }
        }
        for dir_name in ["games2d", "games3d", "dracula3d"] {
            fs::write(out.join(format!("{dir_name}/extra.txt")), b"ok").unwrap();
            for entry in fs::read_dir(out.join(dir_name)).unwrap().flatten() {
                if entry.path().extension().and_then(|e| e.to_str()) == Some("wasm") {
                    fs::write(entry.path(), &noisy).unwrap();
                }
            }
        }
        fs::write(out.join("apr/ols-regression.apr"), b"tampered").unwrap();
        check_game_bundle_gz(
            &out.join("nonexistent"),
            "games2d",
            0,
            MAX_GAMES2D_WASM_GZ,
            &mut f,
        );
        let bad = verify(&site, &out).expect("verify runs");
        assert!(bad.iter().any(|x| x.path == "robots.txt"));
        assert!(bad.iter().any(|x| x.rule == "sitemap"));
        assert!(bad.iter().any(|x| x.path == "math2"));
        assert!(bad.iter().any(|x| x.path == "games2d"));
        assert!(bad.iter().any(|x| x.path == "games3d"));
        assert!(bad.iter().any(|x| x.path == "dracula3d"));
        assert!(bad.iter().any(|x| x.rule == "apr-sha256"));
        assert!(bad.iter().any(|x| x.rule == "shacl"));

        assert_eq!(
            game_gate_spec("games2d", 10, 20, 30),
            (ScriptPolicy::Games2dBoot, 10)
        );
        assert_eq!(
            game_gate_spec("games3d", 10, 20, 30),
            (ScriptPolicy::Games3dBoot, 20)
        );
        assert_eq!(
            game_gate_spec("dracula3d", 10, 20, 30),
            (ScriptPolicy::Dracula3dBoot, 30)
        );
        let _ = fs::remove_dir_all(&out);
    }
}
