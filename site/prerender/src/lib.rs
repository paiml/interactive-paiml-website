//! Pure-Rust deterministic site builder for interactive.paiml.com.

pub mod content;
pub mod feed;
pub mod html;
pub mod page;
pub mod poster;
pub mod style;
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

/// Build the complete deterministic `interactive.paiml.com` output into `out_dir`.
pub fn build(site_dir: &Path, out_dir: &Path) -> Result<(), String> {
    let c = content::load(&site_dir.join("content"))?;
    let sim_bundle = vendor::load(site_dir, &vendor::SIM)?;
    let demos_bundle = vendor::load(site_dir, &vendor::DEMOS)?;
    let agents_bundle = vendor::load(site_dir, &vendor::AGENTS)?;
    let cloud_bundle = vendor::load(site_dir, &vendor::CLOUD)?;
    let apr_rt_bundle = vendor::load(site_dir, &vendor::APR_RT)?;
    let bashrs_bundle = vendor::load(site_dir, &vendor::BASHRS)?;
    let math_bundle = vendor::load(site_dir, &vendor::MATH)?;
    let math2_bundle = vendor::load(site_dir, &vendor::MATH2)?;
    let energy_bundle = vendor::load(site_dir, &vendor::ENERGY)?;
    let bio_bundle = vendor::load(site_dir, &vendor::BIO)?;
    let aero_bundle = vendor::load(site_dir, &vendor::AERO)?;
    let tierb_bundle = vendor::load(site_dir, &vendor::TIERB)?;
    let chaos_bundle = vendor::load(site_dir, &vendor::CHAOS)?;
    let quant_bundle = vendor::load(site_dir, &vendor::QUANT)?;
    let opt_bundle = vendor::load(site_dir, &vendor::OPT)?;
    let labs_bundle = vendor::load(site_dir, &vendor::LABS)?;
    let games2d_bundle = vendor::load(site_dir, &vendor::GAMES2D)?;
    let games3d_bundle = vendor::load(site_dir, &vendor::GAMES3D)?;
    let dracula3d_bundle = vendor::load(site_dir, &vendor::DRACULA3D)?;
    let gamestudio_bundle = vendor::load(site_dir, &vendor::GAMESTUDIO)?;
    let apr_assets = vendor::load_apr_assets(site_dir)?;
    let game_apr_assets = vendor::load_game_apr_assets(site_dir)?;

    let boots = page::BootScripts {
        sim: sim_bundle.boot,
        demos: demos_bundle.boot,
        agents: agents_bundle.boot,
        cloud: cloud_bundle.boot,
        apr_rt: apr_rt_bundle.boot,
        bashrs: bashrs_bundle.boot,
        math: math_bundle.boot,
        math2: math2_bundle.boot,
        energy: energy_bundle.boot,
        bio: bio_bundle.boot,
        aero: aero_bundle.boot,
        tierb: tierb_bundle.boot,
        chaos: chaos_bundle.boot,
        quant: quant_bundle.boot,
        opt: opt_bundle.boot,
        labs: labs_bundle.boot,
        games2d: games2d_bundle.boot,
        games3d: games3d_bundle.boot,
        dracula3d: dracula3d_bundle.boot,
        gamestudio: gamestudio_bundle.boot,
    };

    let logo_src = site_dir.join("assets/img/paiml-logo.svg");
    let logo_bytes = check_io(&logo_src, fs::read(&logo_src))?;

    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    files.extend(sim_bundle.files);
    files.extend(demos_bundle.files);
    files.extend(agents_bundle.files);
    files.extend(cloud_bundle.files);
    files.extend(apr_rt_bundle.files);
    files.extend(bashrs_bundle.files);
    files.extend(math_bundle.files);
    files.extend(math2_bundle.files);
    files.extend(energy_bundle.files);
    files.extend(bio_bundle.files);
    files.extend(aero_bundle.files);
    files.extend(tierb_bundle.files);
    files.extend(chaos_bundle.files);
    files.extend(quant_bundle.files);
    files.extend(opt_bundle.files);
    files.extend(labs_bundle.files);
    files.extend(games2d_bundle.files);
    files.extend(games3d_bundle.files);
    files.extend(dracula3d_bundle.files);
    files.extend(gamestudio_bundle.files);
    files.extend(apr_assets.files);
    files.extend(game_apr_assets.files.clone());
    files.insert("img/paiml-logo.svg".into(), logo_bytes);
    files.insert("site.css".into(), style::render_css(&c.tokens).into_bytes());
    files.insert(
        "favicon.svg".into(),
        poster::favicon(&c.tokens).into_bytes(),
    );
    files.insert("sitemap.xml".into(), page::sitemap_xml(&c).into_bytes());
    files.insert("robots.txt".into(), page::robots_txt(&c).into_bytes());
    files.insert(
        "marketing-feed.json".into(),
        feed::render_marketing_feed(&c).into_bytes(),
    );

    files.insert(
        "index.html".into(),
        html::render_doc(&page::home_page(&c)).into_bytes(),
    );
    files.insert(
        "404.html".into(),
        html::render_doc(&page::not_found_page(&c)).into_bytes(),
    );
    files.insert(
        "models/index.html".into(),
        html::render_doc(&page::models_index_page(&c)).into_bytes(),
    );
    for m in &c.models {
        files.insert(
            format!("posters/models/{}.svg", m.slug),
            poster::model_poster(m, &c.tokens).into_bytes(),
        );
        let apr_sha = apr_assets.hashes.get(&m.slug).map(String::as_str);
        files.insert(
            format!("models/{}/index.html", m.slug),
            html::render_doc(&page::model_detail_page(&c, m, apr_sha, &boots.apr_rt)).into_bytes(),
        );
    }

    files.insert(
        "simulations/index.html".into(),
        html::render_doc(&page::simulations_index_page(&c)).into_bytes(),
    );
    for s in &c.simulations {
        files.insert(
            format!("posters/simulations/{}.svg", s.slug),
            poster::sim_poster(s, &c.tokens).into_bytes(),
        );
        files.insert(
            format!("simulations/{}/index.html", s.slug),
            html::render_doc(&page::simulation_detail_page(&c, s, &boots)).into_bytes(),
        );
    }

    files.insert(
        "solutions/index.html".into(),
        html::render_doc(&page::solutions_index_page(&c)).into_bytes(),
    );
    for sol in &c.solutions {
        let sha = feed::solution_receipt_sha256(sol);
        files.insert(
            format!("posters/solutions/{}.svg", sol.slug),
            poster::solution_poster(sol, &sha, &c.tokens).into_bytes(),
        );
        files.insert(
            format!("solutions/{}/index.html", sol.slug),
            html::render_doc(&page::solution_detail_page(&c, sol, &boots.bashrs)).into_bytes(),
        );
    }

    files.insert(
        "cheatsheets/index.html".into(),
        html::render_doc(&page::cheatsheets_index_page(&c)).into_bytes(),
    );
    for sh in &c.cheatsheets {
        let sha = feed::cheatsheet_receipt_sha256(sh);
        files.insert(
            format!("posters/cheatsheets/{}.svg", sh.slug),
            poster::cheatsheet_poster(sh, &sha, &c.tokens).into_bytes(),
        );
        files.insert(
            format!("cheatsheets/{}/index.html", sh.slug),
            html::render_doc(&page::cheatsheet_detail_page(&c, sh)).into_bytes(),
        );
    }

    files.insert(
        "math/index.html".into(),
        html::render_doc(&page::math_index_page(&c)).into_bytes(),
    );
    for m in &c.math {
        files.insert(
            format!("posters/math/{}.svg", m.slug),
            poster::math_poster(m, &c.tokens).into_bytes(),
        );
        let boot = if m.bundle == "math2" {
            &boots.math2
        } else {
            &boots.math
        };
        files.insert(
            format!("math/{}/index.html", m.slug),
            html::render_doc(&page::math_detail_page(&c, m, boot)).into_bytes(),
        );
    }

    files.insert(
        "games/index.html".into(),
        html::render_doc(&page::games_index_page(&c)).into_bytes(),
    );
    for g in &c.games {
        files.insert(
            format!("posters/games/{}.svg", g.slug),
            poster::game_poster(g, &c.tokens).into_bytes(),
        );
        files.insert(
            format!("games/{}/index.html", g.slug),
            html::render_doc(&page::game_detail_page(&c, g, &boots)).into_bytes(),
        );
    }
    files.insert(
        "posters/games/studio.svg".into(),
        poster::studio_poster(&c.game_studio, &c.tokens).into_bytes(),
    );
    files.insert(
        "games/studio/index.html".into(),
        html::render_doc(&page::studio_page(&c, &game_apr_assets, &boots.gamestudio)).into_bytes(),
    );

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

fn cheatsheet_tool(slug: &str) -> &'static str {
    match slug {
        "claude-code-recap" | "bashrs-pmat-workflow" => "bashrs",
        "claude-code" => "pmat",
        "depyler-python-to-rust" => "depyler",
        "xpile-polyglot-transpile" => "xpile",
        "forjar-iac-converge" => "forjar",
        _ => "pv",
    }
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
        build(&site, &out_a).expect("first build succeeds");
        build(&site, &out_a).expect("rebuild overwrites cleanly");
        build(&site, &out_b).expect("second build succeeds");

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
        assert!(out_a.join("cheatsheets/claude-code/index.html").exists());
        let qdir = std::env::temp_dir().join(format!("ipaiml-queue-{}", std::process::id()));
        assert!(out_a
            .join("simulations/agentic-coding-3d/index.html")
            .exists());
        assert!(out_a
            .join("simulations/aws-load-balancer-3d/index.html")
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
        assert!(out_a.join("games-apr/SHA256SUMS").exists());
        assert!(out_a.join("posters/games/studio.svg").exists());
        assert!(out_a.join("games/studio/index.html").exists());
        let count = build_marketing_queue(&site, &qdir, "2026-12-06").expect("queue builds");
        let loaded = content::load(&site.join("content")).unwrap();
        assert_eq!(count, 163 + loaded.games.len() + 1);
        assert!(qdir.join("2026-12-06/claude-code.md").exists());
        fs::write(qdir.join("2026-12-06/stale.md"), b"stale").unwrap();
        build_marketing_queue(&site, &qdir, "2026-12-06").expect("queue rebuild cleans stale");
        assert!(!qdir.join("2026-12-06/stale.md").exists());
        let picked = build_daily_marketing_pick(&site, &qdir, "2026-12-06").expect("pick");
        assert!(qdir.join(&picked).exists());
        let picked_next = build_daily_marketing_pick(&site, &qdir, "2026-12-07").expect("pick 2");
        assert!(qdir.join(&picked_next).exists());
        let vdir = std::env::temp_dir().join(format!("ipaiml-vexp-{}", std::process::id()));
        assert_eq!(export_verify_artifacts(&site, &vdir).expect("export 1"), 40);
        assert_eq!(export_verify_artifacts(&site, &vdir).expect("export 2"), 40);
        assert!(vdir.join("manifest.tsv").exists());
        let _ = fs::remove_dir_all(&vdir);
        let _ = fs::remove_dir_all(&qdir);
        assert!(check_io::<()>(Path::new("x"), Err(std::io::Error::other("io"))).is_err());

        let _ = fs::remove_dir_all(&out_a);
        let _ = fs::remove_dir_all(&out_b);
    }
}
