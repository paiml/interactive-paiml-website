//! Pure-Rust deterministic site builder for interactive.paiml.com.

pub mod build_json;
pub mod content;
pub mod feed;
pub mod html;
pub mod models_page;
pub mod notebooks_page;
pub mod page;
pub mod poster;
pub mod redirects;
pub mod sim_index;
pub mod stamp;
pub mod style;
pub mod termtape;
pub mod vendor;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

fn check_io<T>(path: &Path, res: Result<T, std::io::Error>) -> Result<T, String> {
    res.map_err(|e| format!("{}: {e}", path.display()))
}

fn write_file(root: &Path, rel: &str, bytes: &[u8]) -> Result<(), String> {
    let dest = root.join(rel);
    let parent = dest.parent().unwrap_or(root);
    check_io(parent, fs::create_dir_all(parent))?;
    check_io(&dest, fs::write(&dest, bytes))
}

fn insert_poster(
    files: &mut BTreeMap<String, Vec<u8>>,
    rel_stem: &str,
    svg: String,
    bg_hex: &str,
) -> Result<(), String> {
    let png = poster::rasterize_svg_to_og_png(&svg, bg_hex)?;
    files.insert(format!("{rel_stem}.svg"), svg.into_bytes());
    files.insert(format!("{rel_stem}.png"), png);
    Ok(())
}

fn require_apr_sha<'a>(
    slug: &str,
    hashes: &'a BTreeMap<String, String>,
) -> Result<&'a str, String> {
    hashes
        .get(slug)
        .map(String::as_str)
        .ok_or_else(|| format!("{slug}: missing .apr sha256"))
}

fn resolve_apr_sha<'a>(
    apr_blob: Option<&str>,
    slug: &str,
    assets: &'a vendor::AprAssets,
) -> Result<Option<&'a str>, String> {
    let Some(blob) = apr_blob else {
        return Ok(None);
    };
    let stem = blob.strip_suffix(".apr").unwrap_or(blob);
    require_apr_sha(stem, &assets.hashes)
        .map(Some)
        .map_err(|_| format!("{slug}: missing .apr sha256 for '{blob}'"))
}

fn emit_models_and_sims(
    c: &content::Content,
    boots: &page::BootScripts,
    apr_hashes: &BTreeMap<String, String>,
    game_apr_assets: &vendor::AprAssets,
    files: &mut BTreeMap<String, Vec<u8>>,
) -> Result<(), String> {
    let apr_sizes: BTreeMap<String, usize> = apr_hashes
        .keys()
        .map(|slug| {
            let len = files.get(&format!("apr/{slug}.apr")).map_or(0, Vec::len);
            (slug.clone(), len)
        })
        .collect();
    files.insert(
        "models/index.html".into(),
        html::render_doc(&models_page::models_index_page(c, &apr_sizes)).into_bytes(),
    );
    let apr_rt_boot = boots.require("apr_rt")?;
    let mp4_boot = boots.require("mp4-export")?;
    for m in &c.models {
        insert_poster(
            files,
            &format!("posters/models/{}", m.slug),
            poster::model_poster(m, &c.tokens),
            &c.tokens.bg_ground,
        )?;
        let apr_sha = require_apr_sha(&m.slug, apr_hashes)?;
        files.insert(
            format!("models/{}/index.html", m.slug),
            html::render_doc(&models_page::model_detail_page(
                c,
                m,
                apr_sha,
                &apr_sizes,
                apr_rt_boot,
                mp4_boot,
            ))
            .into_bytes(),
        );
    }
    files.insert(
        "simulations/index.html".into(),
        html::render_doc(&page::simulations_index_page(c)).into_bytes(),
    );
    for s in &c.simulations {
        insert_poster(
            files,
            &format!("posters/simulations/{}", s.slug),
            poster::sim_poster(s, &c.tokens),
            &c.tokens.bg_ground,
        )?;
        let apr_sha = resolve_apr_sha(s.apr_blob.as_deref(), &s.slug, game_apr_assets)?;
        files.insert(
            format!("simulations/{}/index.html", s.slug),
            html::render_doc(&page::simulation_detail_page(c, s, boots, apr_sha)).into_bytes(),
        );
    }
    Ok(())
}

fn emit_solutions_sheets_math(
    c: &content::Content,
    boots: &page::BootScripts,
    files: &mut BTreeMap<String, Vec<u8>>,
) -> Result<(), String> {
    let bashrs_boot = boots.get("bashrs").unwrap_or("");
    files.insert(
        "solutions/index.html".into(),
        html::render_doc(&page::solutions_index_page(c)).into_bytes(),
    );
    for sol in &c.solutions {
        let sha = feed::solution_receipt_sha256(sol);
        insert_poster(
            files,
            &format!("posters/solutions/{}", sol.slug),
            poster::solution_poster(sol, &sha, &c.tokens),
            &c.tokens.bg_ground,
        )?;
        files.insert(
            format!("solutions/{}/index.html", sol.slug),
            html::render_doc(&page::solution_detail_page(c, sol, bashrs_boot)).into_bytes(),
        );
    }
    files.insert(
        "cheatsheets/index.html".into(),
        html::render_doc(&page::cheatsheets_index_page(c)).into_bytes(),
    );
    for sh in &c.cheatsheets {
        let sha = feed::cheatsheet_receipt_sha256(sh);
        insert_poster(
            files,
            &format!("posters/cheatsheets/{}", sh.slug),
            poster::cheatsheet_poster(sh, &sha, &c.tokens),
            &c.tokens.bg_ground,
        )?;
        files.insert(
            format!("cheatsheets/{}/index.html", sh.slug),
            html::render_doc(&page::cheatsheet_detail_page(c, sh)).into_bytes(),
        );
    }
    files.insert(
        "math/index.html".into(),
        html::render_doc(&page::math_index_page(c)).into_bytes(),
    );
    let mp4_boot = boots.require("mp4-export")?;
    for m in &c.math {
        insert_poster(
            files,
            &format!("posters/math/{}", m.slug),
            poster::math_poster(m, &c.tokens),
            &c.tokens.bg_ground,
        )?;
        let boot = boots.require(&m.bundle)?;
        files.insert(
            format!("math/{}/index.html", m.slug),
            html::render_doc(&page::math_detail_page(c, m, boot, mp4_boot)).into_bytes(),
        );
    }
    Ok(())
}

fn emit_terminals(
    c: &content::Content,
    boots: &page::BootScripts,
    files: &mut BTreeMap<String, Vec<u8>>,
) -> Result<(), String> {
    files.insert(
        "terminals/index.html".into(),
        html::render_doc(&page::terminals_index_page(c)).into_bytes(),
    );
    let termsim_boot = boots.require("termsim")?;
    let mp4_boot = boots.require("mp4-export")?;
    for term in &c.terminals {
        insert_poster(
            files,
            &format!("posters/terminals/{}", term.slug),
            poster::terminal_poster(term, &c.tokens),
            &c.tokens.bg_ground,
        )?;
        files.insert(
            format!("terminals/{}/tape.termtape", term.slug),
            termtape::encode_terminal_tape(term),
        );
        files.insert(
            format!("terminals/{}/index.html", term.slug),
            html::render_doc(&page::terminal_detail_page(c, term, termsim_boot, mp4_boot))
                .into_bytes(),
        );
    }
    Ok(())
}

fn emit_notebooks(
    c: &content::Content,
    boots: &page::BootScripts,
    wasm_shas: &BTreeMap<String, String>,
    files: &mut BTreeMap<String, Vec<u8>>,
) -> Result<(), String> {
    files.insert(
        "notebooks/index.html".into(),
        html::render_doc(&notebooks_page::notebooks_index_page(c)).into_bytes(),
    );
    let mp4_boot = boots.require("mp4-export")?;
    for n in &c.notebooks {
        insert_poster(
            files,
            &format!("posters/notebooks/{}", n.slug),
            poster::notebook_poster(n, &c.tokens),
            &c.tokens.bg_ground,
        )?;
        let boot = boots.require(&n.bundle)?;
        let wasm_sha = wasm_shas
            .get(&n.bundle)
            .map(String::as_str)
            .unwrap_or_default();
        files.insert(
            format!("notebooks/{}/index.html", n.slug),
            html::render_doc(&notebooks_page::notebook_detail_page(
                c, n, boot, mp4_boot, wasm_sha,
            ))
            .into_bytes(),
        );
    }
    Ok(())
}

/// Build the complete deterministic `interactive.paiml.com` output into `out_dir`,
/// stamped with the real commit and committer time the build is made at.
pub fn build(site_dir: &Path, out_dir: &Path, stamp: &stamp::BuildStamp) -> Result<(), String> {
    let c = content::load(&site_dir.join("content"))?;
    let apr_assets = vendor::load_apr_assets(site_dir)?;
    let game_apr_assets = vendor::load_game_apr_assets(site_dir)?;
    let active = vendor::active_packs(&c, &apr_assets.hashes);
    vendor::check_vendor_packs(site_dir, &active)?;

    let logo_src = site_dir.join("assets/img/paiml-logo.svg");
    let logo_bytes = check_io(&logo_src, fs::read(&logo_src))?;

    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut boots_map: BTreeMap<String, String> = BTreeMap::new();
    let mut wasm_shas: BTreeMap<String, String> = BTreeMap::new();
    let mut pack_meta: BTreeMap<String, sim_index::PackAssetMeta> = BTreeMap::new();
    for pack in &active {
        let bundle = vendor::load_pack(site_dir, pack)?;
        files.extend(bundle.files);
        pack_meta.insert(
            pack.clone(),
            sim_index::PackAssetMeta {
                boot: bundle.boot.clone(),
                web: bundle.web,
                wasm_file: bundle.wasm_file,
                wasm_sha256: bundle.wasm_sha256.clone(),
                repo_commit: bundle.repo_commit,
            },
        );
        boots_map.insert(pack.clone(), bundle.boot);
        wasm_shas.insert(pack.clone(), bundle.wasm_sha256);
    }
    let boots = page::BootScripts::new(boots_map);
    files.insert(
        ".active-bundles".into(),
        vendor::render_active_bundles(&active).into_bytes(),
    );
    files.extend(apr_assets.files);
    files.extend(game_apr_assets.files.clone());
    files.insert("img/paiml-logo.svg".into(), logo_bytes);
    files.insert("site.css".into(), style::render_css(&c.tokens).into_bytes());
    files.insert(
        "favicon.svg".into(),
        poster::favicon(&c.tokens).into_bytes(),
    );
    files.insert(
        "posters/site-og.png".into(),
        poster::rasterize_svg_to_og_png(&poster::site_og_svg(&c), &c.tokens.bg_ground)?,
    );
    files.insert("sitemap.xml".into(), page::sitemap_xml(&c).into_bytes());
    files.insert("robots.txt".into(), page::robots_txt(&c).into_bytes());
    files.insert(
        "marketing-feed.json".into(),
        feed::render_marketing_feed(&c).into_bytes(),
    );
    files.insert(
        "api/v1/catalog.json".into(),
        feed::render_api_catalog(&c).into_bytes(),
    );
    files.insert(
        "api/v1/surfaces.json".into(),
        feed::render_api_surfaces(&c).into_bytes(),
    );
    files.insert(
        "api/v1/build.json".into(),
        build_json::render(Some(stamp)).into_bytes(),
    );

    files.insert(
        "index.html".into(),
        html::render_doc(&page::home_page(&c)).into_bytes(),
    );
    files.insert(
        "404.html".into(),
        html::render_doc(&page::not_found_page(&c)).into_bytes(),
    );
    emit_models_and_sims(&c, &boots, &apr_assets.hashes, &game_apr_assets, &mut files)?;
    let fp_locks = sim_index::load_fingerprint_locks(&site_dir.join("content"))?;
    let ledger = sim_index::load_published_ledger(&site_dir.join("content"))?;
    let inputs = sim_index::SimIndexInputs {
        packs: &pack_meta,
        locks: &fp_locks,
        ledger: &ledger,
        stamp,
    };
    files.insert(
        "api/v1/sim-index.json".into(),
        sim_index::render_sim_index(&c, &inputs, &files)?.into_bytes(),
    );
    emit_solutions_sheets_math(&c, &boots, &mut files)?;

    files.insert(
        "games/index.html".into(),
        html::render_doc(&page::games_index_page(&c)).into_bytes(),
    );
    for g in &c.games {
        insert_poster(
            &mut files,
            &format!("posters/games/{}", g.slug),
            poster::game_poster(g, &c.tokens),
            &c.tokens.bg_ground,
        )?;
        let apr_sha = resolve_apr_sha(g.apr_blob.as_deref(), &g.slug, &game_apr_assets)?;
        files.insert(
            format!("games/{}/index.html", g.slug),
            html::render_doc(&page::game_detail_page(&c, g, &boots, apr_sha)).into_bytes(),
        );
    }
    let gamestudio_boot = boots.require("gamestudio")?;
    let mp4_boot = boots.require("mp4-export")?;
    insert_poster(
        &mut files,
        "posters/games/studio",
        poster::studio_poster(&c.game_studio, &c.tokens),
        &c.tokens.bg_ground,
    )?;
    files.insert(
        "games/studio/index.html".into(),
        html::render_doc(&page::studio_page(
            &c,
            &game_apr_assets,
            gamestudio_boot,
            mp4_boot,
        ))
        .into_bytes(),
    );
    emit_terminals(&c, &boots, &mut files)?;

    let maps_boot = boots.require("maps")?;
    files.insert(
        "maps/index.html".into(),
        html::render_doc(&page::maps_index_page(&c)).into_bytes(),
    );
    insert_poster(
        &mut files,
        "posters/maps/us-economic-atlas",
        poster::maps_atlas_poster(&c.maps_atlas, &c.tokens),
        &c.tokens.bg_ground,
    )?;
    files.insert(
        "maps/us-economic-atlas/index.html".into(),
        html::render_doc(&page::maps_atlas_page(&c, maps_boot, mp4_boot)).into_bytes(),
    );

    files.insert(
        "finance/index.html".into(),
        html::render_doc(&page::finance_index_page(&c)).into_bytes(),
    );
    for f in &c.finance {
        insert_poster(
            &mut files,
            &format!("posters/finance/{}", f.slug),
            poster::finance_poster(f, &c.tokens),
            &c.tokens.bg_ground,
        )?;
        let boot = boots.require(&f.bundle)?;
        files.insert(
            format!("finance/{}/index.html", f.slug),
            html::render_doc(&page::finance_detail_page(&c, f, boot, mp4_boot)).into_bytes(),
        );
    }
    emit_notebooks(&c, &boots, &wasm_shas, &mut files)?;

    let redirect_rows = redirects::load(&site_dir.join("content"))?;
    redirects::place(&mut files, &redirect_rows, &c.site.origin)?;

    if out_dir.exists() {
        check_io(out_dir, fs::remove_dir_all(out_dir))?;
    }
    for (rel, bytes) in &files {
        write_file(out_dir, rel, bytes)?;
    }
    Ok(())
}

/// Write ready-to-approve Markdown drafts into `<queue_dir>/<YYYY-MM-DD>/<slug>.md`.
pub fn build_marketing_queue(
    site_dir: &Path,
    queue_dir: &Path,
    date: &str,
) -> Result<usize, String> {
    let c = content::load(&site_dir.join("content"))?;
    let feed_json = feed::render_marketing_feed(&c);
    let drafts = feed::render_marketing_drafts(&feed_json, date)?;
    let day_dir = queue_dir.join(date);
    if day_dir.exists() {
        check_io(&day_dir, fs::remove_dir_all(&day_dir))?;
    }
    for (rel, md) in &drafts {
        write_file(queue_dir, rel, md.as_bytes())?;
    }
    Ok(drafts.len())
}

/// Write 1 deterministically rotated daily draft into `<queue_dir>/<YYYY-MM-DD>/<slug>.md`.
pub fn build_daily_marketing_pick(
    site_dir: &Path,
    queue_dir: &Path,
    date: &str,
) -> Result<String, String> {
    let c = content::load(&site_dir.join("content"))?;
    let feed_json = feed::render_marketing_feed(&c);
    let (rel, md) = feed::pick_daily_marketing_draft(&feed_json, date)?;
    let day_dir = queue_dir.join(date);
    if day_dir.exists() {
        check_io(&day_dir, fs::remove_dir_all(&day_dir))?;
    }
    write_file(queue_dir, &rel, md.as_bytes())?;
    Ok(rel)
}

const CHEATSHEET_TOOLS: &[(&str, &str)] = &[
    ("claude-code-recap", "bashrs"),
    ("bashrs-pmat-workflow", "bashrs"),
    ("claude-code", "pmat"),
    ("depyler-python-to-rust", "depyler"),
    ("xpile-polyglot-transpile", "xpile"),
    ("forjar-iac-converge", "forjar"),
];

fn cheatsheet_tool(slug: &str) -> &'static str {
    CHEATSHEET_TOOLS
        .iter()
        .find_map(|&(s, t)| (s == slug).then_some(t))
        .unwrap_or("pv")
}

fn write_verify_pair(
    work_dir: &Path,
    meta: (&str, &str, &str, &str),
    files: (&str, &str),
    tsv: &mut String,
) -> Result<(), String> {
    let (kind, slug, tool, sha) = meta;
    let (code, contract) = files;
    write_file(work_dir, &format!("{slug}.code"), code.as_bytes())?;
    write_file(work_dir, &format!("{slug}.contract"), contract.as_bytes())?;
    tsv.push_str(&format!("{kind}\t{slug}\t{tool}\t{sha}\n"));
    Ok(())
}

/// Export materialized code/contract files + `manifest.tsv` for `scripts/verify-solutions.sh`.
pub fn export_verify_artifacts(site_dir: &Path, work_dir: &Path) -> Result<usize, String> {
    let c = content::load_catalog(&site_dir.join("content"))?;
    if work_dir.exists() {
        check_io(work_dir, fs::remove_dir_all(work_dir))?;
    }
    let mut tsv = String::new();
    for s in &c.solutions {
        let sha = feed::solution_receipt_sha256(s);
        let tool = if s.tool == "aprender-contracts" {
            "pv"
        } else {
            s.tool.as_str()
        };
        let meta = ("solution", s.slug.as_str(), tool, sha.as_str());
        write_verify_pair(work_dir, meta, (&s.source_code, &s.contract_yaml), &mut tsv)?;
    }
    for sh in &c.cheatsheets {
        let sha = feed::cheatsheet_receipt_sha256(sh);
        let tool = cheatsheet_tool(&sh.slug);
        let meta = ("cheatsheet", sh.slug.as_str(), tool, sha.as_str());
        let files = (sh.verified_code.as_str(), sh.contract_toml.as_str());
        write_verify_pair(work_dir, meta, files, &mut tsv)?;
    }
    for m in &c.math {
        let sha = feed::math_receipt_sha256(m);
        let meta = ("math", m.slug.as_str(), "pv", sha.as_str());
        let files = (m.invariant_code.as_str(), m.contract_yaml.as_str());
        write_verify_pair(work_dir, meta, files, &mut tsv)?;
    }
    write_file(work_dir, "manifest.tsv", tsv.as_bytes())?;
    Ok(c.solutions.len() + c.cheatsheets.len() + c.math.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_complete_deterministic_site() {
        let site = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let out_a = std::env::temp_dir().join(format!("ipaiml-build-a-{}", std::process::id()));
        let out_b = std::env::temp_dir().join(format!("ipaiml-build-b-{}", std::process::id()));
        let stamp = stamp::BuildStamp::from_git(&site).expect("tests run inside a git checkout");
        build(&site, &out_a, &stamp).expect("first build succeeds");
        build(&site, &out_a, &stamp).expect("rebuild overwrites cleanly");
        build(&site, &out_b, &stamp).expect("second build succeeds");

        assert_eq!(
            fs::read(out_a.join("index.html")).unwrap(),
            fs::read(out_b.join("index.html")).unwrap()
        );
        assert_eq!(
            fs::read(out_a.join("sitemap.xml")).unwrap(),
            fs::read(out_b.join("sitemap.xml")).unwrap()
        );
        assert!(out_a.join("img/paiml-logo.svg").exists());
        assert!(out_a.join("models/ols-regression/index.html").exists());
        assert!(out_a
            .join("simulations/earth-sun-kepler/index.html")
            .exists());
        assert!(out_a.join("simulations/mm1-queue/index.html").exists());
        assert!(out_a
            .join("solutions/bashrs-strict-ci-gate/index.html")
            .exists());
        assert!(out_a.join("marketing-feed.json").exists());
        assert!(out_a.join("api/v1/catalog.json").exists());
        assert!(out_a.join("api/v1/surfaces.json").exists());
        assert!(out_a.join("api/v1/sim-index.json").exists());
        let build_raw = fs::read_to_string(out_a.join("api/v1/build.json")).unwrap();
        let build_v: serde_json::Value = serde_json::from_str(&build_raw).unwrap();
        assert_eq!(build_v["commit"], stamp.commit());
        assert_eq!(build_v["commit_time"], stamp.time());
        assert_eq!(build_v.as_object().unwrap().len(), 2);
        assert_eq!(
            fs::read(out_a.join("api/v1/build.json")).unwrap(),
            fs::read(out_b.join("api/v1/build.json")).unwrap()
        );
        assert_eq!(
            fs::read(out_a.join("api/v1/catalog.json")).unwrap(),
            fs::read(out_b.join("api/v1/catalog.json")).unwrap()
        );
        assert_eq!(
            fs::read(out_a.join("api/v1/surfaces.json")).unwrap(),
            fs::read(out_b.join("api/v1/surfaces.json")).unwrap()
        );
        assert_eq!(
            fs::read(out_a.join("api/v1/sim-index.json")).unwrap(),
            fs::read(out_b.join("api/v1/sim-index.json")).unwrap()
        );
        assert!(out_a.join("cheatsheets/claude-code/index.html").exists());
        let qdir = std::env::temp_dir().join(format!("ipaiml-queue-{}", std::process::id()));
        assert!(out_a
            .join("simulations/agentic-coding-3d/index.html")
            .exists());
        assert!(out_a
            .join("simulations/aws-load-balancer-3d/index.html")
            .exists());
        assert!(out_a
            .join("simulations/glass-kernel-os/index.html")
            .exists());
        assert!(out_a
            .join("simulations/k8s-living-rack/index.html")
            .exists());
        assert!(out_a
            .join("simulations/llm-gpu-theater/index.html")
            .exists());
        assert!(out_a
            .join("simulations/nuclear-reactor/index.html")
            .exists());
        assert!(out_a
            .join("simulations/dna-sequence-alignment/index.html")
            .exists());
        assert!(out_a
            .join("simulations/rocket-ascent-3d/index.html")
            .exists());
        assert!(out_a
            .join("simulations/ligand-docking-3d/index.html")
            .exists());
        assert!(out_a
            .join("simulations/krebs-cycle-flux/index.html")
            .exists());
        assert!(out_a.join("simulations/verlet-fur-2d/index.html").exists());
        assert!(out_a
            .join("simulations/bouncing-ball-3d/index.html")
            .exists());
        assert!(out_a.join("math/aperiodic-monotile/index.html").exists());
        assert!(out_a.join("math/e8-sphere-packing/index.html").exists());
        assert!(out_a.join("math/alphatensor-4x4/index.html").exists());
        assert!(out_a.join("math/diffusion-sde-ot/index.html").exists());
        assert!(out_a.join("games/index.html").exists());
        assert!(out_a.join("games/pong/index.html").exists());
        assert!(out_a.join("posters/games/pong.svg").exists());
        assert!(out_a.join("games/battlezone-3d/index.html").exists());
        assert!(out_a.join("games/tempest-3d/index.html").exists());
        assert!(out_a.join("games/star-raiders-3d/index.html").exists());
        assert!(out_a.join("games/dracula-boss-3d/index.html").exists());
        assert!(out_a.join("posters/games/dracula-boss-3d.svg").exists());
        assert!(out_a.join("apr/ols-regression.apr").exists());
        assert!(out_a.join("apr/SHA256SUMS").exists());
        assert!(out_a.join("games-apr/game-hunter.apr").exists());
        assert!(out_a.join("games-apr/pac-maze-ghost.apr").exists());
        assert!(out_a.join("games-apr/cartpole-policy.apr").exists());
        assert!(out_a.join("games-apr/SHA256SUMS").exists());
        let loaded_for_apr = content::load(&site.join("content")).unwrap();
        let game_aprs = vendor::load_game_apr_assets(&site).unwrap();
        let mut missing_apr_game = loaded_for_apr.games[0].clone();
        missing_apr_game.apr_blob = Some("nonexistent.apr".into());
        assert!(resolve_apr_sha(
            missing_apr_game.apr_blob.as_deref(),
            &missing_apr_game.slug,
            &game_aprs
        )
        .is_err());
        assert!(out_a.join(".active-bundles").exists());
        assert_eq!(
            fs::read(out_a.join(".active-bundles")).unwrap(),
            fs::read(out_b.join(".active-bundles")).unwrap()
        );
        assert!(out_a.join("posters/games/studio.svg").exists());
        assert!(out_a.join("games/studio/index.html").exists());
        assert!(out_a.join("terminals/index.html").exists());
        assert!(out_a.join("terminals/apr-sim-verify/index.html").exists());
        assert!(out_a
            .join("terminals/apr-sim-verify/tape.termtape")
            .exists());
        assert!(out_a.join("posters/terminals/apr-sim-verify.svg").exists());
        assert!(out_a.join("maps/index.html").exists());
        assert!(out_a.join("posters/maps/us-economic-atlas.svg").exists());
        assert!(out_a.join("maps/us-economic-atlas/index.html").exists());
        assert!(out_a.join("finance/index.html").exists());
        assert!(out_a.join("notebooks/index.html").exists());
        assert!(out_a
            .join("notebooks/anscombe-simpson-paradox/index.html")
            .exists());
        assert!(out_a
            .join("notebooks/bls-cpi-seasonal-decomposition/index.html")
            .exists());
        assert!(out_a
            .join("finance/income-inequality-gini/index.html")
            .exists());
        assert!(out_a.join("finance/inflation-cpi-u/index.html").exists());
        assert!(out_a
            .join("finance/stock-market-history-shiller/index.html")
            .exists());
        assert!(out_a
            .join("finance/stock-market-valuations-cape/index.html")
            .exists());
        assert!(out_a
            .join("posters/finance/income-inequality-gini.svg")
            .exists());
        assert!(out_a.join("posters/site-og.png").exists());
        assert_eq!(
            fs::read(out_a.join("posters/site-og.png")).unwrap(),
            fs::read(out_b.join("posters/site-og.png")).unwrap()
        );
        assert!(out_a.join("posters/games/pong.png").exists());
        assert!(out_a
            .join("posters/notebooks/anscombe-simpson-paradox.png")
            .exists());
        let count = build_marketing_queue(&site, &qdir, "2026-12-06").expect("queue builds");
        let loaded = content::load(&site.join("content")).unwrap();
        let expected_items = loaded.product_count();
        assert_eq!(count, expected_items);
        assert!(qdir.join("2026-12-06/claude-code.md").exists());
        fs::write(qdir.join("2026-12-06/stale.md"), b"stale").unwrap();
        build_marketing_queue(&site, &qdir, "2026-12-06").expect("queue rebuild cleans stale");
        assert!(!qdir.join("2026-12-06/stale.md").exists());
        let picked = build_daily_marketing_pick(&site, &qdir, "2026-12-06").expect("pick");
        assert!(qdir.join(&picked).exists());
        let picked_next = build_daily_marketing_pick(&site, &qdir, "2026-12-07").expect("pick 2");
        assert!(qdir.join(&picked_next).exists());
        let vdir = std::env::temp_dir().join(format!("ipaiml-vexp-{}", std::process::id()));
        let expected_verify = loaded.solutions.len() + loaded.cheatsheets.len() + loaded.math.len();
        assert!(expected_verify >= 40);
        assert_eq!(
            export_verify_artifacts(&site, &vdir).expect("export 1"),
            expected_verify
        );
        assert_eq!(
            export_verify_artifacts(&site, &vdir).expect("export 2"),
            expected_verify
        );
        assert!(vdir.join("manifest.tsv").exists());
        let _ = fs::remove_dir_all(&vdir);
        let _ = fs::remove_dir_all(&qdir);
        assert!(check_io::<()>(Path::new("x"), Err(std::io::Error::other("io"))).is_err());

        let _ = fs::remove_dir_all(&out_a);
        let _ = fs::remove_dir_all(&out_b);
    }
}
