//! Full-site conformance gate for interactive.paiml.com.

pub mod checks;

use checks::{
    check_html_page, check_marketing_feed, check_palette_colors, check_svg_poster, gz_len, Finding,
    ScriptPolicy,
};
use regex::Regex;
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
) {
    if wasm_gz > max_wasm_gz {
        findings.push(Finding::new(
            "budget",
            name,
            format!("{name} WASM gz {wasm_gz} B exceeds {max_wasm_gz} B"),
        ));
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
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

fn check_sitemap(built_dir: &Path, c: &Content, findings: &mut Vec<Finding>) -> Result<(), String> {
    let robots = read_text(&built_dir.join("robots.txt"))?;
    if robots.trim().is_empty() {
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
    Ok(())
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

fn verify_top_pages(
    built_dir: &Path,
    shared_gz: usize,
    findings: &mut Vec<Finding>,
) -> Result<(), String> {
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
        let html = read_text(&built_dir.join(rel))?;
        findings.extend(check_html_page(
            &html,
            rel,
            ScriptPolicy::Zero,
            req_share,
            built_dir,
        ));
        check_page_budget(rel, html.as_bytes(), shared_gz, 0, findings);
    }
    Ok(())
}

fn is_hex64(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn expected_sheet_tool(slug: &str) -> &'static str {
    match slug {
        "claude-code-recap" | "bashrs-pmat-workflow" => "bashrs",
        "claude-code" => "pmat",
        "depyler-python-to-rust" => "depyler",
        "xpile-polyglot-transpile" => "xpile",
        "forjar-iac-converge" => "forjar",
        _ => "pv",
    }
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
) {
    let Some(r) = entry else {
        findings.push(Finding::new(
            "receipt-lock",
            "receipts.lock.toml",
            format!("missing receipt lock for '{slug}'"),
        ));
        return;
    };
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
}

/// Run the complete conformance gate over `built_dir` against `site_dir/content`.
pub fn verify(site_dir: &Path, built_dir: &Path) -> Result<Vec<Finding>, String> {
    let c = content::load(&site_dir.join("content"))?;
    let allowed: BTreeSet<String> = c.tokens.palette().into_iter().collect();
    let mut findings = Vec::new();

    let css = read_text(&built_dir.join("site.css"))?;
    findings.extend(check_palette_colors(&css, "site.css", &allowed));
    let fav = read_text(&built_dir.join("favicon.svg"))?;
    findings.extend(check_svg_poster(&fav, "favicon.svg", &allowed));
    let logo_gz = gz_len(&read_bytes(&built_dir.join("img/paiml-logo.svg"))?);
    let shared_gz = gz_len(css.as_bytes()) + logo_gz;

    let sim_wasm_gz = find_single_wasm_gz(&built_dir.join("sim"), "sim", &mut findings);
    let demos_wasm_gz = find_single_wasm_gz(&built_dir.join("demos"), "demos", &mut findings);
    let agents_wasm_gz = find_single_wasm_gz(&built_dir.join("agents"), "agents", &mut findings);
    let cloud_wasm_gz = find_single_wasm_gz(&built_dir.join("cloud"), "cloud", &mut findings);
    let apr_rt_wasm_gz = find_single_wasm_gz(&built_dir.join("apr_rt"), "apr_rt", &mut findings);
    let bashrs_wasm_gz = find_single_wasm_gz(&built_dir.join("bashrs"), "bashrs", &mut findings);
    let math_wasm_gz = find_single_wasm_gz(&built_dir.join("math"), "math", &mut findings);
    let math2_wasm_gz = find_single_wasm_gz(&built_dir.join("math2"), "math2", &mut findings);
    let energy_wasm_gz = find_single_wasm_gz(&built_dir.join("energy"), "energy", &mut findings);
    let bio_wasm_gz = find_single_wasm_gz(&built_dir.join("bio"), "bio", &mut findings);
    let aero_wasm_gz = find_single_wasm_gz(&built_dir.join("aero"), "aero", &mut findings);
    let tierb_wasm_gz = find_single_wasm_gz(&built_dir.join("tierb"), "tierb", &mut findings);
    let chaos_wasm_gz = find_single_wasm_gz(&built_dir.join("chaos"), "chaos", &mut findings);
    let quant_wasm_gz = find_single_wasm_gz(&built_dir.join("quant"), "quant", &mut findings);
    let opt_wasm_gz = find_single_wasm_gz(&built_dir.join("opt"), "opt", &mut findings);
    let labs_wasm_gz = find_single_wasm_gz(&built_dir.join("labs"), "labs", &mut findings);
    let games2d_wasm_gz = find_single_wasm_gz(&built_dir.join("games2d"), "games2d", &mut findings);
    check_game_bundle_gz(
        &built_dir.join("games2d"),
        "games2d",
        games2d_wasm_gz,
        MAX_GAMES2D_WASM_GZ,
        &mut findings,
    );
    let games3d_wasm_gz = find_single_wasm_gz(&built_dir.join("games3d"), "games3d", &mut findings);
    check_game_bundle_gz(
        &built_dir.join("games3d"),
        "games3d",
        games3d_wasm_gz,
        MAX_GAMES3D_WASM_GZ,
        &mut findings,
    );
    let dracula3d_wasm_gz =
        find_single_wasm_gz(&built_dir.join("dracula3d"), "dracula3d", &mut findings);
    check_game_bundle_gz(
        &built_dir.join("dracula3d"),
        "dracula3d",
        dracula3d_wasm_gz,
        MAX_GAME_BUNDLE_GZ,
        &mut findings,
    );
    let gamestudio_wasm_gz =
        find_single_wasm_gz(&built_dir.join("gamestudio"), "gamestudio", &mut findings);
    for (name, gz) in [
        ("math2", math2_wasm_gz),
        ("apr_rt", apr_rt_wasm_gz),
        ("chaos", chaos_wasm_gz),
        ("quant", quant_wasm_gz),
        ("opt", opt_wasm_gz),
        ("labs", labs_wasm_gz),
    ] {
        if gz > MAX_MATH2_WASM_GZ {
            findings.push(Finding::new(
                "budget",
                name,
                format!("{name} WASM gz {gz} B exceeds {MAX_MATH2_WASM_GZ} B"),
            ));
        }
    }

    verify_top_pages(built_dir, shared_gz, &mut findings)?;

    for m in &c.models {
        let svg_rel = format!("posters/models/{}.svg", m.slug);
        let svg = read_text(&built_dir.join(&svg_rel))?;
        findings.extend(check_svg_poster(&svg, &svg_rel, &allowed));
        let rel = format!("models/{}/index.html", m.slug);
        let html = read_text(&built_dir.join(&rel))?;
        let (policy, extra) = (ScriptPolicy::AprRtBoot, apr_rt_wasm_gz);
        findings.extend(check_html_page(&html, &rel, policy, true, built_dir));
        check_page_budget(
            &rel,
            html.as_bytes(),
            shared_gz,
            gz_len(svg.as_bytes()) + extra,
            &mut findings,
        );
    }

    for s in &c.simulations {
        let svg_rel = format!("posters/simulations/{}.svg", s.slug);
        let svg = read_text(&built_dir.join(&svg_rel))?;
        findings.extend(check_svg_poster(&svg, &svg_rel, &allowed));
        let rel = format!("simulations/{}/index.html", s.slug);
        let html = read_text(&built_dir.join(&rel))?;
        let (policy, wasm_gz) = match s.bundle.as_str() {
            "sim" => (ScriptPolicy::SimBoot, sim_wasm_gz),
            "demos" => (ScriptPolicy::DemosBoot, demos_wasm_gz),
            "agents" => (ScriptPolicy::AgentsBoot, agents_wasm_gz),
            "cloud" => (ScriptPolicy::CloudBoot, cloud_wasm_gz),
            "energy" => (ScriptPolicy::EnergyBoot, energy_wasm_gz),
            "bio" => (ScriptPolicy::BioBoot, bio_wasm_gz),
            "aero" => (ScriptPolicy::AeroBoot, aero_wasm_gz),
            "tierb" => (ScriptPolicy::TierbBoot, tierb_wasm_gz),
            "chaos" => (ScriptPolicy::ChaosBoot, chaos_wasm_gz),
            "quant" => (ScriptPolicy::QuantBoot, quant_wasm_gz),
            "opt" => (ScriptPolicy::OptBoot, opt_wasm_gz),
            _ => (ScriptPolicy::LabsBoot, labs_wasm_gz),
        };
        findings.extend(check_html_page(&html, &rel, policy, true, built_dir));
        check_page_budget(
            &rel,
            html.as_bytes(),
            shared_gz,
            gz_len(svg.as_bytes()) + wasm_gz,
            &mut findings,
        );
    }

    for sol in &c.solutions {
        let expected_sha = solution_receipt_sha256(sol);
        let expected_tool = if sol.tool == "aprender-contracts" {
            "pv"
        } else {
            sol.tool.as_str()
        };
        check_receipt_lock(
            &sol.slug,
            "solution",
            expected_tool,
            &expected_sha,
            c.receipts.get(&sol.slug),
            &mut findings,
        );
        let svg_rel = format!("posters/solutions/{}.svg", sol.slug);
        let svg = read_text(&built_dir.join(&svg_rel))?;
        findings.extend(check_svg_poster(&svg, &svg_rel, &allowed));
        let rel = format!("solutions/{}/index.html", sol.slug);
        let html = read_text(&built_dir.join(&rel))?;
        let (policy, extra) = if sol.slug == "bashrs-strict-ci-gate" {
            (ScriptPolicy::BashrsBoot, bashrs_wasm_gz)
        } else {
            (ScriptPolicy::Zero, 0)
        };
        findings.extend(check_html_page(&html, &rel, policy, true, built_dir));
        check_page_budget(
            &rel,
            html.as_bytes(),
            shared_gz,
            gz_len(svg.as_bytes()) + extra,
            &mut findings,
        );
    }

    for sh in &c.cheatsheets {
        let expected_sha = cheatsheet_receipt_sha256(sh);
        check_receipt_lock(
            &sh.slug,
            "cheatsheet",
            expected_sheet_tool(&sh.slug),
            &expected_sha,
            c.receipts.get(&sh.slug),
            &mut findings,
        );
        let svg_rel = format!("posters/cheatsheets/{}.svg", sh.slug);
        let svg = read_text(&built_dir.join(&svg_rel))?;
        findings.extend(check_svg_poster(&svg, &svg_rel, &allowed));
        let rel = format!("cheatsheets/{}/index.html", sh.slug);
        let html = read_text(&built_dir.join(&rel))?;
        findings.extend(check_html_page(
            &html,
            &rel,
            ScriptPolicy::Zero,
            true,
            built_dir,
        ));
        check_page_budget(
            &rel,
            html.as_bytes(),
            shared_gz,
            gz_len(svg.as_bytes()),
            &mut findings,
        );
    }

    for m in &c.math {
        let expected_sha = math_receipt_sha256(m);
        check_receipt_lock(
            &m.slug,
            "math",
            "pv",
            &expected_sha,
            c.receipts.get(&m.slug),
            &mut findings,
        );
        let svg_rel = format!("posters/math/{}.svg", m.slug);
        let svg = read_text(&built_dir.join(&svg_rel))?;
        findings.extend(check_svg_poster(&svg, &svg_rel, &allowed));
        let rel = format!("math/{}/index.html", m.slug);
        let html = read_text(&built_dir.join(&rel))?;
        let (policy, extra) = if m.bundle == "math2" {
            (ScriptPolicy::Math2Boot, math2_wasm_gz)
        } else {
            (ScriptPolicy::MathBoot, math_wasm_gz)
        };
        findings.extend(check_html_page(&html, &rel, policy, true, built_dir));
        check_page_budget(
            &rel,
            html.as_bytes(),
            shared_gz,
            gz_len(svg.as_bytes()) + extra,
            &mut findings,
        );
    }

    for g in &c.games {
        let svg_rel = format!("posters/games/{}.svg", g.slug);
        let svg = read_text(&built_dir.join(&svg_rel))?;
        findings.extend(check_svg_poster(&svg, &svg_rel, &allowed));
        let rel = format!("games/{}/index.html", g.slug);
        let html = read_text(&built_dir.join(&rel))?;
        let (policy, extra) = game_gate_spec(
            &g.bundle,
            games2d_wasm_gz,
            games3d_wasm_gz,
            dracula3d_wasm_gz,
        );
        findings.extend(check_html_page(&html, &rel, policy, true, built_dir));
        check_page_budget(
            &rel,
            html.as_bytes(),
            shared_gz,
            gz_len(svg.as_bytes()) + extra,
            &mut findings,
        );
    }

    let gs_svg_rel = "posters/games/studio.svg";
    let gs_svg = read_text(&built_dir.join(gs_svg_rel))?;
    findings.extend(check_svg_poster(&gs_svg, gs_svg_rel, &allowed));
    let gs_rel = "games/studio/index.html";
    let gs_html = read_text(&built_dir.join(gs_rel))?;
    findings.extend(check_html_page(
        &gs_html,
        gs_rel,
        ScriptPolicy::GameStudioBoot,
        true,
        built_dir,
    ));
    check_page_budget(
        gs_rel,
        gs_html.as_bytes(),
        shared_gz,
        gz_len(gs_svg.as_bytes()) + gamestudio_wasm_gz,
        &mut findings,
    );

    let feed_raw = read_text(&built_dir.join("marketing-feed.json"))?;
    let expected_feed = c.models.len()
        + c.simulations.len()
        + c.solutions.len()
        + c.cheatsheets.len()
        + c.math.len()
        + c.games.len()
        + 1;
    findings.extend(check_marketing_feed(&feed_raw, expected_feed));

    check_sitemap(built_dir, &c, &mut findings)?;
    Ok(findings)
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
