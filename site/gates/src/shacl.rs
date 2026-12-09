//! RDF graph construction and SHACL Core validation for interactive.paiml.com.

use crate::checks::Finding;
use crate::links::OutboundLinkFact;
use provable_contracts::ontology::rdf::{iri, ont, Graph, Term, RDF_TYPE};
use provable_contracts::ontology::shapes::{expand, parse_shapes_str, short, validate};
use std::fs;
use std::path::Path;

const SHAPES_YAML: &str = include_str!("../shapes.yaml");

/// Per-finance-page citation and disclaimer facts for `ont:FinancePage` SHACL validation.
pub struct FinancePageFact {
    pub citation_count: usize,
    pub vintage_date: String,
    pub license_spdx: String,
    pub mathml_count: usize,
    pub disclaimer_present: bool,
}

/// Per-notebook-page reproducibility facts for `ont:NotebookPage` SHACL validation.
pub struct NotebookPageFact {
    pub seed: u64,
    pub license_spdx: String,
    pub reference_vector: String,
    pub falsified_by: String,
    pub prose_count: usize,
    pub dataset_sha256: String,
    pub sibling_present: bool,
}

/// Per-page facts captured during static inspection.
pub struct PageFact {
    pub path: String,
    pub scripted: bool,
    pub bytes: usize,
    pub script_count: usize,
    pub forbidden_script_count: usize,
    pub inline_handler_count: usize,
    pub proven_literal_count: usize,
    pub og_complete: bool,
    pub a11y_valid: bool,
    pub share_footer_count: usize,
    pub broken_internal_links: usize,
    pub finance: Option<FinancePageFact>,
    pub notebook: Option<NotebookPageFact>,
}

/// Bundle size tier used to select the SHACL budget subclass.
#[derive(Clone, Copy)]
pub enum BundleTier {
    Standard,
    Compact,
    Games2d,
    Games3d,
    HeavySim,
    RackSim,
}

/// Per-WASM-bundle facts.
pub struct BundleFact {
    pub prefix: String,
    pub tier: BundleTier,
    pub wasm_gz_bytes: usize,
    pub total_gz_bytes: usize,
    pub clean: bool,
}

/// Per-SVG-poster facts.
pub struct PosterFact {
    pub path: String,
    pub bytes: usize,
    pub valid: bool,
}

/// Per-receipt lock verification facts.
pub struct ReceiptFact {
    pub slug: String,
    pub exit_code: u64,
    pub sha_valid: bool,
}

/// Per-`.apr` artifact verification facts.
pub struct AprFact {
    pub file: String,
    pub sha_valid: bool,
}

/// Per-simulation facts read back from the built `api/v1/sim-index.json` for `ont:SimIndexEntry`.
pub struct SimIndexFact {
    pub id: String,
    pub scenario_count: usize,
    pub concept_tag_count: usize,
    pub track_d_score: u64,
}

/// Complete built-site telemetry exported into the SHACL data graph.
pub struct SiteTelemetry {
    pub sitemap_urls: usize,
    pub feed_items: usize,
    pub robots_valid: bool,
    pub feed_deterministic: bool,
    pub pages: Vec<PageFact>,
    pub bundles: Vec<BundleFact>,
    pub posters: Vec<PosterFact>,
    pub links: Vec<OutboundLinkFact>,
    pub receipts: Vec<ReceiptFact>,
    pub aprs: Vec<AprFact>,
    pub sim_index: Vec<SimIndexFact>,
}

fn pred(name: &str) -> String {
    expand(&format!("site:{name}"))
}

fn insert_site_node(g: &mut Graph, t: &SiteTelemetry) {
    let root = iri("site", "interactive-paiml");
    g.insert(&root, RDF_TYPE, Term::iri(ont("Site")));
    g.insert(
        &root,
        pred("totalHtmlCount"),
        Term::integer(t.pages.len() as u64),
    );
    g.insert(
        &root,
        pred("sitemapUrlCount"),
        Term::integer(t.sitemap_urls as u64),
    );
    g.insert(
        &root,
        pred("feedItemCount"),
        Term::integer(t.feed_items as u64),
    );
    g.insert(
        &root,
        pred("wasmBundleCount"),
        Term::integer(t.bundles.len() as u64),
    );
    g.insert(
        &root,
        pred("posterCount"),
        Term::integer(t.posters.len() as u64),
    );
    g.insert(
        &root,
        pred("aprModelCount"),
        Term::integer(t.aprs.len() as u64),
    );
    g.insert(
        &root,
        pred("receiptCount"),
        Term::integer(t.receipts.len() as u64),
    );
    g.insert(&root, pred("robotsValid"), Term::boolean(t.robots_valid));
    g.insert(
        &root,
        pred("feedDeterministic"),
        Term::boolean(t.feed_deterministic),
    );
}

fn insert_page_nodes(g: &mut Graph, pages: &[PageFact]) {
    let root = iri("site", "interactive-paiml");
    for p in pages {
        let id = iri("page", &p.path);
        g.insert(&root, ont("hasPage"), Term::iri(id.clone()));
        g.insert(&id, RDF_TYPE, Term::iri(ont("Page")));
        let sub = if p.scripted {
            ont("ScriptedPage")
        } else {
            ont("StaticPage")
        };
        g.insert(&id, RDF_TYPE, Term::iri(sub));
        g.insert(&id, pred("pageBytes"), Term::integer(p.bytes as u64));
        g.insert(
            &id,
            pred("scriptCount"),
            Term::integer(p.script_count as u64),
        );
        g.insert(
            &id,
            pred("forbiddenScriptCount"),
            Term::integer(p.forbidden_script_count as u64),
        );
        g.insert(
            &id,
            pred("inlineHandlerCount"),
            Term::integer(p.inline_handler_count as u64),
        );
        g.insert(
            &id,
            pred("provenLiteralCount"),
            Term::integer(p.proven_literal_count as u64),
        );
        g.insert(&id, pred("ogComplete"), Term::boolean(p.og_complete));
        g.insert(&id, pred("a11yValid"), Term::boolean(p.a11y_valid));
        g.insert(
            &id,
            pred("shareFooterCount"),
            Term::integer(p.share_footer_count as u64),
        );
        g.insert(
            &id,
            pred("internalLinkBrokenCount"),
            Term::integer(p.broken_internal_links as u64),
        );
        if let Some(fin) = &p.finance {
            g.insert(&id, RDF_TYPE, Term::iri(ont("FinancePage")));
            g.insert(
                &id,
                pred("financeCitationCount"),
                Term::integer(fin.citation_count as u64),
            );
            g.insert(
                &id,
                pred("financeVintageDate"),
                Term::string(&fin.vintage_date),
            );
            g.insert(
                &id,
                pred("financeLicenseSpdx"),
                Term::string(&fin.license_spdx),
            );
            g.insert(
                &id,
                pred("financeMathmlCount"),
                Term::integer(fin.mathml_count as u64),
            );
            g.insert(
                &id,
                pred("financeDisclaimerPresent"),
                Term::boolean(fin.disclaimer_present),
            );
        }
        if let Some(nb) = &p.notebook {
            insert_notebook_page(g, &id, nb);
        }
    }
}

fn insert_notebook_page(g: &mut Graph, id: &str, nb: &NotebookPageFact) {
    g.insert(id, RDF_TYPE, Term::iri(ont("NotebookPage")));
    g.insert(id, ont("hasSeed"), Term::integer(nb.seed));
    g.insert(id, ont("licenseSPDX"), Term::string(&nb.license_spdx));
    g.insert(
        id,
        ont("hasReferenceVector"),
        Term::string(&nb.reference_vector),
    );
    g.insert(id, ont("falsifiedBy"), Term::string(&nb.falsified_by));
    g.insert(
        id,
        pred("notebookProseCount"),
        Term::integer(nb.prose_count as u64),
    );
    g.insert(
        id,
        pred("notebookDatasetSha256"),
        Term::string(&nb.dataset_sha256),
    );
    g.insert(
        id,
        pred("notebookSiblingPresent"),
        Term::boolean(nb.sibling_present),
    );
}

fn bundle_tier_class(tier: BundleTier) -> (String, bool) {
    let emit_total = matches!(tier, BundleTier::Games2d | BundleTier::Games3d);
    (ont(bundle_class_name(tier)), emit_total)
}

fn bundle_class_name(tier: BundleTier) -> &'static str {
    match tier {
        BundleTier::Compact => "CompactWasmBundle",
        BundleTier::Games2d => "Games2dBundle",
        BundleTier::Games3d => "Games3dBundle",
        _ => wide_bundle_class_name(tier),
    }
}

/// Class of a bundle that may exceed the games' size limits.
fn wide_bundle_class_name(tier: BundleTier) -> &'static str {
    match tier {
        BundleTier::HeavySim => "HeavySimBundle",
        BundleTier::RackSim => "RackSimBundle",
        _ => "StandardWasmBundle",
    }
}

fn insert_bundle_nodes(g: &mut Graph, bundles: &[BundleFact]) {
    let root = iri("site", "interactive-paiml");
    for b in bundles {
        let id = iri("wasm-bundle", &b.prefix);
        g.insert(&root, ont("hasWasmBundle"), Term::iri(id.clone()));
        g.insert(&id, RDF_TYPE, Term::iri(ont("WasmBundle")));
        let (class_iri, emit_total) = bundle_tier_class(b.tier);
        g.insert(&id, RDF_TYPE, Term::iri(class_iri));
        if emit_total {
            g.insert(
                &id,
                pred("totalGzBytes"),
                Term::integer(b.total_gz_bytes as u64),
            );
        }
        g.insert(
            &id,
            pred("wasmGzBytes"),
            Term::integer(b.wasm_gz_bytes as u64),
        );
        g.insert(&id, pred("bundleClean"), Term::boolean(b.clean));
    }
}

fn insert_poster_nodes(g: &mut Graph, posters: &[PosterFact]) {
    let root = iri("site", "interactive-paiml");
    for p in posters {
        let id = iri("poster-svg", &p.path);
        g.insert(&root, ont("hasPoster"), Term::iri(id.clone()));
        g.insert(&id, RDF_TYPE, Term::iri(ont("PosterSvg")));
        g.insert(&id, pred("posterBytes"), Term::integer(p.bytes as u64));
        g.insert(&id, pred("svgValid"), Term::boolean(p.valid));
    }
}

fn insert_sim_index_nodes(g: &mut Graph, entries: &[SimIndexFact]) {
    let root = iri("site", "interactive-paiml");
    for e in entries {
        let id = iri("sim-index", &e.id);
        g.insert(&root, ont("hasSimIndexEntry"), Term::iri(id.clone()));
        g.insert(&id, RDF_TYPE, Term::iri(ont("SimIndexEntry")));
        g.insert(
            &id,
            pred("simScenarioCount"),
            Term::integer(e.scenario_count as u64),
        );
        g.insert(
            &id,
            pred("simConceptTagCount"),
            Term::integer(e.concept_tag_count as u64),
        );
        g.insert(&id, pred("simTrackDScore"), Term::integer(e.track_d_score));
    }
}

fn insert_link_nodes(g: &mut Graph, links: &[OutboundLinkFact]) {
    let root = iri("site", "interactive-paiml");
    for (idx, l) in links.iter().enumerate() {
        let id = iri("outbound-link", &format!("{idx}-{}", l.href));
        g.insert(&root, ont("hasLink"), Term::iri(id.clone()));
        g.insert(&id, RDF_TYPE, Term::iri(ont("OutboundLink")));
        g.insert(&id, pred("linkStatus"), Term::integer(u64::from(l.status)));
        g.insert(
            &id,
            pred("linkFinalMatches"),
            Term::boolean(l.final_matches),
        );
    }
}

fn insert_receipt_and_apr_nodes(g: &mut Graph, receipts: &[ReceiptFact], aprs: &[AprFact]) {
    let root = iri("site", "interactive-paiml");
    for r in receipts {
        let id = iri("cli-receipt", &r.slug);
        g.insert(&root, ont("hasReceipt"), Term::iri(id.clone()));
        g.insert(&id, RDF_TYPE, Term::iri(ont("Receipt")));
        g.insert(&id, pred("receiptExitCode"), Term::integer(r.exit_code));
        g.insert(&id, pred("receiptShaValid"), Term::boolean(r.sha_valid));
    }
    for a in aprs {
        let id = iri("apr-model", &a.file);
        g.insert(&root, ont("hasAprModel"), Term::iri(id.clone()));
        g.insert(&id, RDF_TYPE, Term::iri(ont("AprModel")));
        g.insert(&id, pred("aprShaValid"), Term::boolean(a.sha_valid));
    }
}

/// Build the RDF graph of the built site.
pub fn build_graph(t: &SiteTelemetry) -> Graph {
    let mut g = Graph::new();
    insert_site_node(&mut g, t);
    insert_page_nodes(&mut g, &t.pages);
    insert_bundle_nodes(&mut g, &t.bundles);
    insert_poster_nodes(&mut g, &t.posters);
    insert_link_nodes(&mut g, &t.links);
    insert_receipt_and_apr_nodes(&mut g, &t.receipts, &t.aprs);
    insert_sim_index_nodes(&mut g, &t.sim_index);
    g
}

/// Judge the built site graph against `site/gates/shapes.yaml` and optionally emit N-Triples.
pub fn validate_site(t: &SiteTelemetry, nt_out: Option<&Path>) -> Result<Vec<Finding>, String> {
    let g = build_graph(t);
    if let Some(path) = nt_out {
        fs::write(path, g.to_ntriples()).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    let shapes = parse_shapes_str("site", SHAPES_YAML)?;
    let report = validate(&g, &shapes);
    let findings = report
        .results
        .into_iter()
        .map(|r| {
            Finding::new(
                "shacl",
                format!("{} ({})", short(&r.focus), r.shape),
                r.message,
            )
        })
        .collect();
    Ok(findings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shacl_flags_violations_and_emits_ntriples() {
        let bad = SiteTelemetry {
            sitemap_urls: 1,
            feed_items: 1,
            robots_valid: false,
            feed_deterministic: false,
            pages: vec![
                PageFact {
                    path: "index.html".into(),
                    scripted: false,
                    bytes: 900_000,
                    script_count: 1,
                    forbidden_script_count: 1,
                    inline_handler_count: 1,
                    proven_literal_count: 1,
                    og_complete: false,
                    a11y_valid: false,
                    share_footer_count: 2,
                    broken_internal_links: 1,
                    finance: None,
                    notebook: None,
                },
                PageFact {
                    path: "finance/bad/index.html".into(),
                    scripted: true,
                    bytes: 1_000,
                    script_count: 1,
                    forbidden_script_count: 0,
                    inline_handler_count: 0,
                    proven_literal_count: 0,
                    og_complete: true,
                    a11y_valid: true,
                    share_footer_count: 7,
                    broken_internal_links: 0,
                    finance: Some(FinancePageFact {
                        citation_count: 0,
                        vintage_date: String::new(),
                        license_spdx: String::new(),
                        mathml_count: 0,
                        disclaimer_present: false,
                    }),
                    notebook: None,
                },
                PageFact {
                    path: "notebooks/bad/index.html".into(),
                    scripted: true,
                    bytes: 1_000,
                    script_count: 1,
                    forbidden_script_count: 0,
                    inline_handler_count: 0,
                    proven_literal_count: 0,
                    og_complete: true,
                    a11y_valid: true,
                    share_footer_count: 7,
                    broken_internal_links: 0,
                    finance: None,
                    notebook: Some(NotebookPageFact {
                        seed: 0,
                        license_spdx: String::new(),
                        reference_vector: String::new(),
                        falsified_by: String::new(),
                        prose_count: 1,
                        dataset_sha256: "short".into(),
                        sibling_present: false,
                    }),
                },
            ],
            bundles: vec![
                BundleFact {
                    prefix: "math2".into(),
                    tier: BundleTier::Compact,
                    wasm_gz_bytes: 60_000,
                    total_gz_bytes: 60_000,
                    clean: false,
                },
                BundleFact {
                    prefix: "games2d".into(),
                    tier: BundleTier::Games2d,
                    wasm_gz_bytes: 70_000,
                    total_gz_bytes: 80_000,
                    clean: true,
                },
                BundleFact {
                    prefix: "games3d".into(),
                    tier: BundleTier::Games3d,
                    wasm_gz_bytes: 70_000,
                    total_gz_bytes: 80_000,
                    clean: true,
                },
                BundleFact {
                    prefix: "sim".into(),
                    tier: BundleTier::Standard,
                    wasm_gz_bytes: 1_000,
                    total_gz_bytes: 1_000,
                    clean: true,
                },
                BundleFact {
                    prefix: "webos".into(),
                    tier: BundleTier::HeavySim,
                    wasm_gz_bytes: 200_000,
                    total_gz_bytes: 205_000,
                    clean: false,
                },
            ],
            posters: vec![PosterFact {
                path: "p.svg".into(),
                bytes: 5_000,
                valid: false,
            }],
            links: vec![OutboundLinkFact {
                href: "https://example.org".into(),
                status: 404,
                final_matches: false,
            }],
            receipts: vec![ReceiptFact {
                slug: "r".into(),
                exit_code: 1,
                sha_valid: false,
            }],
            aprs: vec![AprFact {
                file: "m.apr".into(),
                sha_valid: false,
            }],
            sim_index: vec![SimIndexFact {
                id: "bad-sim".into(),
                scenario_count: 0,
                concept_tag_count: 2,
                track_d_score: 126,
            }],
        };

        let nt_path = std::env::temp_dir().join(format!("ipaiml-test-{}.nt", std::process::id()));
        let findings = validate_site(&bad, Some(&nt_path)).expect("shacl runs");
        assert!(findings.len() > 15);
        assert!(
            findings
                .iter()
                .filter(|f| f.path.contains("bad-sim"))
                .count()
                >= 3,
            "each sim-index bound is enforced: {findings:?}"
        );
        assert!(nt_path.is_file());
        assert!(validate_site(&bad, Some(Path::new("/nonexistent_ipaiml_nt_dir/out.nt"))).is_err());
        let _ = fs::remove_file(&nt_path);
    }

    fn bundle_findings(tier: BundleTier, wasm_gz_bytes: usize) -> Vec<Finding> {
        let site = SiteTelemetry {
            sitemap_urls: 0,
            feed_items: 0,
            robots_valid: true,
            feed_deterministic: true,
            pages: vec![],
            bundles: vec![BundleFact {
                prefix: "the-bundle".into(),
                tier,
                wasm_gz_bytes,
                total_gz_bytes: 1,
                clean: true,
            }],
            posters: vec![],
            links: vec![],
            receipts: vec![],
            aprs: vec![],
            sim_index: vec![],
        };
        let mut found = validate_site(&site, None).expect("shacl runs");
        found.retain(|f| f.path.contains("the-bundle"));
        found
    }

    #[test]
    fn shapes_hold_each_bundle_tier_to_its_own_limit() {
        for (tier, limit) in [
            (BundleTier::HeavySim, 122_880),
            (BundleTier::RackSim, 153_600),
            (BundleTier::Standard, 66_560),
            (BundleTier::Compact, 51_200),
            (BundleTier::Games2d, 56_320),
            (BundleTier::Games3d, 58_368),
        ] {
            let at = bundle_findings(tier, limit);
            assert!(at.is_empty(), "at {limit}: {at:?}");
            assert!(!bundle_findings(tier, limit + 1).is_empty(), "over {limit}");
        }
    }
}
