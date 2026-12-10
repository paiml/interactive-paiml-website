//! Full-site conformance gate for interactive.paiml.com.

pub mod checks;
pub mod links;
pub mod shacl;

use checks::{
    check_api_catalog, check_api_surfaces, check_cheatsheet_detail, check_embed_capable,
    check_home_product_count, check_marketing_feed, check_mobile_game_css, check_palette_colors,
    check_redirects, check_sim_index, check_svg_poster, gz_len, inspect_html_page, Finding,
    ScriptPolicy,
};
use links::{collect_page_links, verify_links_lock};
use regex::Regex;
use sha2::{Digest, Sha256};
use shacl::{
    validate_site, AprFact, BundleFact, BundleTier, FinancePageFact, NotebookPageFact, PageFact,
    PosterFact, ReceiptFact, SimIndexFact, SiteTelemetry,
};
use site_prerender::content::{self, Content, ReceiptLockEntry};
use site_prerender::feed::{
    cheatsheet_receipt_sha256, math_receipt_sha256, solution_receipt_sha256,
};
use site_prerender::vendor;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

const MAX_PAGE_GZ: usize = 800 * 1024;
const MAX_WASM_GZ: usize = 65 * 1024;
const MAX_HEAVY_SIM_WASM_GZ: usize = 120 * 1024;
const MAX_RACK_SIM_WASM_GZ: usize = 150 * 1024;
const MAX_MATH2_WASM_GZ: usize = 50 * 1024;
const MAX_GAMES2D_WASM_GZ: usize = 55 * 1024;
const MAX_GAMES3D_WASM_GZ: usize = 57 * 1024;
const MAX_PACK_WASM_GZ: usize = 58_368;
const MAX_TERMSIM_WASM_GZ: usize = 30 * 1024;
const MAX_MP4_EXPORT_WASM_GZ: usize = 34_816;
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

/// Largest gzipped WASM a pack may ship.
fn wasm_gz_limit(pack: &str) -> usize {
    match pack_tier(pack) {
        BundleTier::HeavySim => MAX_HEAVY_SIM_WASM_GZ,
        BundleTier::RackSim => MAX_RACK_SIM_WASM_GZ,
        _ => MAX_WASM_GZ,
    }
}

/// Gzipped size of one bundle's WASM, with a finding when it is over its pack's limit.
fn check_wasm_budget(p: &Path, pack: &str, bytes: &[u8], findings: &mut Vec<Finding>) -> usize {
    let gz = gz_len(bytes);
    let limit = wasm_gz_limit(pack);
    if gz > limit {
        findings.push(Finding::new(
            "budget",
            p.display().to_string(),
            format!("WASM gz {gz} B exceeds {limit} B"),
        ));
    }
    gz
}

fn find_single_wasm_gz(dir: &Path, pack: &str, findings: &mut Vec<Finding>) -> usize {
    let Ok(entries) = fs::read_dir(dir) else {
        findings.push(Finding::new("budget", pack, "missing bundle directory"));
        return 0;
    };
    let prefix = vendor::pack_prefix(pack);
    let boot_re = Regex::new(&format!(r"^{prefix}_boot\.[0-9a-f]{{16}}\.js$")).expect("valid");
    let web_re = Regex::new(&format!(r"^{prefix}_web\.[0-9a-f]{{16}}\.js$")).expect("valid");
    let (mut wasm_count, mut raw_len, mut total_gz) = (0usize, 0usize, 0usize);
    let (mut has_boot, mut has_web) = (false, false);

    for entry in entries.flatten() {
        let p = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        let non_empty = fs::metadata(&p).is_ok_and(|m| m.len() > 0);
        has_boot |= boot_re.is_match(&name) && non_empty;
        has_web |= web_re.is_match(&name) && non_empty;
        if p.extension().and_then(|e| e.to_str()) == Some("wasm") {
            let bytes = fs::read(&p).unwrap_or_default();
            wasm_count += 1;
            raw_len += bytes.len();
            total_gz += check_wasm_budget(&p, pack, &bytes, findings);
        }
    }
    if wasm_count != 1 || raw_len == 0 || !has_boot || !has_web {
        findings.push(Finding::new(
            "budget",
            pack,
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
    let cap = 11
        + c.models.len()
        + c.simulations.len()
        + c.solutions.len()
        + c.cheatsheets.len()
        + c.math.len()
        + c.games.len()
        + c.terminals.len()
        + c.finance.len();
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
    urls.push(format!("{o}terminals/"));
    urls.extend(
        c.terminals
            .iter()
            .map(|t| format!("{o}terminals/{}/", t.slug)),
    );
    urls.push(format!("{o}maps/"));
    urls.push(format!("{o}maps/us-economic-atlas/"));
    urls.push(format!("{o}finance/"));
    urls.extend(c.finance.iter().map(|f| format!("{o}finance/{}/", f.slug)));
    urls.push(format!("{o}notebooks/"));
    urls.extend(
        c.notebooks
            .iter()
            .map(|n| format!("{o}notebooks/{}/", n.slug)),
    );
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
pub fn check_determinism(
    site_dir: &Path,
    stamp: &site_prerender::stamp::BuildStamp,
) -> Result<Vec<Finding>, String> {
    let pid = std::process::id();
    let dir_a = std::env::temp_dir().join(format!("ipaiml-det-a-{pid}"));
    let dir_b = std::env::temp_dir().join(format!("ipaiml-det-b-{pid}"));
    site_prerender::build(site_dir, &dir_a, stamp)?;
    site_prerender::build(site_dir, &dir_b, stamp)?;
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
        policy: ScriptPolicy<'_>,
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
        let finance = matches!(policy, ScriptPolicy::Pack(p) if p.starts_with("finance-pack-"))
            .then_some(FinancePageFact {
                citation_count: m.finance_citation_count,
                vintage_date: m.finance_vintage_date,
                license_spdx: m.finance_license_spdx,
                mathml_count: m.finance_mathml_count,
                disclaimer_present: m.finance_disclaimer_present,
            });
        let notebook = matches!(policy, ScriptPolicy::Pack(p) if p.starts_with("nb-pack-"))
            .then_some(NotebookPageFact {
                seed: m.notebook_seed,
                license_spdx: m.notebook_license_spdx,
                reference_vector: m.notebook_ref_vector,
                falsified_by: m.notebook_falsified_by,
                prose_count: m.notebook_prose_count,
                dataset_sha256: m.notebook_dataset_sha256,
                sibling_present: m.notebook_sibling_present,
            });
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
            finance,
            notebook,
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
        ("terminals/index.html", true),
        ("maps/index.html", true),
        ("finance/index.html", true),
        ("notebooks/index.html", true),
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

fn verify_active_bundles_manifest(
    site_dir: &Path,
    built_dir: &Path,
    active: &BTreeSet<String>,
    findings: &mut Vec<Finding>,
) {
    if let Err(err) = vendor::check_vendor_packs(site_dir, active) {
        findings.push(Finding::new("bundles", "site/vendor", err));
    }
    let Ok(raw) = fs::read_to_string(built_dir.join(".active-bundles")) else {
        findings.push(Finding::new(
            "bundles",
            ".active-bundles",
            "missing .active-bundles manifest",
        ));
        return;
    };
    let mut listed = BTreeSet::new();
    for line in raw.lines() {
        let pack = line.trim();
        if pack.is_empty() || !listed.insert(pack.to_string()) {
            findings.push(Finding::new(
                "bundles",
                ".active-bundles",
                format!("empty or duplicate pack line '{pack}' in .active-bundles"),
            ));
        }
    }
    if listed.is_empty() || &listed != active {
        findings.push(Finding::new(
            "bundles",
            ".active-bundles",
            "built .active-bundles does not match active content packs",
        ));
    }
}

fn check_pack_budget(
    built_dir: &Path,
    pack: &str,
    wasm_gz: usize,
    findings: &mut Vec<Finding>,
) -> usize {
    if matches!(pack, "math2" | "chaos" | "quant" | "opt" | "labs") && wasm_gz > MAX_MATH2_WASM_GZ {
        findings.push(Finding::new(
            "budget",
            pack,
            format!("{pack} WASM gz {wasm_gz} B exceeds {MAX_MATH2_WASM_GZ} B"),
        ));
        wasm_gz
    } else if pack == "games2d" {
        check_game_bundle_gz(
            &built_dir.join(pack),
            pack,
            wasm_gz,
            MAX_GAMES2D_WASM_GZ,
            findings,
        )
    } else if pack == "games3d" || pack == "dracula3d" {
        check_game_bundle_gz(
            &built_dir.join(pack),
            pack,
            wasm_gz,
            MAX_GAMES3D_WASM_GZ,
            findings,
        )
    } else if pack == "termsim" {
        check_game_bundle_gz(
            &built_dir.join(pack),
            pack,
            wasm_gz,
            MAX_TERMSIM_WASM_GZ,
            findings,
        )
    } else if pack == "mp4-export" {
        check_game_bundle_gz(
            &built_dir.join(pack),
            pack,
            wasm_gz,
            MAX_MP4_EXPORT_WASM_GZ,
            findings,
        )
    } else if pack == "maps"
        || pack == "apr_rt"
        || pack.starts_with("arcade-pack-")
        || pack.starts_with("arcade3d-pack-")
        || pack.starts_with("sim-pack-")
        || pack.starts_with("sim3d-pack-")
        || pack.starts_with("finance-pack-")
        || pack.starts_with("nb-pack-")
    {
        check_game_bundle_gz(
            &built_dir.join(pack),
            pack,
            wasm_gz,
            MAX_PACK_WASM_GZ,
            findings,
        )
    } else {
        wasm_gz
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

const COMPACT_PACKS: &[&str] = &[
    "math2",
    "chaos",
    "quant",
    "opt",
    "labs",
    "termsim",
    "mp4-export",
];
const GAMES3D_PACKS: &[&str] = &["games3d", "dracula3d", "maps"];

/// Tier of a flagship simulation engine, or the standard tier for every other pack.
fn flagship_tier(pack: &str) -> BundleTier {
    match pack {
        "webos" | "mlops" => BundleTier::HeavySim,
        "k8s" => BundleTier::RackSim,
        _ => BundleTier::Standard,
    }
}

fn pack_tier(pack: &str) -> BundleTier {
    if COMPACT_PACKS.contains(&pack) {
        BundleTier::Compact
    } else if pack == "games2d" {
        BundleTier::Games2d
    } else if GAMES3D_PACKS.contains(&pack) || pack.starts_with("nb-pack-") {
        BundleTier::Games3d
    } else {
        flagship_tier(pack)
    }
}

fn collect_active_bundles(
    built_dir: &Path,
    active: &BTreeSet<String>,
    findings: &mut Vec<Finding>,
) -> (BTreeMap<String, usize>, Vec<BundleFact>) {
    let mut map = BTreeMap::new();
    let mut facts = Vec::with_capacity(active.len());
    for pack in active {
        let dir = built_dir.join(pack);
        let before = findings.len();
        let wasm_gz = find_single_wasm_gz(&dir, pack, findings);
        let total_gz = check_pack_budget(built_dir, pack, wasm_gz, findings);
        map.insert(pack.clone(), wasm_gz);
        facts.push(BundleFact {
            prefix: pack.clone(),
            tier: pack_tier(pack),
            wasm_gz_bytes: wasm_gz,
            total_gz_bytes: total_gz,
            clean: findings.len() == before,
        });
    }
    (map, facts)
}

fn verify_models_and_sims(
    c: &Content,
    acc: &mut GateAccum<'_>,
    pack_wasm_gz: &BTreeMap<String, usize>,
) -> Result<(), String> {
    let apr_rt_gz = pack_wasm_gz.get("apr_rt").copied().unwrap_or(0);
    for m in &c.models {
        let svg_gz = acc.check_poster(&format!("posters/models/{}.svg", m.slug))?;
        let path = format!("models/{}/index.html", m.slug);
        acc.check_page(
            &path,
            ScriptPolicy::Pack("apr_rt"),
            true,
            svg_gz + apr_rt_gz,
        )?;
    }

    for s in &c.simulations {
        let svg_gz = acc.check_poster(&format!("posters/simulations/{}.svg", s.slug))?;
        let wg = pack_wasm_gz.get(&s.bundle).copied().unwrap_or(0);
        let path = format!("simulations/{}/index.html", s.slug);
        acc.check_page(&path, ScriptPolicy::Pack(&s.bundle), true, svg_gz + wg)?;
    }
    Ok(())
}

fn verify_solutions_sheets_math(
    c: &Content,
    acc: &mut GateAccum<'_>,
    pack_wasm_gz: &BTreeMap<String, usize>,
) -> Result<(), String> {
    let bashrs_gz = pack_wasm_gz.get("bashrs").copied().unwrap_or(0);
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
            (ScriptPolicy::Pack("bashrs"), bashrs_gz)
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
        let html = read_text(&acc.built_dir.join(&path))?;
        acc.findings.extend(check_cheatsheet_detail(&html, &path));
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
        let wg = pack_wasm_gz.get(&m.bundle).copied().unwrap_or(0);
        let path = format!("math/{}/index.html", m.slug);
        acc.check_page(&path, ScriptPolicy::Pack(&m.bundle), true, svg_gz + wg)?;
    }
    Ok(())
}

fn verify_games_and_studio(
    c: &Content,
    acc: &mut GateAccum<'_>,
    pack_wasm_gz: &BTreeMap<String, usize>,
) -> Result<(), String> {
    for g in &c.games {
        let svg_gz = acc.check_poster(&format!("posters/games/{}.svg", g.slug))?;
        let wg = pack_wasm_gz.get(&g.bundle).copied().unwrap_or(0);
        let path = format!("games/{}/index.html", g.slug);
        acc.check_page(&path, ScriptPolicy::Pack(&g.bundle), true, svg_gz + wg)?;
    }

    for f in &c.finance {
        let svg_gz = acc.check_poster(&format!("posters/finance/{}.svg", f.slug))?;
        let wg = pack_wasm_gz.get(&f.bundle).copied().unwrap_or(0);
        let path = format!("finance/{}/index.html", f.slug);
        acc.check_page(&path, ScriptPolicy::Pack(&f.bundle), true, svg_gz + wg)?;
    }

    for n in &c.notebooks {
        let svg_gz = acc.check_poster(&format!("posters/notebooks/{}.svg", n.slug))?;
        let wg = pack_wasm_gz.get(&n.bundle).copied().unwrap_or(0);
        let path = format!("notebooks/{}/index.html", n.slug);
        acc.check_page(&path, ScriptPolicy::Pack(&n.bundle), true, svg_gz + wg)?;
    }

    let gs_svg_gz = acc.check_poster("posters/games/studio.svg")?;
    let gs_wg = pack_wasm_gz.get("gamestudio").copied().unwrap_or(0);
    let gs_pol = ScriptPolicy::Pack("gamestudio");
    acc.check_page("games/studio/index.html", gs_pol, true, gs_svg_gz + gs_wg)?;

    let maps_svg_gz = acc.check_poster("posters/maps/us-economic-atlas.svg")?;
    let maps_wg = pack_wasm_gz.get("maps").copied().unwrap_or(0);
    acc.check_page(
        "maps/us-economic-atlas/index.html",
        ScriptPolicy::Pack("maps"),
        true,
        maps_svg_gz + maps_wg,
    )
}

fn verify_terminals(
    c: &Content,
    acc: &mut GateAccum<'_>,
    pack_wasm_gz: &BTreeMap<String, usize>,
) -> Result<(), String> {
    let wg = pack_wasm_gz.get("termsim").copied().unwrap_or(0);
    for t in &c.terminals {
        let svg_gz = acc.check_poster(&format!("posters/terminals/{}.svg", t.slug))?;
        let path = format!("terminals/{}/index.html", t.slug);
        acc.check_page(&path, ScriptPolicy::Pack("termsim"), true, svg_gz + wg)?;
    }
    Ok(())
}

/// Per-simulation facts for SHACL, read back from the built index (empty when it does not parse;
/// `check_sim_index` already reports that).
fn sim_index_facts(raw: &str) -> Vec<SimIndexFact> {
    serde_json::from_str::<site_prerender::sim_index::SimIndexV1>(raw)
        .map(|index| {
            index
                .simulations
                .iter()
                .map(|s| SimIndexFact {
                    id: s.id.clone(),
                    scenario_count: s.scenarios.len(),
                    concept_tag_count: s.concept_tags.len(),
                    track_d_score: u64::from(s.track_d_score),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The exact shape of `api/v1/build.json`. Serde refuses unknown keys and duplicate keys.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct BuildJsonRead {
    commit: String,
    commit_time: String,
}

/// `api/v1/build.json` must be exactly the two provenance keys, once each, matching the gated commit.
fn check_build_json(raw: &str, stamp: &site_prerender::stamp::BuildStamp) -> Vec<Finding> {
    let path = "api/v1/build.json";
    let parsed = match serde_json::from_str::<BuildJsonRead>(raw) {
        Ok(parsed) => parsed,
        Err(err) => {
            let message =
                format!("build.json must be exactly commit and commit_time, once each: {err}");
            return vec![Finding::new("build-json", path, message)];
        }
    };
    let mut out = Vec::new();
    if parsed.commit != stamp.commit() {
        out.push(Finding::new(
            "build-json",
            path,
            "commit is not the commit being gated",
        ));
    }
    if parsed.commit_time != stamp.time() {
        out.push(Finding::new(
            "build-json",
            path,
            "commit_time is not the committer time of the gated commit",
        ));
    }
    out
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
    let apr_assets = vendor::load_apr_assets(site_dir)?;
    let active = vendor::active_packs(&c, &apr_assets.hashes);
    let allowed: BTreeSet<String> = c.tokens.palette().into_iter().collect();
    let mut findings = Vec::new();

    let css = read_text(&built_dir.join("site.css"))?;
    findings.extend(check_palette_colors(&css, "site.css", &allowed));
    findings.extend(check_mobile_game_css(&css, "site.css"));
    let fav = read_text(&built_dir.join("favicon.svg"))?;
    findings.extend(check_svg_poster(&fav, "favicon.svg", &allowed));
    let shared_gz =
        gz_len(css.as_bytes()) + gz_len(&read_bytes(&built_dir.join("img/paiml-logo.svg"))?);

    verify_active_bundles_manifest(site_dir, built_dir, &active, &mut findings);
    let (wasm_gz, bundle_facts) = collect_active_bundles(built_dir, &active, &mut findings);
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
    let redirect_rows = site_prerender::redirects::load(&site_dir.join("content"))?;
    acc.findings
        .extend(check_redirects(&redirect_rows, &c.site.origin, built_dir));
    verify_models_and_sims(&c, &mut acc, &wasm_gz)?;
    verify_solutions_sheets_math(&c, &mut acc, &wasm_gz)?;
    verify_games_and_studio(&c, &mut acc, &wasm_gz)?;
    verify_terminals(&c, &mut acc, &wasm_gz)?;

    let feed_raw = read_text(&built_dir.join("marketing-feed.json"))?;
    let expected_feed = c.product_count();
    let (feed_items, feed_findings) = check_marketing_feed(&feed_raw, expected_feed);
    acc.findings.extend(feed_findings);

    let api_catalog_raw = read_text(&built_dir.join("api/v1/catalog.json"))?;
    acc.findings
        .extend(check_api_catalog(&api_catalog_raw, expected_feed));
    let api_surfaces_raw = read_text(&built_dir.join("api/v1/surfaces.json"))?;
    acc.findings.extend(check_api_surfaces(&api_surfaces_raw));
    let sim_index_raw = read_text(&built_dir.join("api/v1/sim-index.json"))?;
    let expected_sim_ids: BTreeSet<String> = c.simulations.iter().map(|s| s.slug.clone()).collect();
    let ledger = site_prerender::sim_index::load_published_ledger(&site_dir.join("content"))?;
    let stamp = site_prerender::stamp::BuildStamp::from_git(site_dir)?;
    acc.findings.extend(check_sim_index(
        &sim_index_raw,
        &expected_sim_ids,
        built_dir,
        &ledger,
        &stamp,
    ));
    let build_raw = read_text(&built_dir.join("api/v1/build.json"))?;
    acc.findings.extend(check_build_json(&build_raw, &stamp));
    for (name, raw) in [
        ("marketing-feed.json", &feed_raw),
        ("api/v1/catalog.json", &api_catalog_raw),
    ] {
        acc.findings
            .extend(check_embed_capable(raw, name, built_dir));
    }

    let (sitemap_urls, robots_valid) = check_sitemap(built_dir, &c, &mut acc.findings)?;
    let home_html = read_text(&built_dir.join("index.html"))?;
    let sitemap_raw = read_text(&built_dir.join("sitemap.xml"))?;
    acc.findings
        .extend(check_home_product_count(&home_html, &sitemap_raw));
    let links = verify_links_lock(site_dir, &acc.ext_urls, &mut acc.findings)?;
    let det_findings = check_determinism(site_dir, &stamp)?;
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
        sim_index: sim_index_facts(&sim_index_raw),
    };
    acc.findings.extend(validate_site(&telemetry, nt_out)?);
    Ok(acc.findings)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn incompressible(len: usize) -> Vec<u8> {
        let mut state: u64 = 0x1234_5678_9abc_def0;
        (0..len)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                state as u8
            })
            .collect()
    }

    /// Findings for a bundle of `pack` whose WASM gzips to about `gz` bytes.
    fn wasm_findings(pack: &str, gz: usize) -> usize {
        let mut f = Vec::new();
        check_wasm_budget(Path::new("x.wasm"), pack, &incompressible(gz), &mut f);
        f.len()
    }

    #[test]
    fn each_pack_is_held_to_its_own_wasm_tier() {
        for (pack, limit) in [
            ("webos", 120 * 1024),
            ("mlops", 120 * 1024),
            ("k8s", 150 * 1024),
            ("aero", 65 * 1024),
            ("games2d", 65 * 1024),
            ("math2", 65 * 1024),
        ] {
            assert_eq!(wasm_findings(pack, limit - 1024), 0, "{pack} under {limit}");
            assert_eq!(wasm_findings(pack, limit + 1), 1, "{pack} over {limit}");
        }
    }

    #[test]
    fn build_json_must_name_exactly_the_gated_commit() {
        let commit = "0123456789abcdef0123456789abcdef01234567";
        let time = "2026-12-08T19:03:22Z";
        let stamp = site_prerender::stamp::BuildStamp::new(commit, time).expect("stamp");
        let good = format!(r#"{{"commit":"{commit}","commit_time":"{time}"}}"#);
        assert!(check_build_json(&good, &stamp).is_empty());
        let other = "e".repeat(40);
        let moved = format!(r#"{{"commit":"{other}","commit_time":"{time}"}}"#);
        assert!(check_build_json(&moved, &stamp)
            .iter()
            .any(|f| f.message.contains("not the commit being gated")));
        let late = format!(r#"{{"commit":"{commit}","commit_time":"2020-01-01T00:00:00Z"}}"#);
        assert!(check_build_json(&late, &stamp)
            .iter()
            .any(|f| f.message.contains("committer time")));
        let extra = format!(r#"{{"commit":"{commit}","commit_time":"{time}","x":1}}"#);
        assert!(check_build_json(&extra, &stamp)
            .iter()
            .any(|f| f.message.contains("exactly")));
        let dup = format!(r#"{{"commit":"{other}","commit_time":"{time}","commit":"{commit}"}}"#);
        let dup_findings = check_build_json(&dup, &stamp);
        assert_eq!(
            dup_findings.len(),
            1,
            "a duplicate key is refused, not last-wins"
        );
        assert!(dup_findings[0].message.contains("once each"));
        assert!(check_build_json("[]", &stamp)
            .iter()
            .any(|f| f.message.contains("once each")));
    }

    #[test]
    fn real_site_passes_all_gates_and_determinism() {
        let site = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let out = std::env::temp_dir().join(format!("ipaiml-gate-ok-{}", std::process::id()));
        let stamp = site_prerender::stamp::BuildStamp::from_git(&site).expect("git stamp");
        site_prerender::build(&site, &out, &stamp).expect("build succeeds");
        let findings = verify(&site, &out).expect("verify runs");
        assert!(findings.is_empty(), "unexpected findings: {findings:?}");
        let det = check_determinism(&site, &stamp).expect("determinism runs");
        assert!(det.is_empty(), "determinism findings: {det:?}");

        // An index built at another commit than the one being gated is refused.
        let idx_path = out.join("api/v1/sim-index.json");
        let idx_ok = fs::read_to_string(&idx_path).unwrap();
        assert!(
            idx_ok.contains(stamp.commit()),
            "index carries the real commit"
        );
        fs::write(&idx_path, idx_ok.replace(stamp.commit(), &"e".repeat(40))).unwrap();
        let moved = verify(&site, &out).expect("verify runs");
        assert!(moved
            .iter()
            .any(|f| f.message.contains("is not the commit being gated")));
        fs::write(&idx_path, idx_ok).unwrap();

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
        assert!(bad.iter().any(|x| x.rule == "home-count"));
        assert!(bad.iter().any(|x| x.path == "math2"));
        assert!(bad.iter().any(|x| x.path == "games2d"));
        assert!(bad.iter().any(|x| x.path == "games3d"));
        assert!(bad.iter().any(|x| x.path == "dracula3d"));
        assert!(bad.iter().any(|x| x.rule == "apr-sha256"));
        assert!(bad.iter().any(|x| x.rule == "shacl"));

        let mut bf = Vec::new();
        let mut active = BTreeSet::new();
        active.insert("sim".to_string());
        verify_active_bundles_manifest(Path::new("/nonexistent-site"), &out, &active, &mut bf);
        assert!(bf.iter().any(|x| x.path == "site/vendor"));
        assert!(bf.iter().any(|x| x.path == ".active-bundles"));

        fs::remove_file(out.join(".active-bundles")).unwrap();
        verify_active_bundles_manifest(&site, &out, &active, &mut bf);
        assert!(bf
            .iter()
            .any(|x| x.message.contains("missing .active-bundles")));

        fs::write(out.join(".active-bundles"), "\nsim\nsim\n").unwrap();
        verify_active_bundles_manifest(&site, &out, &active, &mut bf);
        assert!(bf.iter().any(|x| x.message.contains("empty or duplicate")));

        check_pack_budget(&out, "arcade-pack-01", MAX_PACK_WASM_GZ + 1, &mut bf);
        assert!(bf.iter().any(|x| x.path == "arcade-pack-01"));
        check_pack_budget(&out, "termsim", MAX_TERMSIM_WASM_GZ + 1, &mut bf);
        assert!(bf.iter().any(|x| x.path == "termsim"));

        // Exercise missing-HTML error propagation across all 3 content verifiers.
        let game_html = out.join("games/pong/index.html");
        let game_bak = fs::read(&game_html).unwrap();
        fs::remove_file(&game_html).unwrap();
        assert!(verify(&site, &out).is_err());
        fs::write(&game_html, game_bak).unwrap();

        let sol_html = out.join("solutions/bashrs-strict-ci-gate/index.html");
        let sol_bak = fs::read(&sol_html).unwrap();
        fs::remove_file(&sol_html).unwrap();
        assert!(verify(&site, &out).is_err());
        fs::write(&sol_html, sol_bak).unwrap();

        fs::remove_file(out.join("models/ols-regression/index.html")).unwrap();
        assert!(verify(&site, &out).is_err());
        let _ = fs::remove_dir_all(&out);
    }
}
