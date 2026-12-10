//! Prerendered `/notebooks/` index (0 scripts) and `/notebooks/<slug>/` Colab-style
//! Sovereign Rust/WASM notebook pages with `NOTEBOOKS_CSP` (`img-src 'self' data: blob:`).

use crate::content::{Content, NotebookEntry, NotebookParamControl};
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

enum ParamControl {
    Range {
        key: &'static str,
        label: &'static str,
        min: &'static str,
        max: &'static str,
        step: &'static str,
        val: &'static str,
    },
    Select {
        key: &'static str,
        label: &'static str,
        options: &'static [(&'static str, &'static str)],
    },
}

const PARAM_TABLE: &[(&str, &[ParamControl])] = &[
    (
        "anscombe_simpson_paradox",
        &[
            ParamControl::Select {
                key: "view",
                label: "Active View",
                options: &[
                    ("0", "Anscombe Quartet (4x11)"),
                    ("1", "UC Berkeley Simpson's Paradox"),
                ],
            },
            ParamControl::Range {
                key: "outlier_y3",
                label: "Anscombe III Outlier y3",
                min: "5.00",
                max: "25.00",
                step: "0.02",
                val: "12.74",
            },
            ParamControl::Range {
                key: "dept_a_weight",
                label: "Dept A Applicant Weight",
                min: "0.25",
                max: "3.00",
                step: "0.05",
                val: "1.00",
            },
        ],
    ),
    (
        "bls_cpi_seasonal_decomposition",
        &[
            ParamControl::Range {
                key: "start_year",
                label: "Start Year",
                min: "1913",
                max: "1990",
                step: "1",
                val: "1950",
            },
            ParamControl::Range {
                key: "end_year",
                label: "End Year",
                min: "1995",
                max: "2024",
                step: "1",
                val: "2024",
            },
            ParamControl::Range {
                key: "period",
                label: "Cycle Period (years)",
                min: "4",
                max: "20",
                step: "1",
                val: "10",
            },
            ParamControl::Range {
                key: "trend_win",
                label: "LOESS Trend Window",
                min: "5",
                max: "31",
                step: "2",
                val: "15",
            },
            ParamControl::Range {
                key: "cpi_scale",
                label: "CPI Scale Multiplier",
                min: "0.20",
                max: "3.00",
                step: "0.05",
                val: "1.00",
            },
        ],
    ),
    (
        "bias_variance_regularization",
        &[
            ParamControl::Select {
                key: "model",
                label: "Regularization Penalty",
                options: &[
                    ("0", "Ridge (L2 Gauss-Jordan)"),
                    ("1", "Lasso (L1 Coordinate Descent)"),
                ],
            },
            ParamControl::Range {
                key: "degree",
                label: "Chebyshev Degree",
                min: "1",
                max: "12",
                step: "1",
                val: "5",
            },
            ParamControl::Range {
                key: "lambda",
                label: "Regularization Lambda",
                min: "0.0000",
                max: "1.0000",
                step: "0.0100",
                val: "0.0500",
            },
            ParamControl::Range {
                key: "noise_std",
                label: "Observation Noise Std",
                min: "0.05",
                max: "1.00",
                step: "0.05",
                val: "0.25",
            },
        ],
    ),
    (
        "roc_pr_calibration_drift",
        &[
            ParamControl::Range {
                key: "drift_shift",
                label: "Covariate Drift Shift",
                min: "0.00",
                max: "2.00",
                step: "0.05",
                val: "0.45",
            },
            ParamControl::Range {
                key: "temp_scale",
                label: "Temperature Scaling",
                min: "0.30",
                max: "3.00",
                step: "0.05",
                val: "1.35",
            },
            ParamControl::Range {
                key: "bins",
                label: "Calibration Bins",
                min: "4",
                max: "20",
                step: "1",
                val: "10",
            },
            ParamControl::Range {
                key: "pos_rate",
                label: "Positive Class Rate",
                min: "0.10",
                max: "0.90",
                step: "0.05",
                val: "0.35",
            },
        ],
    ),
    (
        "rnaseq_volcano_differential_expr",
        &[
            ParamControl::Range {
                key: "lfc_thresh",
                label: "Log2 Fold-Change Threshold",
                min: "0.25",
                max: "3.00",
                step: "0.05",
                val: "1.00",
            },
            ParamControl::Range {
                key: "fdr_alpha",
                label: "BH-FDR Alpha",
                min: "0.0050",
                max: "0.2500",
                step: "0.0050",
                val: "0.0500",
            },
            ParamControl::Range {
                key: "min_base_mean",
                label: "Min BaseMean Filter",
                min: "0.00",
                max: "100.00",
                step: "2.00",
                val: "10.00",
            },
        ],
    ),
    (
        "pca_scree_loadings_biplot",
        &[
            ParamControl::Select {
                key: "scale",
                label: "Columns",
                options: &[("0", "As Measured"), ("1", "Scaled to the Same Spread")],
            },
            ParamControl::Range {
                key: "unit",
                label: "Size of V4's Unit",
                min: "1.00",
                max: "10.00",
                step: "0.50",
                val: "3.00",
            },
            ParamControl::Range {
                key: "noise",
                label: "Noise",
                min: "0.10",
                max: "2.00",
                step: "0.10",
                val: "0.50",
            },
            ParamControl::Range {
                key: "tilt",
                label: "Turn PC1 & PC2 (Degrees)",
                min: "0",
                max: "45",
                step: "1",
                val: "0",
            },
        ],
    ),
    (
        "kmeans_elbow_silhouette_drift",
        &[
            ParamControl::Range {
                key: "k",
                label: "Number of Clusters (k)",
                min: "1",
                max: "8",
                step: "1",
                val: "3",
            },
            ParamControl::Select {
                key: "init",
                label: "Starting Centres",
                options: &[("0", "k-means++ (Best of 5)"), ("1", "Leftmost Points")],
            },
            ParamControl::Range {
                key: "spread",
                label: "Spread of the Points",
                min: "0.30",
                max: "2.00",
                step: "0.10",
                val: "0.80",
            },
            ParamControl::Range {
                key: "shift",
                label: "Push One Centre Right",
                min: "0.00",
                max: "3.00",
                step: "0.10",
                val: "0.00",
            },
        ],
    ),
    (
        "gradient_descent_momentum_adam",
        &[
            ParamControl::Select {
                key: "surface",
                label: "Surface",
                options: &[("0", "Stretched Bowl"), ("1", "Rosenbrock's Valley")],
            },
            ParamControl::Range {
                key: "kappa",
                label: "Bowl Steepness",
                min: "2",
                max: "100",
                step: "1",
                val: "50",
            },
            ParamControl::Range {
                key: "step",
                label: "Step Size (Units of 1/L)",
                min: "0.10",
                max: "2.50",
                step: "0.05",
                val: "1.00",
            },
            ParamControl::Range {
                key: "momentum",
                label: "Nesterov Momentum",
                min: "0.00",
                max: "0.95",
                step: "0.05",
                val: "0.90",
            },
            ParamControl::Range {
                key: "adam",
                label: "Adam Step Size",
                min: "0.01",
                max: "0.50",
                step: "0.01",
                val: "0.10",
            },
        ],
    ),
    (
        "conformal_prediction_intervals",
        &[
            ParamControl::Range {
                key: "alpha",
                label: "Allowed Miss Rate (alpha)",
                min: "0.05",
                max: "0.50",
                step: "0.05",
                val: "0.10",
            },
            ParamControl::Range {
                key: "calib",
                label: "Calibration Points",
                min: "20",
                max: "200",
                step: "10",
                val: "60",
            },
            ParamControl::Range {
                key: "noise",
                label: "Noise",
                min: "0.10",
                max: "1.00",
                step: "0.10",
                val: "0.30",
            },
            ParamControl::Select {
                key: "method",
                label: "Band Width",
                options: &[("0", "Same Everywhere"), ("1", "Follows the Noise")],
            },
            ParamControl::Range {
                key: "shift",
                label: "Lift the New Points",
                min: "0.00",
                max: "2.00",
                step: "0.10",
                val: "0.00",
            },
        ],
    ),
    (
        "decision_tree_gini_entropy_pruning",
        &[
            ParamControl::Select {
                key: "criterion",
                label: "Split rule",
                options: &[("0", "Gini"), ("1", "Entropy")],
            },
            ParamControl::Range {
                key: "max_depth",
                label: "Deepest the tree may grow",
                min: "1",
                max: "6",
                step: "1",
                val: "6",
            },
            ParamControl::Range {
                key: "alpha",
                label: "Pruning price per leaf",
                min: "0.000",
                max: "0.300",
                step: "0.005",
                val: "0.020",
            },
            ParamControl::Range {
                key: "flip",
                label: "Share of labels flipped",
                min: "0.00",
                max: "0.40",
                step: "0.05",
                val: "0.15",
            },
        ],
    ),
    (
        "logistic_log_loss_calibration",
        &[
            ParamControl::Select {
                key: "view",
                label: "Right-hand plot",
                options: &[("0", "Said against happened"), ("1", "Log-loss by step")],
            },
            ParamControl::Range {
                key: "sharpen",
                label: "Sharpen the scores by",
                min: "0.50",
                max: "5.00",
                step: "0.25",
                val: "3.00",
            },
            ParamControl::Range {
                key: "cal_shift",
                label: "Shift in the repair group",
                min: "-2.00",
                max: "2.00",
                step: "0.25",
                val: "0.00",
            },
            ParamControl::Range {
                key: "slope",
                label: "True slope of the curve",
                min: "0.50",
                max: "3.00",
                step: "0.25",
                val: "1.50",
            },
        ],
    ),
    (
        "michaelis_menten_enzyme_kinetics",
        &[
            ParamControl::Select {
                key: "state",
                label: "Enzyme",
                options: &[("0", "Treated with puromycin"), ("1", "Untreated")],
            },
            ParamControl::Range {
                key: "low_scale",
                label: "Multiply the weakest reading by",
                min: "0.60",
                max: "2.00",
                step: "0.10",
                val: "1.00",
            },
            ParamControl::Range {
                key: "min_conc",
                label: "Leave out concentrations below",
                min: "0.00",
                max: "0.20",
                step: "0.02",
                val: "0.00",
            },
            ParamControl::Select {
                key: "view",
                label: "Right-hand plot",
                options: &[("0", "Straight-line view"), ("1", "Reading minus fit")],
            },
        ],
    ),
    (
        "hardy_weinberg_wright_fisher_drift",
        &[
            ParamControl::Range {
                key: "middle",
                label: "Moths in the middle group",
                min: "40",
                max: "260",
                step: "1",
                val: "138",
            },
            ParamControl::Range {
                key: "pop_size",
                label: "Animals in each population",
                min: "5",
                max: "200",
                step: "5",
                val: "50",
            },
            ParamControl::Range {
                key: "generations",
                label: "Generations",
                min: "5",
                max: "80",
                step: "5",
                val: "40",
            },
            ParamControl::Range {
                key: "advantage",
                label: "Edge for one gene version",
                min: "0.00",
                max: "0.30",
                step: "0.02",
                val: "0.00",
            },
            ParamControl::Select {
                key: "view",
                label: "Right-hand plot",
                options: &[("0", "Every population"), ("1", "Variety left")],
            },
        ],
    ),
];

const N06_PARAMS: &[ParamControl] = &[
    ParamControl::Select {
        key: "view",
        label: "Bioinformatics View",
        options: &[
            ("0", "Kyte-Doolittle Hydropathy & GC%"),
            ("1", "BLOSUM62 Gotoh SW Heatmap"),
        ],
    },
    ParamControl::Range {
        key: "kd_window",
        label: "Kyte-Doolittle Odd Window",
        min: "3",
        max: "25",
        step: "2",
        val: "9",
    },
    ParamControl::Range {
        key: "kmer_k",
        label: "Canonical DNA k-mer Size",
        min: "2",
        max: "5",
        step: "1",
        val: "3",
    },
    ParamControl::Range {
        key: "gap_open",
        label: "Gotoh Gap Open Penalty",
        min: "2",
        max: "20",
        step: "1",
        val: "10",
    },
    ParamControl::Range {
        key: "gap_extend",
        label: "Gotoh Gap Extend Penalty",
        min: "1",
        max: "5",
        step: "1",
        val: "1",
    },
];

fn notebook_param_controls(preset: &str) -> &'static [ParamControl] {
    PARAM_TABLE
        .iter()
        .find(|(k, _)| *k == preset)
        .map_or(N06_PARAMS, |(_, v)| *v)
}

fn btn_act(attr_name: &'static str, act: &'static str, label: &str) -> El {
    el("button")
        .attr("type", "button")
        .attr(attr_name, "")
        .attr("data-nb-act", act)
        .text(label)
}

fn cell_action_btn(attr_name: &'static str, act: &'static str, cell_id: &str, label: &str) -> El {
    el("button")
        .attr("type", "button")
        .attr(attr_name, cell_id)
        .attr("data-nb-act", act)
        .text(label)
}

fn cell_header(cell_id: &str, title: &str, gutter: &str, is_code: bool) -> El {
    let mut left = el("div").class("nb-cell-gutter").child(
        el("button")
            .attr("type", "button")
            .class("nb-run-btn")
            .attr("data-nb-cell-run", cell_id)
            .attr("data-nb-act", "cell-run")
            .attr("aria-label", format!("Run {title}"))
            .text(gutter),
    );
    if is_code {
        left = left.child(
            el("span")
                .class("nb-stale-badge")
                .attr("data-nb-cell-stale", cell_id)
                .attr("hidden", "")
                .text("[STALE]"),
        );
    }
    let actions = el("div")
        .class("nb-cell-actions")
        .child(cell_action_btn("data-nb-cell-up", "cell-up", cell_id, "Up"))
        .child(cell_action_btn(
            "data-nb-cell-down",
            "cell-down",
            cell_id,
            "Down",
        ))
        .child(cell_action_btn(
            "data-nb-cell-dup",
            "cell-dup",
            cell_id,
            "Dup",
        ))
        // Built-in cells cannot be deleted; the host un-hides this on scratch cells.
        .child(cell_action_btn("data-nb-cell-del", "cell-del", cell_id, "Del").attr("hidden", ""))
        .child(cell_action_btn(
            "data-nb-cell-fold",
            "cell-fold",
            cell_id,
            "Fold",
        ))
        .child(cell_action_btn(
            "data-nb-cell-edit",
            "cell-edit",
            cell_id,
            "Edit",
        ))
        .child(cell_action_btn(
            "data-nb-cell-link",
            "cell-link",
            cell_id,
            "Link",
        ));

    el("div")
        .class("nb-cell-header")
        .child(left)
        .child(el("h3").class("nb-cell-title").text(title))
        .child(actions)
}

fn colab_toolbar() -> El {
    let file_menu = el("details")
        .class("nb-file-menu")
        .child(el("summary").text("File"))
        .child(
            el("div")
                .class("nb-file-dropdown")
                .child(btn_act(
                    "data-nb-export-json",
                    "exp-json",
                    "Export .apr-nb.json",
                ))
                .child(btn_act(
                    "data-nb-export-ipynb",
                    "exp-ipynb",
                    "Export .ipynb",
                ))
                .child(btn_act("data-nb-export-svg", "exp-svg", "Export .svg"))
                .child(btn_act("data-nb-export-png", "exp-png", "Export .png"))
                .child(btn_act(
                    "data-nb-copy-share",
                    "copy-share",
                    "Copy Share URL",
                )),
        );

    el("div")
        .class("nb-toolbar")
        .attr("role", "toolbar")
        .attr("aria-label", "Notebook actions")
        .child(
            el("button")
                .attr("type", "button")
                .attr("data-nb-toggle-sidebar", "")
                .attr("data-nb-act", "sidebar")
                .attr("aria-expanded", "false")
                .text("Outline"),
        )
        .child(btn_act("data-nb-add-code", "add-code", "+ Code"))
        .child(btn_act("data-nb-add-text", "add-text", "+ Text"))
        .child(btn_act("data-nb-run-all", "run-all", "Run All"))
        .child(btn_act(
            "data-nb-restart-run",
            "restart",
            "Restart & Run All",
        ))
        .child(btn_act("data-nb-reset-params", "reset-p", "Reset Params"))
        .child(btn_act("data-nb-clear-outputs", "clear", "Clear Outputs"))
        .child(file_menu)
        .child(
            el("span")
                .class("nb-runtime-pill")
                .attr("data-nb-runtime-pill", "")
                .text("WASM | ChaCha8 | 0.80ms | OK"),
        )
}

fn colab_sidebar(n: &NotebookEntry) -> El {
    let outline_items = [
        ("prose-1", "Prose Cell 1"),
        ("params", "Reactive @param Cell"),
        ("plot", "Compute & Plot Cell"),
        ("prose-2", "Prose Cell 2"),
        ("dataframe", "DataFrame Table Cell"),
        ("assertion", "Falsifiable Assertion Cell"),
        ("prose-3", "Prose Cell 3"),
    ];
    let outline_list =
        el("ol")
            .attr("data-nb-outline-list", "")
            .children(outline_items.iter().map(|(cid, lbl)| {
                el("li").child(el("a").attr("href", format!("#cell-{cid}")).text(*lbl))
            }));

    let mut vars = el("dl").class("nb-vars-dl").attr("data-nb-vars-list", "");
    for (k, v) in n
        .default_spec
        .lines()
        .filter_map(|line| line.split_once('='))
    {
        vars = vars
            .child(el("dt").text(k.trim()))
            .child(el("dd").text(v.trim()));
    }

    el("aside")
        .class("nb-sidebar")
        .attr("data-nb-sidebar", "")
        .attr("aria-label", "Notebook Outline and Variables")
        .attr("hidden", "")
        .child(
            el("div")
                .class("nb-sidebar-tabs")
                .child(
                    el("button")
                        .attr("type", "button")
                        .attr("data-nb-tab", "outline")
                        .attr("aria-pressed", "true")
                        .text("Outline"),
                )
                .child(
                    el("button")
                        .attr("type", "button")
                        .attr("data-nb-tab", "vars")
                        .attr("aria-pressed", "false")
                        .text("Variables"),
                ),
        )
        .child(
            el("div")
                .class("nb-sidebar-panel")
                .attr("data-nb-outline-panel", "")
                .child(outline_list),
        )
        .child(
            el("div")
                .class("nb-sidebar-panel")
                .attr("data-nb-vars-panel", "")
                .attr("hidden", "")
                .child(vars),
        )
}

fn prose_cell(slug: &str, idx: usize, text: &str) -> El {
    let cid = format!("prose-{idx}");
    let title = format!("Prose Cell {idx}");
    let ta_id = format!("nb-md-{slug}-{idx}");
    el("section")
        .class("nb-cell")
        .attr("id", format!("cell-{cid}"))
        .attr("data-cell-id", &cid)
        .attr("tabindex", "-1")
        .attr("data-nb-prose-cell", idx.to_string())
        .child(cell_header(&cid, &title, "[ ]", false))
        .child(
            el("div")
                .class("nb-cell-body")
                .child(
                    el("div")
                        .class("nb-md-preview")
                        .attr("data-nb-md-preview", &cid)
                        .child(el("p").text(text)),
                )
                .child(
                    el("div")
                        .class("nb-md-editor-wrap")
                        .attr("hidden", "")
                        .child(
                            el("label")
                                .class("nb-field-label")
                                .attr("for", &ta_id)
                                .text("Markdown source"),
                        )
                        .child(
                            el("textarea")
                                .class("playground-textarea nb-md-editor")
                                .attr("id", &ta_id)
                                .attr("rows", "4")
                                .attr("data-nb-cell-src", &cid)
                                .text(text),
                        ),
                ),
        )
}

fn syntax_highlighted_spec(n: &NotebookEntry) -> El {
    let mut pre = el("pre").class("nb-code-preview").child(
        el("span")
            .class("tok-cmt")
            .text(format!("// {} ({}) @param spec\n", n.notebook_id, n.preset)),
    );
    for (k, v) in n
        .default_spec
        .lines()
        .filter_map(|line| line.split_once('='))
    {
        pre = pre
            .child(el("span").class("tok-kw").text("let "))
            .child(el("span").class("tok-ident").text(k.trim()))
            .child(el("span").class("tok-op").text(" = "))
            .child(el("span").class("tok-num").text(v.trim()))
            .child(el("span").class("tok-op").text(";\n"));
    }
    pre
}

/// A control as the form draws it, borrowed from `PARAM_TABLE` or from the notebook row.
enum ParamView<'a> {
    Range {
        key: &'a str,
        label: &'a str,
        min: &'a str,
        max: &'a str,
        step: &'a str,
        val: &'a str,
    },
    Select {
        key: &'a str,
        label: &'a str,
        options: Vec<(&'a str, &'a str)>,
    },
}

impl<'a> From<&'a ParamControl> for ParamView<'a> {
    fn from(c: &'a ParamControl) -> Self {
        match *c {
            ParamControl::Range {
                key,
                label,
                min,
                max,
                step,
                val,
            } => ParamView::Range {
                key,
                label,
                min,
                max,
                step,
                val,
            },
            ParamControl::Select {
                key,
                label,
                options,
            } => ParamView::Select {
                key,
                label,
                options: options.to_vec(),
            },
        }
    }
}

impl<'a> From<&'a NotebookParamControl> for ParamView<'a> {
    fn from(c: &'a NotebookParamControl) -> Self {
        match c {
            NotebookParamControl::Range {
                key,
                label,
                min,
                max,
                step,
                val,
            } => ParamView::Range {
                key: key.as_str(),
                label: label.as_str(),
                min: min.as_str(),
                max: max.as_str(),
                step: step.as_str(),
                val: val.as_str(),
            },
            NotebookParamControl::Select {
                key,
                label,
                options,
            } => ParamView::Select {
                key: key.as_str(),
                label: label.as_str(),
                options: options
                    .iter()
                    .map(|(v, lbl)| (v.as_str(), lbl.as_str()))
                    .collect(),
            },
        }
    }
}

/// The notebook row's own controls when it has any; otherwise the `PARAM_TABLE` fallback.
fn param_views(n: &NotebookEntry) -> Vec<ParamView<'_>> {
    if n.param_control.is_empty() {
        notebook_param_controls(&n.preset)
            .iter()
            .map(ParamView::from)
            .collect()
    } else {
        n.param_control.iter().map(ParamView::from).collect()
    }
}

fn param_form_fields(n: &NotebookEntry) -> El {
    let mut grid = el("div")
        .class("nb-param-form")
        .attr("data-nb-param-form", "");
    for ctrl in param_views(n) {
        match ctrl {
            ParamView::Range {
                key,
                label,
                min,
                max,
                step,
                val,
            } => {
                let fid = format!("nb-p-{}-{key}", n.slug);
                grid = grid.child(
                    el("div")
                        .class("nb-param-field")
                        .child(
                            el("label")
                                .attr("for", &fid)
                                .text(format!("{label} ({key}): "))
                                .child(
                                    el("span")
                                        .class("nb-param-readout")
                                        .attr("data-nb-param-val", key)
                                        .text(val),
                                ),
                        )
                        .child(
                            el("input")
                                .attr("id", &fid)
                                .attr("type", "range")
                                .attr("min", min)
                                .attr("max", max)
                                .attr("step", step)
                                .attr("value", val)
                                .attr("data-nb-param", key),
                        ),
                );
            }
            ParamView::Select {
                key,
                label,
                options,
            } => {
                let fid = format!("nb-p-{}-{key}", n.slug);
                let select = el("select")
                    .attr("id", &fid)
                    .attr("data-nb-param", key)
                    .children(
                        options
                            .iter()
                            .map(|(v, lbl)| el("option").attr("value", *v).text(*lbl)),
                    );
                grid = grid.child(
                    el("div")
                        .class("nb-param-field")
                        .child(
                            el("label")
                                .attr("for", &fid)
                                .text(format!("{label} ({key})")),
                        )
                        .child(select),
                );
            }
        }
    }
    grid
}

fn params_cell(n: &NotebookEntry) -> El {
    let spec_id = format!("nb-spec-{}", n.slug);
    let share_id = format!("nb-share-{}", n.slug);
    let view_toggle = el("div")
        .class("nb-param-toggle")
        .child(
            el("button")
                .attr("type", "button")
                .attr("data-nb-param-view", "form")
                .attr("aria-pressed", "false")
                .text("Form"),
        )
        .child(
            el("button")
                .attr("type", "button")
                .attr("data-nb-param-view", "code")
                .attr("aria-pressed", "false")
                .text("Code"),
        )
        .child(
            el("button")
                .attr("type", "button")
                .attr("data-nb-param-view", "both")
                .attr("aria-pressed", "true")
                .text("Both"),
        );

    let code_block = el("div")
        .class("nb-param-code")
        .attr("data-nb-param-code", "")
        .child(syntax_highlighted_spec(n))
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
        .child(el("div").class("sim-controls nb-controls").child(btn_act(
            "data-nb-apply",
            "run-all",
            "Apply Params",
        )))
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
        );

    el("section")
        .class("nb-cell is-focused")
        .attr("id", "cell-params")
        .attr("data-cell-id", "params")
        .attr("tabindex", "-1")
        .child(cell_header("params", "Reactive @param Cell", "[1]", true))
        .child(
            el("div")
                .class("nb-cell-body")
                .child(view_toggle)
                .child(param_form_fields(n))
                .child(code_block),
        )
        .child(
            el("p")
                .class("nb-cell-footer")
                .attr("data-nb-cell-footer", "params")
                .text(format!("OK | 0.20ms | exec #1 | seed 0x{:08x}", n.seed)),
        )
}

fn plot_cell(n: &NotebookEntry, poster_src: &str, wasm_sha256: &str) -> El {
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
        .child(btn_act("data-nb-scenario", "scenario", "Cycle View"))
        .child(btn_act("data-nb-mode", "mode", "Mode: Pan (pan-y)"))
        .child(btn_act("data-nb-falsify", "falsify", "Falsify"))
        .child(btn_act("data-nb-repair", "repair", "Repair"));

    let kpis = el("div")
        .class("nb-kpi-grid")
        .child(kpi_card("Selection", "data-nb-kpi-sel", "All"))
        .child(kpi_card("Execution", "data-nb-kpi-exec", "#4"))
        .child(kpi_card("Status", "data-nb-kpi-status", "OK"));

    let output = el("div")
        .class("nb-cell-output")
        .child(stage)
        .child(controls)
        .child({
            let page_url = format!("interactive.paiml.com/notebooks/{}/", n.slug);
            let static_contract = format!("{} | {}", n.notebook_id, n.contract);
            let code_link = format!("{} ({})", n.dataset_id, n.license_spdx);
            mp4_export_bar(
                &n.slug,
                &n.title,
                "canvas[data-notebook-preset]",
                "[data-nb-assertion],[data-nb-telemetry]",
                crate::page::Mp4ExportMeta {
                    url: &page_url,
                    math: &n.equation_label,
                    static_contract: &static_contract,
                    code_link: &code_link,
                },
            )
        })
        .child(kpis)
        .child(
            el("div").class("sim-readouts").child(
                el("p").text("Cursor: ").child(
                    el("output")
                        .attr("aria-live", "polite")
                        .attr("data-nb-live", "")
                        .text("Ready"),
                ),
            ),
        );

    el("section")
        .class("nb-cell")
        .attr("id", "cell-plot")
        .attr("data-cell-id", "plot")
        .attr("tabindex", "-1")
        .child(cell_header("plot", "Compute & Plot Cell", "[2]", true))
        .child(el("div").class("nb-cell-body").child(output))
        .child(
            el("p")
                .class("nb-cell-footer")
                .attr("data-nb-cell-footer", "plot")
                .text(format!("OK | 0.50ms | exec #2 | seed 0x{:08x}", n.seed)),
        )
}

fn kpi_card(label: &str, attr_name: &'static str, init: &str) -> El {
    el("div")
        .class("nb-kpi-card")
        .child(el("span").class("nb-kpi-label").text(label))
        .child(el("strong").attr(attr_name, "").text(init))
}

fn dataframe_cell(n: &NotebookEntry) -> El {
    let search_id = format!("nb-df-search-{}", n.slug);
    let filter_bar = el("div")
        .class("nb-df-toolbar")
        .child(
            el("label")
                .class("nb-field-label")
                .attr("for", &search_id)
                .text("Filter rows"),
        )
        .child(
            el("input")
                .attr("id", &search_id)
                .attr("type", "search")
                .attr("data-nb-df-search", "")
                .attr("placeholder", "Filter DataFrame rows..."),
        );

    let table = el("div").class("table-scroll").child(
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
    );

    el("section")
        .class("nb-cell")
        .attr("id", "cell-dataframe")
        .attr("data-cell-id", "dataframe")
        .attr("tabindex", "-1")
        .child(cell_header(
            "dataframe",
            "DataFrame Table Cell",
            "[3]",
            true,
        ))
        .child(
            el("div").class("nb-cell-body").child(
                el("div")
                    .class("nb-cell-output")
                    .child(filter_bar)
                    .child(table),
            ),
        )
        .child(
            el("p")
                .class("nb-cell-footer")
                .attr("data-nb-cell-footer", "dataframe")
                .text(format!("OK | 0.10ms | exec #3 | seed 0x{:08x}", n.seed)),
        )
}

fn assertion_cell(n: &NotebookEntry) -> El {
    let err_banner = el("div")
        .class("nb-cell-error")
        .attr("data-nb-error-banner", "")
        .attr("hidden", "")
        .child(el("span").attr("data-nb-error-msg", "").text("FALSIFIED"))
        .child(btn_act("data-nb-cell-repair", "repair", "Repair Cell"));

    let live = el("div")
        .class("sim-readouts")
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

    el("section")
        .class("nb-cell")
        .attr("id", "cell-assertion")
        .attr("data-cell-id", "assertion")
        .attr("tabindex", "-1")
        .child(cell_header(
            "assertion",
            "Falsifiable Assertion Cell",
            "[4]",
            true,
        ))
        .child(
            el("div").class("nb-cell-body").child(
                el("div")
                    .class("nb-cell-output")
                    .child(live)
                    .child(err_banner),
            ),
        )
        .child(
            el("p")
                .class("nb-cell-footer")
                .attr("data-nb-cell-footer", "assertion")
                .text(format!("OK | 0.10ms | exec #4 | seed 0x{:08x}", n.seed)),
        )
}

fn notebook_stage(n: &NotebookEntry, poster_src: &str, wasm_sha256: &str) -> El {
    let p1 = n.prose_cells.first().map(String::as_str).unwrap_or("");
    let p2 = n.prose_cells.get(1).map(String::as_str).unwrap_or("");
    let p3 = n.prose_cells.get(2).map(String::as_str).unwrap_or("");

    let stream = el("div")
        .class("nb-cell-stream")
        .attr("data-nb-cell-stream", "")
        .child(prose_cell(&n.slug, 1, p1))
        .child(params_cell(n))
        .child(plot_cell(n, poster_src, wasm_sha256))
        .child(prose_cell(&n.slug, 2, p2))
        .child(dataframe_cell(n))
        .child(assertion_cell(n))
        .child(prose_cell(&n.slug, 3, p3));

    let workspace = el("div")
        .class("nb-workspace")
        .child(colab_sidebar(n))
        .child(stream);

    el("div")
        .class("sim-stage-wrap nb-colab-shell")
        .attr("data-notebook-stage", "")
        .child(colab_toolbar())
        .child(workspace)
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

/// Render `/notebooks/<slug>/index.html` booting `/nb-pack-XX/nb_pack_XX_boot.<16hex>.js`.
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
                .child(el("h2").text("Interactive Colab Notebook"))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(serde::Deserialize)]
    struct Fixture {
        notebook: Vec<NotebookEntry>,
    }

    fn render_form(n: &NotebookEntry) -> String {
        let mut html = String::new();
        param_form_fields(n).render_into(&mut html);
        html
    }

    #[test]
    fn row_param_controls_replace_the_param_table_fallback() {
        let fixture: Fixture = toml::from_str(include_str!(
            "../../content/notebooks/fixtures/param-controls.toml"
        ))
        .expect("fixture parses");
        let n = &fixture.notebook[0];
        assert!(!PARAM_TABLE.iter().any(|(k, _)| *k == n.preset));
        let html = render_form(n);
        assert_eq!(html.matches("data-nb-param=\"").count(), 2);
        assert!(html.contains("data-nb-param=\"gain\""));
        assert!(html.contains("<option value=\"1\">Quadratic</option>"));
    }

    #[test]
    fn rows_without_controls_keep_the_param_table_path() {
        let fixture: Fixture = toml::from_str(include_str!(
            "../../content/notebooks/fixtures/param-controls.toml"
        ))
        .expect("fixture parses");
        let mut n = fixture.notebook[0].clone();
        n.param_control.clear();
        n.preset = "decision_tree_gini_entropy_pruning".to_string();
        let html = render_form(&n);
        assert!(html.contains("data-nb-param=\"criterion\""));
        assert!(html.contains("data-nb-param=\"max_depth\""));
        assert!(!html.contains("data-nb-param=\"gain\""));
    }

    const RANGE_OK: &str = "[[param_control]]\nkind = \"range\"\nkey = \"gain\"\nlabel = \"x\"\nmin = \"0\"\nmax = \"1\"\nstep = \"1\"\nval = \"0\"\n";

    #[derive(serde::Deserialize)]
    struct Controls {
        #[serde(default)]
        param_control: Vec<NotebookParamControl>,
    }

    fn entry_with(controls: &str) -> NotebookEntry {
        let fixture: Fixture = toml::from_str(include_str!(
            "../../content/notebooks/fixtures/param-controls.toml"
        ))
        .expect("fixture parses");
        let mut n = fixture.notebook[0].clone();
        n.param_control = toml::from_str::<Controls>(controls)
            .expect("controls parse")
            .param_control;
        n
    }

    fn rejected(controls: &str) -> String {
        crate::content::validate_param_controls(&entry_with(controls))
            .expect_err("row must be rejected")
    }

    #[test]
    fn valid_row_controls_pass_validation() {
        let fixture: Fixture = toml::from_str(include_str!(
            "../../content/notebooks/fixtures/param-controls.toml"
        ))
        .expect("fixture parses");
        assert!(crate::content::validate_param_controls(&fixture.notebook[0]).is_ok());
        assert!(crate::content::validate_param_controls(&entry_with(RANGE_OK)).is_ok());
    }

    /// A range row with defaults min 0, max 1, step 1, val 0, overridden by `over`.
    fn range_row(over: &[(&str, &str)]) -> String {
        let mut f = [("min", "0"), ("max", "1"), ("step", "1"), ("val", "0")];
        for slot in f.iter_mut() {
            if let Some(o) = over.iter().find(|o| o.0 == slot.0) {
                slot.1 = o.1;
            }
        }
        let body: String = f.iter().map(|(k, v)| format!("{k} = \"{v}\"\n")).collect();
        format!("[[param_control]]\nkind = \"range\"\nkey = \"gain\"\nlabel = \"x\"\n{body}")
    }

    #[test]
    fn malformed_range_fields_are_rejected() {
        let bad = [
            ("min", "NaN"),
            ("max", "inf"),
            ("step", "-inf"),
            ("val", "NaN"),
            ("min", "abc"),
            ("min", "+1"),
            ("min", ".5"),
            ("max", "5."),
            ("val", " 1"),
            ("max", "1e400"),
            ("val", "0x10"),
            ("val", "1_0"),
            ("min", "infinity"),
            ("min", ""),
            ("step", "0"),
            ("step", "-1"),
        ];
        for (field, value) in bad {
            let err = rejected(&range_row(&[(field, value)]));
            assert!(err.contains("control 'gain'"), "{field}={value:?}: {err}");
        }
    }

    #[test]
    fn html_float_forms_are_accepted() {
        let row = range_row(&[("min", "-1.5"), ("max", "1e2"), ("val", "1")]);
        assert!(crate::content::validate_param_controls(&entry_with(&row)).is_ok());
    }

    #[test]
    fn invalid_row_fails_load_notebooks_dir() {
        let dir = std::env::temp_dir().join(format!("ipw-rm11a2-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let text = include_str!("../../content/notebooks/fixtures/param-controls.toml")
            .replace("min = \"0.10\"", "min = \"NaN\"");
        std::fs::write(dir.join("bad.toml"), text).expect("write fixture");
        let err = crate::content::load_notebooks_dir(&dir).expect_err("invalid row must fail");
        std::fs::remove_dir_all(&dir).expect("cleanup");
        assert!(err.contains("fixture-param-controls"), "{err}");
        assert!(err.contains("is not a finite number"), "{err}");
    }

    #[test]
    fn empty_key_is_rejected() {
        let err = rejected("[[param_control]]\nkind = \"range\"\nkey = \"\"\nlabel = \"x\"\nmin = \"0\"\nmax = \"1\"\nstep = \"1\"\nval = \"0\"\n");
        assert!(err.contains("empty key"), "{err}");
    }

    #[test]
    fn duplicate_key_is_rejected() {
        let err = rejected(&format!("{RANGE_OK}{RANGE_OK}"));
        assert!(err.contains("duplicate parameter key 'gain'"), "{err}");
    }

    #[test]
    fn min_above_max_is_rejected() {
        let err = rejected("[[param_control]]\nkind = \"range\"\nkey = \"gain\"\nlabel = \"x\"\nmin = \"2\"\nmax = \"1\"\nstep = \"1\"\nval = \"1\"\n");
        assert!(err.contains("min 2 > max 1"), "{err}");
    }

    #[test]
    fn val_outside_range_is_rejected() {
        let err = rejected("[[param_control]]\nkind = \"range\"\nkey = \"gain\"\nlabel = \"x\"\nmin = \"0\"\nmax = \"1\"\nstep = \"1\"\nval = \"5\"\n");
        assert!(err.contains("outside [0, 1]"), "{err}");
    }
}
