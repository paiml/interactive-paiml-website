//! Prerendered `/notebooks/` index (0 scripts) and `/notebooks/<slug>/` interactive
//! Sovereign Rust/WASM notebook pages with `NOTEBOOKS_CSP` (`img-src 'self' data: blob:`).

use crate::content::{Content, NotebookEntry};
use crate::html::{el, El};
use crate::page::{mp4_export_bar, share_menu, shell_with_csp, shell_with_csp_and_export};

/// Strict CSP for `/notebooks/` pages: permits `blob:`/`data:` images for PNG/SVG exports
/// while keeping `script-src 'self' 'wasm-unsafe-eval'`, `object-src 'none'`, `base-uri 'none'`.
pub const NOTEBOOKS_CSP: &str = "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; worker-src 'self'; style-src 'self'; img-src 'self' data: blob:; object-src 'none'; base-uri 'none'";

/// Render one notebook catalog card for `/notebooks/` and the homepage.
pub fn notebook_card(n: &NotebookEntry) -> El {
    let href = format!("/notebooks/{}/", n.slug);
    el("article")
        .class("card")
        .child(
            el("img")
                .class("poster-img")
                .attr("src", format!("/posters/notebooks/{}.svg", n.slug))
                .attr("alt", format!("{} notebook poster", n.title))
                .attr("width", "640")
                .attr("height", "360")
                .attr("loading", "lazy"),
        )
        .child(
            el("div")
                .class("card-meta")
                .child(el("span").class("badge").text(&n.notebook_id))
                .child(el("span").class("badge live").text("WASM DAG"))
                .child(el("span").text(&n.domain)),
        )
        .child(el("h3").text(&n.title))
        .child(el("p").class("muted").text(&n.summary))
        .child(
            el("div").class("actions").child(
                el("a")
                    .class("button")
                    .attr("href", href)
                    .text("Open Notebook"),
            ),
        )
}

/// Render `/notebooks/index.html` (0 scripts).
pub fn notebooks_index_page(c: &Content) -> El {
    let url = format!("{}notebooks/", c.site.origin);
    let count = c.notebooks.len();
    let title = format!("Interactive Notebooks ({count}) — {}", c.site.site_name);
    let intro = "Zero-server Sovereign Rust/WASM reactive notebooks with gg-core display lists, ChaCha8 per-cell determinism, locked datasets, falsifiable assertions, and canonical .apr-nb.json / NBFormat v4.5 .ipynb exports.";
    let main = el("main").attr("id", "main").class("wrap").child(
        el("section")
            .child(
                el("p")
                    .class("eyebrow")
                    .text(format!("CATALOG // {count} SOVEREIGN NOTEBOOKS")),
            )
            .child(el("h1").text("Interactive Sovereign Notebooks"))
            .child(el("p").class("lede").text(intro))
            .child(share_menu(&url, &title, "Share Sovereign Notebooks"))
            .child(el("h2").text("Sovereign Stack Notebooks"))
            .child(
                el("div")
                    .class("grid")
                    .children(c.notebooks.iter().map(notebook_card)),
            ),
    );
    shell_with_csp(c, &url, &title, intro, None, None, main)
}

fn notebook_stage(n: &NotebookEntry, poster_src: &str, wasm_sha256: &str) -> El {
    let canvas = el("canvas")
        .class("nb-pan")
        .attr("data-notebook-preset", &n.preset)
        .attr("data-dataset-sha256", &n.dataset_sha256)
        .attr("data-nb-wasm-sha256", wasm_sha256)
        .attr("width", "640")
        .attr("height", "380")
        .attr("role", "img")
        .attr("aria-label", format!("{} interactive plot canvas", n.title));
    let stage = el("div").class("sim-stage").child(canvas).child(
        el("div").class("sim-poster poster").child(
            el("img")
                .class("poster-img")
                .attr("src", poster_src)
                .attr("alt", format!("{} static poster", n.title))
                .attr("width", "640")
                .attr("height", "360"),
        ),
    );
    let controls = el("div")
        .class("sim-controls nb-controls")
        .child(btn("data-nb-apply", "Apply Params"))
        .child(btn("data-nb-scenario", "Cycle View"))
        .child(btn("data-nb-mode", "Mode: Pan (pan-y)"))
        .child(btn("data-nb-falsify", "Falsify"))
        .child(btn("data-nb-repair", "Repair"))
        .child(btn("data-nb-export-json", "Export .apr-nb.json"))
        .child(btn("data-nb-export-ipynb", "Export .ipynb"))
        .child(btn("data-nb-export-svg", "Export .svg"))
        .child(btn("data-nb-export-png", "Export .png"));

    let live = el("div")
        .class("sim-readouts")
        .child(
            el("p").text("Cursor: ").child(
                el("output")
                    .attr("aria-live", "polite")
                    .attr("data-nb-live", "")
                    .text("Ready"),
            ),
        )
        .child(
            el("p")
                .text("Assertion: ")
                .child(el("span").attr("data-nb-assertion", "").text("OK: ready")),
        )
        .child(
            el("p").text("Telemetry: ").child(
                el("span")
                    .attr("data-nb-telemetry", "")
                    .text("Notebook ready"),
            ),
        );

    el("div")
        .class("sim-stage-wrap")
        .attr("data-notebook-stage", "")
        .child(stage)
        .child(controls)
        .child(mp4_export_bar(
            &n.slug,
            &n.title,
            "canvas[data-notebook-preset]",
            "[data-nb-assertion],[data-nb-telemetry]",
        ))
        .child(live)
        .child(notebook_inputs(n))
        .child(notebook_table())
}

fn btn(attr_name: &'static str, label: &str) -> El {
    el("button")
        .attr("type", "button")
        .attr(attr_name, "")
        .text(label)
}

fn notebook_inputs(n: &NotebookEntry) -> El {
    let spec_id = format!("nb-spec-{}", n.slug);
    let share_id = format!("nb-share-{}", n.slug);
    el("div")
        .class("card")
        .child(
            el("label")
                .attr("for", &spec_id)
                .text("Reactive Parameter Cell (key=val):"),
        )
        .child(
            el("textarea")
                .class("playground-textarea")
                .attr("id", &spec_id)
                .attr("data-nb-spec", "")
                .attr("rows", "4")
                .text(&n.default_spec),
        )
        .child(
            el("label")
                .attr("for", &share_id)
                .text("Compact Share URL (#nb= parameter diff):"),
        )
        .child(
            el("input")
                .attr("id", &share_id)
                .attr("type", "text")
                .attr("readonly", "")
                .attr("data-nb-share", "")
                .attr("value", "#nb=v1"),
        )
}

fn notebook_table() -> El {
    el("div").class("table-scroll").child(
        el("table")
            .child(
                el("thead").attr("data-nb-thead", "").child(
                    el("tr")
                        .child(el("th").text("Stratum / Row"))
                        .child(el("th").text("Col 1"))
                        .child(el("th").text("Col 2"))
                        .child(el("th").text("Col 3"))
                        .child(el("th").text("Col 4")),
                ),
            )
            .child(el("tbody").attr("data-nb-table", "")),
    )
}

fn notebook_metadata_dl(n: &NotebookEntry) -> El {
    el("dl")
        .class("meta-grid")
        .child(meta_dt_dd("Seed", "data-nb-seed", &n.seed.to_string()))
        .child(meta_dt_dd(
            "License (SPDX)",
            "data-nb-license",
            &n.license_spdx,
        ))
        .child(meta_dt_dd(
            "Dataset SHA-256",
            "data-nb-dataset-sha",
            &n.dataset_sha256,
        ))
        .child(meta_dt_dd(
            "Reference Vector",
            "data-nb-ref-vector",
            &n.reference_vector,
        ))
        .child(meta_dt_dd(
            "Falsified By",
            "data-nb-falsified-by",
            &n.falsification,
        ))
        .child(meta_dt_dd("Vintage", "data-nb-vintage", &n.vintage_date))
}

fn meta_dt_dd(label: &str, attr_name: &'static str, value: &str) -> El {
    el("div")
        .class("meta-item")
        .child(el("dt").text(label))
        .child(el("dd").attr(attr_name, "").text(value))
}

fn notebook_prose_sections(n: &NotebookEntry) -> El {
    el("div").children(n.prose_cells.iter().enumerate().map(|(i, text)| {
        el("section")
            .class("card")
            .attr("data-nb-prose-cell", (i + 1).to_string())
            .child(el("h3").text(format!("Prose Cell {}", i + 1)))
            .child(el("p").text(text))
    }))
}

fn notebook_citations_table(n: &NotebookEntry) -> El {
    let rows = n.citations.iter().map(|cite| {
        let cell = if cite.url.is_empty() {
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
            .attr("data-nb-citation", "")
            .child(cell)
            .child(el("td").child(el("code").text(&cite.license)))
    });
    el("div").class("table-scroll").child(
        el("table")
            .child(
                el("thead").child(
                    el("tr")
                        .child(el("th").text("Primary Source / Citation"))
                        .child(el("th").text("License")),
                ),
            )
            .child(el("tbody").children(rows)),
    )
}

/// Render `/notebooks/<slug>/index.html` booting `/nb-pack-01/nb_pack_01_boot.<16hex>.js`.
pub fn notebook_detail_page(
    c: &Content,
    n: &NotebookEntry,
    nb_boot: &str,
    mp4_boot: &str,
    wasm_sha256: &str,
) -> El {
    let url = format!("{}notebooks/{}/", c.site.origin, n.slug);
    let title = format!("{} ({}) — {}", n.title, n.notebook_id, c.site.site_name);
    let poster_src = format!("/posters/notebooks/{}.svg", n.slug);

    let main = el("main")
        .attr("id", "main")
        .class("wrap")
        .child(
            el("section")
                .child(
                    el("p")
                        .class("eyebrow")
                        .text(format!("{} // {} // {}", n.notebook_id, n.domain, n.bundle)),
                )
                .child(el("h1").text(&n.title))
                .child(el("p").class("lede").text(&n.summary))
                .child(share_menu(&url, &title, "Share Notebook")),
        )
        .child(
            el("section")
                .child(el("h2").text("Interactive Reactive Stage"))
                .child(notebook_stage(n, &poster_src, wasm_sha256)),
        )
        .child(
            el("section")
                .child(el("h2").text("Mathematical Formulation & Contract"))
                .child(el("p").class("muted").text(&n.equation_label))
                .child(el("div").class("math-box").raw(&n.equation_mathml))
                .child(el("p").class("notice").text(&n.contract))
                .child(notebook_metadata_dl(n)),
        )
        .child(
            el("section")
                .child(el("h2").text("Notebook Prose & Methodology"))
                .child(notebook_prose_sections(n)),
        )
        .child(
            el("section")
                .child(el("h2").text("Citations & Sibling Interactive Surface"))
                .child(notebook_citations_table(n))
                .child(
                    el("div").class("actions").child(
                        el("a")
                            .class("button secondary")
                            .attr("data-nb-sibling", "")
                            .attr("href", &n.sibling_route)
                            .text(format!("Explore Sibling: {}", n.sibling_label)),
                    ),
                ),
        );

    shell_with_csp_and_export(
        c,
        &url,
        &title,
        &n.summary,
        Some(nb_boot),
        Some(mp4_boot),
        Some(NOTEBOOKS_CSP),
        main,
    )
}

/// Featured notebooks section rendered on the homepage (`/`).
pub fn featured_notebooks_section(c: &Content) -> El {
    el("section")
        .attr("id", "featured-notebooks")
        .child(el("h2").text("Interactive Sovereign Notebooks (Rust + WASM)"))
        .child(el("p").class("lede").text(format!(
            "{} zero-server reactive notebooks running gg-core PlotIr, ChaCha8 per-cell determinism, locked empirical datasets, and canonical .apr-nb.json / NBFormat v4.5 .ipynb exports.",
            c.notebooks.len()
        )))
        .child(
            el("div")
                .class("grid")
                .children(c.notebooks.iter().map(notebook_card)),
        )
        .child(
            el("div").class("actions").child(
                el("a")
                    .class("button")
                    .attr("href", "/notebooks/")
                    .text(format!("Explore all {} notebooks", c.notebooks.len())),
            ),
        )
}
