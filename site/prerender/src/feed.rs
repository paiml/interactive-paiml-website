//! Machine-readable Content Marketing Bot Feed (`marketing-feed.json`).

use crate::content::{Content, ModelEntry, SimulationEntry, SolutionEntry};
use crate::html::url_encode;
use serde::Serialize;
use sha2::{Digest, Sha256};

const SHARE_TAGLINE: &str = "via interactive.paiml.com | aprender | paiml.com";

#[derive(Serialize)]
struct CtaLinks {
    aprender: &'static str,
    newsletter: &'static str,
    courses: &'static str,
    noahgift: &'static str,
    interactive: &'static str,
    paiml: &'static str,
}

#[derive(Serialize)]
struct FeedItem {
    kind: &'static str,
    id: String,
    slug: String,
    title: String,
    summary: String,
    url: String,
    poster_url: String,
    contract: String,
    receipt_sha256: String,
    share_x_url: String,
    share_linkedin_url: String,
    cta_links: CtaLinks,
}

#[derive(Serialize)]
struct MarketingFeed {
    schema_version: &'static str,
    generated_by: &'static str,
    items: Vec<FeedItem>,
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
        aprender: "https://github.com/paiml/aprender",
        newsletter: "https://noahgift.com/#newsletter",
        courses: "https://noahgift.com/courses/",
        noahgift: "https://noahgift.com/",
        interactive: "https://interactive.paiml.com/",
        paiml: "https://paiml.com/",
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

fn model_item(origin: &str, m: &ModelEntry) -> FeedItem {
    let url = format!("{origin}models/{}/", m.slug);
    let (share_x_url, share_linkedin_url) = share_urls(&m.title, &url);
    FeedItem {
        kind: "model",
        id: m.model_id.clone(),
        slug: m.slug.clone(),
        title: m.title.clone(),
        summary: m.summary.clone(),
        poster_url: format!("{origin}posters/models/{}.svg", m.slug),
        url,
        contract: m.contract.clone(),
        receipt_sha256: sha256_hex(&[&m.model_id, &m.format, &m.cli_run, &m.contract]),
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
        kind: "simulation",
        id: s.experiment_id.clone(),
        slug: s.slug.clone(),
        title: s.title.clone(),
        summary: s.summary.clone(),
        poster_url: format!("{origin}posters/simulations/{}.svg", s.slug),
        url,
        contract: s.contract.clone(),
        receipt_sha256: sha256_hex(&[&s.experiment_id, &s.emc_ref, &seed, &s.contract]),
        share_x_url,
        share_linkedin_url,
        cta_links: ctas(),
    }
}

fn solution_item(origin: &str, s: &SolutionEntry) -> FeedItem {
    let url = format!("{origin}solutions/{}/", s.slug);
    let (share_x_url, share_linkedin_url) = share_urls(&s.title, &url);
    FeedItem {
        kind: "solution",
        id: s.solution_id.clone(),
        slug: s.slug.clone(),
        title: s.title.clone(),
        summary: s.summary.clone(),
        poster_url: format!("{origin}posters/solutions/{}.svg", s.slug),
        url,
        contract: s.contract_yaml.clone(),
        receipt_sha256: solution_receipt_sha256(s),
        share_x_url,
        share_linkedin_url,
        cta_links: ctas(),
    }
}

/// Emit deterministic `marketing-feed.json` covering all canonical items.
pub fn render_marketing_feed(c: &Content) -> String {
    let origin = &c.site.origin;
    let mut items = Vec::with_capacity(c.models.len() + c.simulations.len() + c.solutions.len());
    for m in &c.models {
        items.push(model_item(origin, m));
    }
    for s in &c.simulations {
        items.push(sim_item(origin, s));
    }
    for sol in &c.solutions {
        items.push(solution_item(origin, sol));
    }
    let feed = MarketingFeed {
        schema_version: "1.0",
        generated_by: "site-prerender",
        items,
    };
    let mut json = serde_json::to_string_pretty(&feed).expect("feed serializes");
    json.push('\n');
    json
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::load;
    use std::path::Path;

    #[test]
    fn emits_deterministic_129_item_feed() {
        let content_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../content");
        let c = load(&content_dir).expect("loads");
        let a = render_marketing_feed(&c);
        let b = render_marketing_feed(&c);
        assert_eq!(a, b);
        let v: serde_json::Value = serde_json::from_str(&a).expect("valid json");
        assert_eq!(v["schema_version"], "1.0");
        assert_eq!(v["items"].as_array().unwrap().len(), 129);
    }
}
