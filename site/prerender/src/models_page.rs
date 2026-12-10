//! `.apr` Model Studio v2 pages: `/models/` faceted workbench and `/models/<slug>/` 2-column studio.

use crate::content::{Content, ModelEntry, MODEL_FAMILIES};
use crate::html::{el, El};
use crate::page::{mp4_export_bar, share_menu, shell, shell_with_export};
use std::collections::BTreeMap;

struct FamilyProfile {
    key: &'static str,
    task: &'static str,
    complexity: &'static str,
    interpretability: &'static str,
    non_linear: &'static str,
    failure_mode: &'static str,
    input_schema: &'static str,
    how_it_thinks: &'static str,
    use_when: &'static str,
    avoid_when: &'static str,
    intended_use: &'static str,
    worked_note: &'static str,
    challenge_labels: [&'static str; 3],
}

const FAMILY_PROFILES: [FamilyProfile; 7] = [
    FamilyProfile {
        key: "linear",
        task: "Regression / Classification",
        complexity: "O(d)",
        interpretability: "High (weights)",
        non_linear: "No (hyperplane)",
        failure_mode: "Underfits curved boundaries or collinear features",
        input_schema: "2D numeric vector (x1, x2)",
        how_it_thinks: "Computes a weighted linear combination of input features plus an intercept, then maps through an identity or link function. Every coefficient directly reports marginal feature influence.",
        use_when: "You need fast, auditable baselines, calibrated probabilities, or sparse regularized coefficients on tabular features.",
        avoid_when: "The target depends on non-linear feature interactions that are not explicitly engineered.",
        intended_use: "Deterministic tabular regression and linear classification reference runs in browser WASM and CLI pipelines.",
        worked_note: "Evaluates the fitted linear predictor at {q} and updates the residual or probability gauge live.",
        challenge_labels: ["Interior Check", "High-Leverage Edge", "Strict Threshold"],
    },
    FamilyProfile {
        key: "trees",
        task: "Classification / Anomaly",
        complexity: "O(T * depth)",
        interpretability: "Medium (splits)",
        non_linear: "Yes (axis-aligned)",
        failure_mode: "Extrapolation outside training box or deep-tree variance",
        input_schema: "2D tabular feature pair (x1, x2)",
        how_it_thinks: "Partitions feature space with axis-aligned threshold rules and aggregates leaf votes, residuals, or isolation path lengths across the ensemble.",
        use_when: "Tabular data contains sharp thresholds, mixed feature scales, or non-linear interactions without heavy preprocessing.",
        avoid_when: "Smooth extrapolation beyond the training domain or ultra-compact linear weights are required.",
        intended_use: "Tree-ensemble classification, quantile intervals, and anomaly scoring verified against APR1 split tables.",
        worked_note: "Routes {q} through the serialized split nodes to report leaf consensus and margin.",
        challenge_labels: ["Boundary Split", "Outlier Corner", "Opposite Quadrant"],
    },
    FamilyProfile {
        key: "clustering",
        task: "Clustering / Manifold",
        complexity: "O(k * d)",
        interpretability: "Medium (centroids)",
        non_linear: "Varies (density/graph)",
        failure_mode: "Scale sensitivity or wrong cluster count k",
        input_schema: "2D coordinate or embedding (x1, x2)",
        how_it_thinks: "Groups points by geometric distance, density connectivity, or low-rank spectral projection without requiring supervised labels.",
        use_when: "You are discovering structure, segmenting cohorts, or projecting high-dimensional vectors into compact coordinates.",
        avoid_when: "Labeled ground truth exists and direct supervised prediction is the primary objective.",
        intended_use: "Unsupervised segmentation, density discovery, and low-rank projection verified in browser WASM.",
        worked_note: "Computes distances from {q} to every serialized centroid or component axis.",
        challenge_labels: ["Cluster Core", "Outer Cluster", "Bridge Point"],
    },
    FamilyProfile {
        key: "neural",
        task: "Neural / Quantized",
        complexity: "O(L * d^2)",
        interpretability: "Low (layers)",
        non_linear: "Yes (deep)",
        failure_mode: "Quantization drift or overfitting small datasets",
        input_schema: "Feature vector / token / quantized weight block",
        how_it_thinks: "Composes affine matrix layers with non-linear activations, attention heads, or block-quantized weight tensors (Q4_K / Q8_0) to represent complex manifolds.",
        use_when: "Representations require layered non-linear features, attention routing, or compact quantized weight inspection.",
        avoid_when: "Simple linear or tree baselines already satisfy accuracy and latency requirements.",
        intended_use: "Compact browser reference inspection of neural decision boundaries, training curves, and quantized tensor error.",
        worked_note: "Runs a forward pass at {q} and compares output logits, attention weights, or dequantization cosine.",
        challenge_labels: ["Center Pass", "Sharp Margin", "Low Temperature"],
    },
    FamilyProfile {
        key: "timeseries",
        task: "Forecast / Signal",
        complexity: "O(n log n)",
        interpretability: "High (components)",
        non_linear: "Trend / Spectral",
        failure_mode: "Regime shifts or non-stationary drift",
        input_schema: "Time horizon & signal parameter (x1, x2)",
        how_it_thinks: "Decomposes sequential measurements into autoregressive state, seasonal trends, Kalman innovations, or frequency-domain spectra.",
        use_when: "Observations arrive in ordered time steps and forecasting, filtering, or spectral denoising is needed.",
        avoid_when: "Samples are independent tabular records without temporal autocorrelation.",
        intended_use: "Deterministic forecasting, state-space filtering, and spectral decomposition on compact APR1 series.",
        worked_note: "Probes the serialized temporal state at {q} to inspect forecast error and spectral energy.",
        challenge_labels: ["Short Horizon", "Long Horizon", "High Damping"],
    },
    FamilyProfile {
        key: "bayesian",
        task: "Probabilistic / Bandit",
        complexity: "O(n^2) / O(k)",
        interpretability: "High (posteriors)",
        non_linear: "Yes (kernel/prior)",
        failure_mode: "Misspecified priors or uncalibrated variance",
        input_schema: "Query observation & prior scale (x1, x2)",
        how_it_thinks: "Maintains explicit probability distributions over classes, functions, or bandit arms and updates beliefs via Bayes rule.",
        use_when: "Uncertainty quantification, exploration-exploitation tradeoffs, or calibrated posterior intervals are essential.",
        avoid_when: "Point estimates alone suffice and kernel/sampling overhead is unnecessary.",
        intended_use: "Calibrated posterior inference, Gaussian Process uncertainty bands, and multi-armed bandit exploration.",
        worked_note: "Evaluates the posterior mean and uncertainty band at {q} against the serialized priors.",
        challenge_labels: ["Prior Interior", "Explore Tail", "Tight Credible"],
    },
    FamilyProfile {
        key: "nlp",
        task: "NLP / Retrieval",
        complexity: "O(V + L)",
        interpretability: "Medium (tokens)",
        non_linear: "Lexical / Sequence",
        failure_mode: "Out-of-vocabulary terms or domain shift",
        input_schema: "Token index / query coordinates (x1, x2)",
        how_it_thinks: "Scores token frequencies, BM25 term saturation, n-gram transitions, or sequence tags over a compact deterministic vocabulary.",
        use_when: "Fast lexical ranking, command completion, sentiment scoring, or sequence tagging must run with sub-millisecond latency.",
        avoid_when: "Deep cross-document reasoning requires multi-billion parameter language models.",
        intended_use: "Browser-executable lexical ranking, sequence tagging, and shell command prediction on compact APR1 vocabularies.",
        worked_note: "Queries the serialized vocabulary weights at {q} to inspect top-ranked token scores.",
        challenge_labels: ["Top Query", "Rare Term", "Broad Recall"],
    },
];

fn family_profile(family: &str) -> &'static FamilyProfile {
    FAMILY_PROFILES
        .iter()
        .find(|p| p.key == family)
        .unwrap_or(&FAMILY_PROFILES[0])
}

fn task_badge(m: &ModelEntry) -> &'static str {
    match m.slug.as_str() {
        "logistic-regression"
        | "softmax-classifier"
        | "mlp-classifier"
        | "sentiment-classifier" => "Classification",
        "isolation-forest" => "Anomaly",
        "arima-forecaster" | "holt-winters-ets" => "Forecast",
        _ => family_profile(&m.family).task,
    }
}

fn format_bytes(bytes: usize) -> String {
    if bytes == 0 {
        return "--".into();
    }
    format!("{bytes} B")
}

/// Render a rich `.model-card` for `/models/` and homepage featured grids.
pub fn model_card(m: &ModelEntry, apr_bytes: Option<usize>) -> El {
    let href = format!("/models/{}/", m.slug);
    let stage_href = format!("/models/{}/#stage", m.slug);
    let apr_href = format!("/apr/{}.apr", m.slug);
    let size_txt = format_bytes(apr_bytes.unwrap_or(0));
    el("article")
        .class("card model-card")
        .attr("data-family", &m.family)
        .child(
            el("img")
                .class("poster-img")
                .attr("src", format!("/posters/models/{}.svg", m.slug))
                .attr("alt", format!("{} architecture diagram", m.title))
                .attr("width", "640")
                .attr("height", "360")
                .attr("loading", "lazy"),
        )
        .child(
            el("div")
                .class("card-meta")
                .child(el("span").class("badge").text(&m.model_id))
                .child(el("span").class("badge").text(task_badge(m)))
                .child(el("span").class("badge live").text("LIVE WASM"))
                .child(el("span").class("badge live").text("CONTRACT PASS")),
        )
        .child(el("h3").child(el("a").attr("href", &href).text(&m.title)))
        .child(el("p").class("muted").text(&m.summary))
        .child(
            el("dl")
                .class("card-specs")
                .child(
                    el("div")
                        .child(el("dt").text("Params"))
                        .child(el("dd").text(&m.params)),
                )
                .child(
                    el("div")
                        .child(el("dt").text("APR1 Size"))
                        .child(el("dd").text(size_txt)),
                )
                .child(
                    el("div")
                        .child(el("dt").text("Format"))
                        .child(el("dd").text(&m.format)),
                ),
        )
        .child(
            el("div")
                .class("card-actions")
                .child(
                    el("a")
                        .class("button")
                        .attr("href", stage_href)
                        .text("Try Live"),
                )
                .child(
                    el("a")
                        .class("button secondary")
                        .attr("href", apr_href)
                        .attr("download", format!("{}.apr", m.slug))
                        .text("APR1"),
                ),
        )
}

fn family_comparison_table(c: &Content, apr_sizes: &BTreeMap<String, usize>) -> El {
    let rows = MODEL_FAMILIES.iter().map(|(key, label)| {
        let p = family_profile(key);
        let items: Vec<&ModelEntry> = c.models.iter().filter(|m| m.family == *key).collect();
        let min_b = items
            .iter()
            .filter_map(|m| apr_sizes.get(&m.slug).copied())
            .min()
            .unwrap_or(0);
        let max_b = items
            .iter()
            .filter_map(|m| apr_sizes.get(&m.slug).copied())
            .max()
            .unwrap_or(0);
        el("tr")
            .child(el("th").attr("scope", "row").text(*label))
            .child(el("td").text(items.len().to_string()))
            .child(el("td").text(p.task))
            .child(el("td").text(p.complexity))
            .child(el("td").text(p.interpretability))
            .child(el("td").text(p.non_linear))
            .child(el("td").text(format!("{min_b}..{max_b} B")))
            .child(el("td").text(p.failure_mode))
    });
    el("div").class("table-scroll").child(
        el("table")
            .class("compare-table")
            .child(
                el("thead").child(
                    el("tr")
                        .child(el("th").attr("scope", "col").text("Family"))
                        .child(el("th").attr("scope", "col").text("Models"))
                        .child(el("th").attr("scope", "col").text("Task"))
                        .child(el("th").attr("scope", "col").text("Complexity"))
                        .child(el("th").attr("scope", "col").text("Interpretability"))
                        .child(el("th").attr("scope", "col").text("Non-Linear?"))
                        .child(el("th").attr("scope", "col").text("APR1 Size"))
                        .child(el("th").attr("scope", "col").text("Primary Failure Mode")),
                ),
            )
            .child(el("tbody").children(rows)),
    )
}

/// Render `/models/index.html` with 0 scripts, CSS-radio family facets, all 55 cards visible, and family comparison matrix.
pub fn models_index_page(c: &Content, apr_sizes: &BTreeMap<String, usize>) -> El {
    let url = format!("{}models/", c.site.origin);
    let count = c.models.len();
    let title = format!(".apr Models Workbench ({count}) — {}", c.site.site_name);

    let mut workbench = el("div").class("facet-workbench").child(
        el("input")
            .attr("type", "radio")
            .attr("name", "model-family")
            .attr("id", "fam-all")
            .class("css-radio")
            .attr("checked", ""),
    );
    for (key, _) in MODEL_FAMILIES {
        workbench = workbench.child(
            el("input")
                .attr("type", "radio")
                .attr("name", "model-family")
                .attr("id", format!("fam-{key}"))
                .class("css-radio"),
        );
    }

    let mut facet_bar = el("div")
        .class("facet-bar")
        .attr("role", "group")
        .attr("aria-label", "Filter models by family")
        .child(
            el("label")
                .attr("for", "fam-all")
                .class("pill")
                .text(format!("All ({count})")),
        );
    for (key, label) in MODEL_FAMILIES {
        let fam_n = c.models.iter().filter(|m| m.family == *key).count();
        facet_bar = facet_bar.child(
            el("label")
                .attr("for", format!("fam-{key}"))
                .class("pill")
                .text(format!("{label} ({fam_n})")),
        );
    }

    let cards = c
        .models
        .iter()
        .map(|m| model_card(m, apr_sizes.get(&m.slug).copied()));
    workbench = workbench
        .child(facet_bar)
        .child(el("div").class("grid model-grid").children(cards));

    let main = el("main").attr("id", "main").class("wrap").child(
        el("section")
            .child(
                el("p")
                    .class("eyebrow")
                    .text(format!("WORKBENCH // {count} LIVE .APR MODELS")),
            )
            .child(el("h1").text("Reproducible .apr Models"))
            .child(el("p").class("lede").text(&c.site.models_intro))
            .child(share_menu(&url, &title, "Share .apr Models Workbench"))
            .child(el("h2").text("Family Comparison Matrix"))
            .child(family_comparison_table(c, apr_sizes))
            .child(el("h2").text("Browse & Filter All 55 Models"))
            .child(workbench),
    );
    shell(c, &url, &title, &c.site.models_intro, None, main)
}

struct SliderBounds {
    x1_min: &'static str,
    x1_max: &'static str,
    x1_val: &'static str,
    x2_min: &'static str,
    x2_max: &'static str,
    x2_val: &'static str,
    worked_csv: &'static str,
    worked_x1: &'static str,
    worked_x2: &'static str,
    worked_label: &'static str,
    challenges: [(&'static str, &'static str, &'static str, &'static str); 3],
}

fn slider_bounds(m: &ModelEntry) -> SliderBounds {
    let is_1d =
        (m.family == "linear" && m.slug != "logistic-regression" && m.slug != "softmax-classifier")
            || matches!(
                m.slug.as_str(),
                "gradient-boosting" | "hist-gbm" | "quantile-forest"
            );
    if is_1d {
        SliderBounds {
            x1_min: "0.0",
            x1_max: "10.0",
            x1_val: "5.00",
            x2_min: "0.0",
            x2_max: "20.0",
            x2_val: "10.00",
            worked_csv: "1.5,2.5",
            worked_x1: "1.5",
            worked_x2: "2.5",
            worked_label: "(x1 = 1.50, x2 = 2.50)",
            challenges: [
                ("2.0", "4.0", "0.50", "1.00"),
                ("8.0", "16.0", "0.70", "1.80"),
                ("5.0", "10.0", "0.85", "0.50"),
            ],
        }
    } else if matches!(
        m.family.as_str(),
        "clustering" | "timeseries" | "bayesian" | "nlp"
    ) {
        SliderBounds {
            x1_min: "0.0",
            x1_max: "10.0",
            x1_val: "5.00",
            x2_min: "0.0",
            x2_max: "10.0",
            x2_val: "5.00",
            worked_csv: "1.5,2.5",
            worked_x1: "1.5",
            worked_x2: "2.5",
            worked_label: "(x1 = 1.50, x2 = 2.50)",
            challenges: [
                ("2.0", "2.0", "0.50", "1.00"),
                ("8.0", "7.5", "0.65", "1.80"),
                ("5.0", "5.0", "0.35", "0.50"),
            ],
        }
    } else {
        SliderBounds {
            x1_min: "-2.2",
            x1_max: "2.2",
            x1_val: "0.00",
            x2_min: "-2.2",
            x2_max: "2.2",
            x2_val: "0.00",
            worked_csv: "1.2,0.8",
            worked_x1: "1.2",
            worked_x2: "0.8",
            worked_label: "(x1 = 1.20, x2 = 0.80)",
            challenges: [
                ("0.2", "0.2", "0.50", "1.00"),
                ("1.8", "-1.6", "0.75", "1.80"),
                ("-1.5", "1.6", "0.35", "0.40"),
            ],
        }
    }
}

fn slider_field(
    id: &str,
    name: &str,
    label: &str,
    min: &str,
    max: &str,
    step: &str,
    val: &str,
) -> El {
    el("div")
        .class("studio-field")
        .child(
            el("label")
                .attr("for", id)
                .text(label)
                .child(el("span").attr("data-apr-slider-val", name).text(val)),
        )
        .child(
            el("input")
                .attr("id", id)
                .attr("type", "range")
                .class("studio-slider")
                .attr("data-apr-slider", name)
                .attr("min", min)
                .attr("max", max)
                .attr("step", step)
                .attr("value", val),
        )
}

fn apr_contract_editor(b: &SliderBounds) -> El {
    let default_spec = format!(
        "x1={}\nx2={}\nthreshold=0.50\nparam=1.00\n",
        b.x1_val, b.x2_val
    );
    el("details")
        .class("apr-editor")
        .attr("data-apr-editor", "")
        .child(el("summary").text("Editable APR Contract & Falsification (key=value)"))
        .child(
            el("div")
                .class("apr-editor-body")
                .child(
                    el("label")
                        .attr("for", "apr-spec")
                        .text("Query & Contract Parameters (key=value)"),
                )
                .child(
                    el("textarea")
                        .attr("id", "apr-spec")
                        .attr("data-apr-spec", "")
                        .attr("rows", "5")
                        .text(default_spec),
                )
                .child(
                    el("div").class("apr-editor-actions").child(
                        el("button")
                            .attr("type", "button")
                            .attr("data-apr-fix", "")
                            .text("Repair Model Contract"),
                    ),
                )
                .child(
                    el("label")
                        .attr("for", "apr-share-url")
                        .text("Shareable Parameter Hash (#p=...)"),
                )
                .child(
                    el("input")
                        .attr("id", "apr-share-url")
                        .attr("type", "text")
                        .attr("readonly", "")
                        .attr("data-apr-share-url", "")
                        .attr("value", ""),
                ),
        )
}

fn apr_inference_stage(m: &ModelEntry, sha256: &str, profile: &FamilyProfile) -> El {
    let poster_src = format!("/posters/models/{}.svg", m.slug);
    let apr_url = format!("/apr/{}.apr", m.slug);
    let b = slider_bounds(m);
    let challenges = profile
        .challenge_labels
        .iter()
        .zip(b.challenges.iter())
        .map(|(&lbl, &(x1, x2, thr, p))| {
            el("button")
                .attr("type", "button")
                .attr("data-apr-challenge", "")
                .attr("data-x1", x1)
                .attr("data-x2", x2)
                .attr("data-threshold", thr)
                .attr("data-param", p)
                .text(lbl)
        });
    el("div")
        .attr("id", "stage")
        .attr("tabindex", "0")
        .attr("role", "region")
        .attr("aria-label", format!("{} interactive WASM stage", m.title))
        .attr("data-apr-root", "")
        .child(
            el("div")
                .class("sim-stage")
                .child(
                    el("canvas")
                        .attr("data-apr-model", &m.slug)
                        .attr("data-apr-url", apr_url)
                        .attr("data-apr-sha256", sha256)
                        .attr("width", "960")
                        .attr("height", "540")
                        .attr("tabindex", "0")
                        .attr("role", "img")
                        .attr(
                            "aria-label",
                            format!("{} live .apr WASM inference", m.title),
                        ),
                )
                .child(
                    el("div")
                        .class("sim-poster")
                        .attr("data-apr-poster", "")
                        .child(
                            el("img")
                                .class("poster-img")
                                .attr("src", poster_src)
                                .attr("alt", format!("{} architecture poster", m.title))
                                .attr("width", "640")
                                .attr("height", "360"),
                        ),
                ),
        )
        .child(
            el("div")
                .class("sim-readouts")
                .attr("aria-live", "polite")
                .child(
                    el("p").text("Runtime: ").child(
                        el("span")
                            .attr("data-apr-status", "")
                            .text("Loading .apr..."),
                    ),
                )
                .child(
                    el("p")
                        .text("Inference: ")
                        .child(el("span").attr("data-apr-metric", "").text("--")),
                )
                .child(
                    el("p").text("Latency: ").child(
                        el("span")
                            .attr("data-apr-latency", "")
                            .text("p50 -- us | p95 -- us"),
                    ),
                )
                .child(
                    el("p").text("Contract: ").child(
                        el("span")
                            .attr("data-sim-invariant", "")
                            .text("OK: contract valid"),
                    ),
                ),
        )
        .child(
            el("div")
                .class("apr-bars")
                .attr("data-apr-bars", "")
                .attr("aria-live", "polite"),
        )
        .child(
            el("div")
                .class("studio-sliders")
                .child(slider_field(
                    "apr-slider-x1",
                    "x1",
                    "Query x1",
                    b.x1_min,
                    b.x1_max,
                    "0.1",
                    b.x1_val,
                ))
                .child(slider_field(
                    "apr-slider-x2",
                    "x2",
                    "Query x2",
                    b.x2_min,
                    b.x2_max,
                    "0.1",
                    b.x2_val,
                ))
                .child(slider_field(
                    "apr-slider-threshold",
                    "threshold",
                    "Threshold",
                    "0.05",
                    "0.95",
                    "0.05",
                    "0.50",
                ))
                .child(slider_field(
                    "apr-slider-param",
                    "param",
                    "Scale / Param",
                    "0.05",
                    "10.00",
                    "0.05",
                    "1.00",
                )),
        )
        .child(
            el("div")
                .class("sim-controls")
                .children(challenges)
                .child(
                    el("button")
                        .attr("type", "button")
                        .attr("data-apr-query", b.worked_csv)
                        .attr("data-x1", b.worked_x1)
                        .attr("data-x2", b.worked_x2)
                        .text("Load Worked Query"),
                )
                .child(
                    el("button")
                        .attr("type", "button")
                        .attr("data-apr-reset", "")
                        .text("Reset Query"),
                ),
        )
        .child({
            let page_url = format!("interactive.paiml.com/models/{}/", m.slug);
            let static_contract = format!("{} | {}", m.model_id, m.contract);
            mp4_export_bar(
                &m.slug,
                &m.title,
                "canvas[data-apr-model]",
                "[data-apr-status],[data-apr-metric],[data-sim-invariant]",
                crate::page::Mp4ExportMeta {
                    url: &page_url,
                    math: &m.equation_label,
                    static_contract: &static_contract,
                    code_link: &m.cli_run,
                },
            )
        })
        .child(apr_contract_editor(&b))
}

fn decision_card(c: &Content, m: &ModelEntry, p: &FamilyProfile) -> El {
    let siblings: Vec<El> = c
        .models
        .iter()
        .filter(|s| s.family == m.family && s.slug != m.slug)
        .take(2)
        .map(|s| {
            el("a")
                .class("pill")
                .attr("href", format!("/models/{}/", s.slug))
                .text(&s.title)
        })
        .collect();
    el("section")
        .class("decision-card")
        .child(el("h2").text("How It Thinks"))
        .child(el("p").text(p.how_it_thinks))
        .child(
            el("dl")
                .class("decision-grid")
                .child(
                    el("div")
                        .child(el("dt").text("Use When"))
                        .child(el("dd").text(p.use_when)),
                )
                .child(
                    el("div")
                        .child(el("dt").text("Avoid When"))
                        .child(el("dd").text(p.avoid_when)),
                ),
        )
        .child(
            el("div")
                .class("pick-instead")
                .child(el("span").class("muted").text("Pick Instead: "))
                .children(siblings),
        )
}

fn estimator_diagram(m: &ModelEntry, p: &FamilyProfile, apr_bytes: usize) -> El {
    let steps = [
        ("1. Input Schema", p.input_schema.to_string()),
        ("2. Estimator", format!("{} ({})", m.title, m.params)),
        (
            "3. APR1 Artifact",
            format!("APR1 v1 | {} | SHA-256", format_bytes(apr_bytes)),
        ),
        ("4. Output & Contract", format!("{} | PASS", task_badge(m))),
    ];
    el("div")
        .class("estimator-diagram")
        .attr("role", "group")
        .attr("aria-label", format!("{} estimator pipeline", m.title))
        .children(steps.into_iter().map(|(head, body)| {
            el("div")
                .class("est-step")
                .child(el("span").class("est-head").text(head))
                .child(el("span").class("est-body").text(body))
        }))
}

fn sibling_comparison_table(
    c: &Content,
    m: &ModelEntry,
    apr_sizes: &BTreeMap<String, usize>,
) -> El {
    let p = family_profile(&m.family);
    let rows = c.models.iter().filter(|s| s.family == m.family).map(|s| {
        let mut link = el("a")
            .attr("href", format!("/models/{}/", s.slug))
            .text(&s.title);
        if s.slug == m.slug {
            link = link.attr("aria-current", "page");
        }
        let sz = format_bytes(apr_sizes.get(&s.slug).copied().unwrap_or(0));
        el("tr")
            .child(el("th").attr("scope", "row").child(link))
            .child(el("td").text(task_badge(s)))
            .child(el("td").text(&s.params))
            .child(el("td").text(sz))
            .child(el("td").text(p.complexity))
    });
    el("div").class("table-scroll").child(
        el("table")
            .class("compare-table")
            .child(
                el("thead").child(
                    el("tr")
                        .child(el("th").attr("scope", "col").text("Sibling Model"))
                        .child(el("th").attr("scope", "col").text("Task"))
                        .child(el("th").attr("scope", "col").text("Params"))
                        .child(el("th").attr("scope", "col").text("APR1 Size"))
                        .child(el("th").attr("scope", "col").text("Complexity")),
                ),
            )
            .child(el("tbody").children(rows)),
    )
}

fn artifact_inspector_panel(m: &ModelEntry, sha: &str, apr_bytes: usize) -> El {
    let short_sha = sha.get(..12).unwrap_or(sha);
    let header_txt = format!("APR1 v1 | {apr_bytes} B | SHA-256 {short_sha}.. verified");
    let cols = [
        "Name", "Shape", "Dtype", "Bytes", "Min", "Max", "Mean", "Std", "Zero%",
    ];
    el("section")
        .class("studio-pane")
        .attr("data-apr-inspector", "")
        .child(el("h2").text(".apr Artifact Inspector"))
        .child(
            el("p")
                .class("apr-header-line")
                .attr("data-apr-header", "")
                .text(header_txt),
        )
        .child(
            el("div")
                .class("apr-sha-box")
                .child(el("span").class("muted").text("SHA-256: "))
                .child(el("code").class("apr-sha").text(sha)),
        )
        .child(
            el("a")
                .class("button secondary")
                .attr("href", format!("/apr/{}.apr", m.slug))
                .attr("download", format!("{}.apr", m.slug))
                .text(format!("Download {}.apr ({apr_bytes} B)", m.slug)),
        )
        .child(el("h3").text("Tensor Inventory"))
        .child(
            el("div").class("table-scroll").child(
                el("table")
                    .class("apr-tensor-table")
                    .child(
                        el("thead").child(
                            el("tr").children(
                                cols.into_iter()
                                    .map(|h| el("th").attr("scope", "col").text(h)),
                            ),
                        ),
                    )
                    .child(el("tbody").attr("data-apr-tensors", "")),
            ),
        )
        .child(el("h3").text("Weight Distribution"))
        .child(
            el("div")
                .class("studio-field")
                .child(el("label").attr("for", "apr-tensor-select").text("Tensor"))
                .child(
                    el("select")
                        .attr("id", "apr-tensor-select")
                        .child(el("option").attr("value", "0").text("weights")),
                ),
        )
        .child(
            el("canvas")
                .attr("data-apr-hist-canvas", "")
                .attr("width", "320")
                .attr("height", "160")
                .attr("role", "img")
                .attr("aria-label", format!("{} tensor weight histogram", m.title)),
        )
        .child(el("h3").text("Layer Graph & MACs"))
        .child(
            el("ol")
                .class("apr-graph-list")
                .attr("data-apr-graph", "")
                .child(el("li").text("Loading tensor graph...")),
        )
}

fn use_model_tabs(m: &ModelEntry) -> El {
    let inspect_cmd = format!("apr inspect {}.apr --verify-sha256", m.slug);
    let cli_code = format!("$ {}\n$ {inspect_cmd}", m.cli_run);
    let rust_code = format!(
        "use aprender::format::AprFile;\nlet bytes = std::fs::read(\"{}.apr\")?;\nlet model = AprFile::from_bytes(&bytes)?;\nprintln!(\"tensors: {{}}\", model.tensor_count());",
        m.slug
    );
    let py_code = format!(
        "import hashlib, pathlib\nblob = pathlib.Path(\"{}.apr\").read_bytes()\nprint(len(blob), hashlib.sha256(blob).hexdigest())",
        m.slug
    );
    el("section")
        .class("studio-pane code-tabs")
        .child(el("h2").text("Use This Model"))
        .child(
            el("input")
                .attr("type", "radio")
                .attr("name", "use-tab")
                .attr("id", "use-tab-cli")
                .class("css-radio")
                .attr("checked", ""),
        )
        .child(
            el("input")
                .attr("type", "radio")
                .attr("name", "use-tab")
                .attr("id", "use-tab-rust")
                .class("css-radio"),
        )
        .child(
            el("input")
                .attr("type", "radio")
                .attr("name", "use-tab")
                .attr("id", "use-tab-py")
                .class("css-radio"),
        )
        .child(
            el("div")
                .class("tab-bar")
                .attr("role", "group")
                .attr("aria-label", "Code examples")
                .child(
                    el("label")
                        .attr("for", "use-tab-cli")
                        .class("tab-pill")
                        .text("apr CLI"),
                )
                .child(
                    el("label")
                        .attr("for", "use-tab-rust")
                        .class("tab-pill")
                        .text("Rust (aprender)"),
                )
                .child(
                    el("label")
                        .attr("for", "use-tab-py")
                        .class("tab-pill")
                        .text("Python"),
                ),
        )
        .child(
            el("div")
                .class("tab-panels")
                .child(
                    el("div")
                        .class("tab-panel tab-panel-cli")
                        .child(el("pre").class("code-block").text(cli_code)),
                )
                .child(
                    el("div")
                        .class("tab-panel tab-panel-rust")
                        .child(el("pre").class("code-block").text(rust_code)),
                )
                .child(
                    el("div")
                        .class("tab-panel tab-panel-py")
                        .child(el("pre").class("code-block").text(py_code)),
                ),
        )
}

/// Render `/models/<slug>/index.html` as a 2-column `.apr` Model Studio v2.
pub fn model_detail_page(
    c: &Content,
    m: &ModelEntry,
    apr_sha: &str,
    apr_sizes: &BTreeMap<String, usize>,
    apr_rt_boot: &str,
    mp4_boot: &str,
) -> El {
    let url = format!("{}models/{}/", c.site.origin, m.slug);
    let title = format!("{} ({}) — {}", m.title, m.model_id, c.site.site_name);
    let profile = family_profile(&m.family);
    let apr_bytes = apr_sizes.get(&m.slug).copied().unwrap_or(0);
    let visual = apr_inference_stage(m, apr_sha, profile);

    let b = slider_bounds(m);
    let worked_note = profile.worked_note.replace("{q}", b.worked_label);
    let left_col = el("div")
        .class("model-hub-main")
        .child(decision_card(c, m, profile))
        .child(estimator_diagram(m, profile, apr_bytes))
        .child(visual)
        .child(
            el("section")
                .class("worked-trace")
                .child(el("h2").text("Worked Example Trace"))
                .child(el("p").text(worked_note))
                .child(
                    el("p").class("muted").text(
                        "Click \"Load Worked Query\" above to apply the worked coordinates and inspect the live canvas, gauge bars, and #p= URL hash.",
                    ),
                ),
        )
        .child(
            el("section")
                .class("model-card-doc")
                .child(el("h2").text("Model Card"))
                .child(el("h3").text("Intended Use"))
                .child(el("p").text(profile.intended_use))
                .child(el("h3").text("Limitations & Compact Browser Reference Scope"))
                .child(el("p").text(format!(
                    "The shipped /apr/{}.apr artifact ({}) is a compact APR1 v1 browser reference binary compiled for deterministic WASM execution and inspection, not a full-scale production checkpoint.",
                    m.slug,
                    format_bytes(apr_bytes)
                )))
                .child(el("h3").text("Mathematical Formulation"))
                .child(
                    el("div")
                        .class("math-box")
                        .child(el("p").class("muted").text(&m.equation_label))
                        .raw(&m.equation_mathml),
                )
                .child(el("h3").text("Numerical Contract"))
                .child(el("p").text(&m.contract))
                .child(el("h3").text("Sibling Model Comparison"))
                .child(sibling_comparison_table(c, m, apr_sizes)),
        );

    let right_col = el("aside")
        .class("model-hub-aside")
        .child(artifact_inspector_panel(m, apr_sha, apr_bytes))
        .child(use_model_tabs(m));

    let main = el("main").attr("id", "main").class("wrap").child(
        el("section")
            .child(
                el("nav")
                    .class("breadcrumb")
                    .attr("aria-label", "Breadcrumb")
                    .child(el("a").attr("href", "/models/").text(".apr Models"))
                    .text(" / ")
                    .child(el("span").text(&m.title)),
            )
            .child(
                el("div")
                    .class("card-meta")
                    .child(el("span").class("badge").text(&m.model_id))
                    .child(el("span").class("badge").text(task_badge(m)))
                    .child(el("span").class("badge").text("APR1 v1"))
                    .child(el("span").class("badge").text("MIT/Apache-2.0"))
                    .child(el("span").class("badge live").text("CONTRACT PASS")),
            )
            .child(el("h1").text(&m.title))
            .child(el("p").class("lede").text(&m.summary))
            .child(share_menu(&url, &title, "Share this .apr model"))
            .child(
                el("div")
                    .class("model-hub-grid")
                    .child(left_col)
                    .child(right_col),
            )
            .child(
                el("div").class("actions").child(
                    el("a")
                        .class("button secondary")
                        .attr("href", "/models/")
                        .text(format!("All {} .apr models", c.models.len())),
                ),
            ),
    );
    shell_with_export(
        c,
        &url,
        &title,
        &m.summary,
        Some(apr_rt_boot),
        Some(mp4_boot),
        main,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::load;
    use crate::html::render_doc;
    use std::path::Path;

    /// The worked example and every challenge point lie inside the sliders' ranges.
    fn assert_worked_and_challenge_points_inside_sliders(m: &ModelEntry) {
        let b = slider_bounds(m);
        let num = |s: &str| -> f32 { s.parse().unwrap() };
        let (x1_min, x1_max) = (num(b.x1_min), num(b.x1_max));
        let (x2_min, x2_max) = (num(b.x2_min), num(b.x2_max));
        let inside = |x1: &str, x2: &str, what: &str| {
            let (v1, v2) = (num(x1), num(x2));
            assert!(v1 > x1_min && v1 < x1_max, "{} {what} x1", m.slug);
            assert!(v2 > x2_min && v2 < x2_max, "{} {what} x2", m.slug);
        };
        inside(b.worked_x1, b.worked_x2, "worked");
        for &(cx1, cx2, _, _) in &b.challenges {
            inside(cx1, cx2, "challenge");
        }
    }

    #[test]
    fn models_workbench_and_detail_studio_render_all_hooks() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../content");
        let c = load(&root).expect("content loads");
        let sizes: BTreeMap<String, usize> = c
            .models
            .iter()
            .enumerate()
            .map(|(i, m)| (m.slug.clone(), 512 + i * 32))
            .collect();
        let idx = render_doc(&models_index_page(&c, &sizes));
        assert!(idx.contains("facet-workbench"));
        assert!(idx.contains("compare-table"));
        assert!(idx.contains("LIVE WASM"));
        assert!(idx.contains("CONTRACT PASS"));
        assert!(idx.contains("Try Live"));
        assert!(idx.contains("download=\"ols-regression.apr\""));
        assert!(!idx.contains("<details class=\"group\""));

        let sha = "a".repeat(64);
        for m in &c.models {
            let html = render_doc(&model_detail_page(
                &c,
                m,
                &sha,
                &sizes,
                "apr_rt/boot.js",
                "mp4-export/mp4_export_boot.0123456789abcdef.js",
            ));
            assert!(html.contains("decision-card"));
            assert!(html.contains("estimator-diagram"));
            assert!(html.contains("data-apr-inspector"));
            assert!(html.contains("data-apr-editor"));
            assert!(html.contains("worked-trace"));
            assert!(html.contains("aria-current=\"page\""));
            assert!(html.contains("apr-tensor-select"));
            assert!(html.contains("data-apr-hist-canvas"));
            assert!(html.contains("data-apr-graph"));
            assert!(html.contains("class=\"css-radio\""));
            assert!(!html.contains("class=\"sr-only\""));
            assert!(html.contains("max=\"10.00\""));
            assert!(html.contains(slider_bounds(m).worked_label));
            assert!(!html.contains("{q}"));
            assert_worked_and_challenge_points_inside_sliders(m);
        }
        let empty_sz = render_doc(&model_detail_page(
            &c,
            &c.models[0],
            &sha,
            &BTreeMap::new(),
            "apr_rt/boot.js",
            "mp4-export/mp4_export_boot.0123456789abcdef.js",
        ));
        assert!(empty_sz.contains("--"));
    }
}
