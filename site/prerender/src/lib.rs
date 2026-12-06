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
    if let Some(parent) = dest.parent() {
        check_io(parent, fs::create_dir_all(parent))?;
    }
    check_io(&dest, fs::write(&dest, bytes))
}

/// Build the complete deterministic `interactive.paiml.com` output into `out_dir`.
pub fn build(site_dir: &Path, out_dir: &Path) -> Result<(), String> {
    let c = content::load(&site_dir.join("content"))?;
    let sim_bundle = vendor::load(site_dir, &vendor::SIM)?;
    let demos_bundle = vendor::load(site_dir, &vendor::DEMOS)?;

    let logo_src = site_dir.join("assets/img/paiml-logo.svg");
    let logo_bytes = check_io(&logo_src, fs::read(&logo_src))?;

    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    files.extend(sim_bundle.files);
    files.extend(demos_bundle.files);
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
        files.insert(
            format!("models/{}/index.html", m.slug),
            html::render_doc(&page::model_detail_page(&c, m)).into_bytes(),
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
            html::render_doc(&page::simulation_detail_page(
                &c,
                s,
                &sim_bundle.boot,
                &demos_bundle.boot,
            ))
            .into_bytes(),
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
            html::render_doc(&page::solution_detail_page(&c, sol)).into_bytes(),
        );
    }

    if out_dir.exists() {
        check_io(out_dir, fs::remove_dir_all(out_dir))?;
    }
    for (rel, bytes) in &files {
        write_file(out_dir, rel, bytes)?;
    }
    Ok(())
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
        assert!(check_io::<()>(Path::new("x"), Err(std::io::Error::other("io"))).is_err());

        let _ = fs::remove_dir_all(&out_a);
        let _ = fs::remove_dir_all(&out_b);
    }
}
