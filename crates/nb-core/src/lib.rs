//! Zero-dependency Sovereign Notebook engine (`nb-core`):
//! reactive DAG, order-independent ChaCha8 per-cell PRNG, canonical `.apr-nb.json` & `.ipynb`,
//! and feature-gated kernels for Packs 01 (`N01-N02`), 02 (`N03-N04`), and 03 (`N05-N06`).

pub mod colab;
pub mod crypto;
pub mod dag;
pub mod export;
pub mod fmt;
pub mod keys;
pub mod markdown;

#[cfg(all(target_arch = "wasm32", feature = "web"))]
pub mod web_dom;
#[cfg(all(target_arch = "wasm32", feature = "web"))]
pub mod web_render;

/// Declarative registration: one sorted line per notebook declares its module
/// (`pub mod $m`, gated by `$feat`) and its `MACRO_REGISTRY` entry.
macro_rules! register_notebooks {
    ($($feat:literal, $m:ident, $id:ident, $code:literal, $preset:literal, $slug:literal, $title:literal, $seed:expr, $rows:expr, $spec:literal, $eval:path;)*) => {
        $(
            #[cfg(feature = $feat)]
            pub mod $m;
        )*

        const MACRO_REGISTRY: &[NotebookMeta] = &[
            $(
                #[cfg(feature = $feat)]
                NotebookMeta {
                    id: NotebookId::$id,
                    code: $code,
                    preset: $preset,
                    slug: $slug,
                    title: $title,
                    seed: $seed,
                    rows: $rows,
                    default_spec: $spec,
                    eval: $eval,
                },
            )*
        ];
    };
}

register_notebooks! {
    "pack01", n01_anscombe, N01Anscombe, "N01", "anscombe_simpson_paradox", "anscombe-simpson-paradox", "Anscombe's Quartet & UC Berkeley Simpson's Paradox", 1973, 44, "view=0\noutlier_y3=12.74\ndept_a_weight=1.00", eval_n01;
    "pack05", n02_cpi_stl, N02CpiStl, "N02", "bls_cpi_seasonal_decomposition", "bls-cpi-seasonal-decomposition", "BLS CPI-U (CUUR0000SA0) ln(CPI) LOESS-STL Decomposition", 1983, n02_cpi_stl::BLS_CPI_U.len(), "start_year=1950\nend_year=2024\nperiod=10\ntrend_win=15\ncpi_scale=1.00", eval_n02;
    "pack02", n03_bias_variance, N03BiasVariance, "N03", "bias_variance_regularization", "bias-variance-regularization", "Bias-Variance Tradeoff & Ridge/Lasso Regularization", 2025, 40, "degree=5\nlambda=0.0500\nnoise_std=0.25\nmodel=0", eval_n03;
    "pack04", n04_roc_pr_drift, N04RocPrDrift, "N04", "roc_pr_calibration_drift", "roc-pr-calibration-drift", "ROC/PR Curves, Equal-Mass Calibration (ECE) & PSI Drift", 2026, 200, "drift_shift=0.45\ntemp_scale=1.35\nbins=10\npos_rate=0.35", eval_n04;
    "pack03", n05_rnaseq_volcano, N05RnaseqVolcano, "N05", "rnaseq_volcano_differential_expr", "rnaseq-volcano-differential-expr", "RNA-seq Differential Expression & BH-FDR Volcano Plot", 2014, n05_rnaseq_volcano::AIRWAY_GENES.len(), "lfc_thresh=1.00\nfdr_alpha=0.0500\nmin_base_mean=10.00", eval_n05;
    "pack06", n06_bio_align, N06BioAlign, "N06", "protein_kmer_gc_alignment", "protein-kmer-gc-alignment", "HBB RefSeq GC%/k-mers, Kyte-Doolittle & BLOSUM62 Gotoh SW", 1992, 147, "view=0\nkd_window=9\nkmer_k=3\ngap_open=10\ngap_extend=1", eval_n06;
    "pack11", n11_pca, N11Pca, "N11", "pca_scree_loadings_biplot", "pca-scree-loadings-biplot", "Principal Component Analysis: Scree Plot, Loadings & Biplot", 1901, n11_pca::ROWS, "scale=0\nunit=3.00\nnoise=0.50\ntilt=0", n11_pca::eval;
    "pack12", n12_kmeans, N12Kmeans, "N12", "kmeans_elbow_silhouette_drift", "kmeans-elbow-silhouette-drift", "K-Means Clustering: Elbow & Silhouette", 1957, n12_kmeans::ROWS, "k=3\ninit=0\nspread=0.80\nshift=0.00", n12_kmeans::eval;
    "pack13", n13_optimizers, N13Optimizers, "N13", "gradient_descent_momentum_adam", "gradient-descent-momentum-adam", "Gradient Descent, Nesterov Momentum & Adam", 1960, n13_optimizers::STEPS, "surface=0\nkappa=50\nstep=1.00\nmomentum=0.90\nadam=0.10", n13_optimizers::eval;
}

#[cfg(feature = "n11-n14")]
pub mod n11_n14;
#[cfg(feature = "pack14")]
pub mod n14_conformal;
#[cfg(feature = "pack15")]
pub mod n15_cart_pruning;
#[cfg(feature = "pack16")]
pub mod n16_logistic_platt;
#[cfg(feature = "pack17")]
pub mod n17_michaelis_menten;
#[cfg(feature = "pack18")]
pub mod n18_drift;
#[cfg(feature = "kit")]
pub mod nb_kit;

use gg_core::PlotIr;

/// Identifier for Wave-1 notebooks across Packs 01-03.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotebookId {
    #[cfg(feature = "pack01")]
    N01Anscombe,
    #[cfg(feature = "pack05")]
    N02CpiStl,
    #[cfg(feature = "pack02")]
    N03BiasVariance,
    #[cfg(feature = "pack04")]
    N04RocPrDrift,
    #[cfg(feature = "pack03")]
    N05RnaseqVolcano,
    #[cfg(feature = "pack06")]
    N06BioAlign,
    #[cfg(feature = "pack11")]
    N11Pca,
    #[cfg(feature = "pack12")]
    N12Kmeans,
    #[cfg(feature = "pack13")]
    N13Optimizers,
    #[cfg(feature = "pack14")]
    N14Conformal,
    #[cfg(feature = "pack15")]
    N15CartPruning,
    #[cfg(feature = "pack16")]
    N16LogisticPlatt,
    #[cfg(feature = "pack17")]
    N17MichaelisMenten,
    #[cfg(feature = "pack18")]
    N18Drift,
}

type EvalFn = fn(&str, &dag::SelectionMask, f64, f64) -> Result<NotebookFrame, String>;

struct NotebookMeta {
    id: NotebookId,
    code: &'static str,
    preset: &'static str,
    slug: &'static str,
    title: &'static str,
    seed: u64,
    rows: usize,
    default_spec: &'static str,
    eval: EvalFn,
}

const REGISTRY: &[NotebookMeta] = &[
    #[cfg(feature = "pack14")]
    NotebookMeta {
        id: NotebookId::N14Conformal,
        code: "N14",
        preset: "conformal_prediction_intervals",
        slug: "conformal-prediction-intervals",
        title: "Split Conformal Prediction Intervals",
        seed: 2005,
        rows: n14_conformal::ROWS,
        default_spec: "alpha=0.10\ncalib=60\nnoise=0.30\nmethod=0\nshift=0.00",
        eval: n14_conformal::eval,
    },
    #[cfg(feature = "pack15")]
    NotebookMeta {
        id: NotebookId::N15CartPruning,
        code: "N15",
        preset: "decision_tree_gini_entropy_pruning",
        slug: "decision-tree-gini-entropy-pruning",
        title: "CART Gini vs Entropy Splits & Cost-Complexity Pruning",
        seed: n15_cart_pruning::SEED,
        rows: n15_cart_pruning::TRAIN_ROWS,
        default_spec: "criterion=0\nmax_depth=6\nalpha=0.020\nflip=0.15",
        eval: n15_cart_pruning::eval,
    },
    #[cfg(feature = "pack16")]
    NotebookMeta {
        id: NotebookId::N16LogisticPlatt,
        code: "N16",
        preset: "logistic_log_loss_calibration",
        slug: "logistic-log-loss-calibration",
        title: "IRLS Logistic Regression, Log-Loss & Platt Scaling",
        seed: n16_logistic_platt::SEED,
        rows: n16_logistic_platt::TRAIN_ROWS,
        default_spec: "sharpen=3.00\ncal_shift=0.00\nslope=1.50\nview=0",
        eval: n16_logistic_platt::eval,
    },
    #[cfg(feature = "pack17")]
    NotebookMeta {
        id: NotebookId::N17MichaelisMenten,
        code: "N17",
        preset: "michaelis_menten_enzyme_kinetics",
        slug: "michaelis-menten-enzyme-kinetics",
        title: "Michaelis-Menten Enzyme Kinetics & Lineweaver-Burk Residuals",
        seed: 1974,
        rows: n17_michaelis_menten::TREATED.len(),
        default_spec: "state=0\nlow_scale=1.00\nmin_conc=0.00\nview=0",
        eval: n17_michaelis_menten::eval,
    },
    #[cfg(feature = "pack18")]
    NotebookMeta {
        id: NotebookId::N18Drift,
        code: "N18",
        preset: "hardy_weinberg_wright_fisher_drift",
        slug: "hardy-weinberg-wright-fisher-drift",
        title: "Hardy-Weinberg Equilibrium & Wright-Fisher Genetic Drift",
        seed: n18_drift::SEED,
        rows: n18_drift::POPULATIONS,
        default_spec: "middle=138\npop_size=50\ngenerations=40\nadvantage=0.00\nview=0",
        eval: n18_drift::eval,
    },
];

fn registry() -> impl Iterator<Item = &'static NotebookMeta> {
    MACRO_REGISTRY.iter().chain(REGISTRY.iter())
}

impl NotebookId {
    fn meta(self) -> &'static NotebookMeta {
        registry()
            .find(|m| m.id == self)
            .unwrap_or(registry().next().expect("registry is not empty"))
    }

    /// Parse from DOM `data-notebook-preset`, slug, or code attribute.
    pub fn from_attr(raw: &str) -> Option<Self> {
        let key = raw.trim();
        registry()
            .find(|m| m.preset == key || m.slug == key || m.code == key)
            .map(|m| m.id)
    }

    /// Canonical route slug.
    pub fn slug(self) -> &'static str {
        self.meta().slug
    }

    /// Canonical notebook display title.
    pub fn title(self) -> &'static str {
        self.meta().title
    }

    /// Deterministic default seed.
    pub fn seed(self) -> u64 {
        self.meta().seed
    }

    /// Default row count for brush `SelectionMask`.
    pub fn row_count(self) -> usize {
        self.meta().rows
    }

    /// Default parameter spec string.
    pub fn default_spec(self) -> String {
        self.meta().default_spec.to_string()
    }
}

/// Unified evaluation output rendered by `nb-pack-*-web`.
#[derive(Clone, Debug, Default)]
pub struct NotebookFrame {
    pub plot: PlotIr,
    pub table_headers: Vec<String>,
    pub table_rows: Vec<Vec<String>>,
    pub assertion_ok: bool,
    pub assertion_msg: String,
    pub telemetry: String,
    pub canonical_spec: String,
    pub heatmap_rgba: Option<(u32, u32, Vec<u8>)>,
}

#[cfg(feature = "pack01")]
fn eval_n01(spec: &str, sel: &dag::SelectionMask, w: f64, h: f64) -> Result<NotebookFrame, String> {
    let params = n01_anscombe::N01Params::parse(spec)?;
    let ev = n01_anscombe::evaluate(params, sel, w, h);
    Ok(NotebookFrame {
        plot: ev.plot,
        table_headers: ev.table_headers,
        table_rows: ev.table_rows,
        assertion_ok: ev.assertion_ok,
        assertion_msg: ev.assertion_msg,
        telemetry: ev.telemetry,
        canonical_spec: params.to_spec_string(),
        heatmap_rgba: None,
    })
}

#[cfg(feature = "pack05")]
fn eval_n02(spec: &str, sel: &dag::SelectionMask, w: f64, h: f64) -> Result<NotebookFrame, String> {
    let params = n02_cpi_stl::N02Params::parse(spec)?;
    let ev = n02_cpi_stl::evaluate(params, sel, w, h);
    Ok(NotebookFrame {
        plot: ev.plot,
        table_headers: ev.table_headers,
        table_rows: ev.table_rows,
        assertion_ok: ev.assertion_ok,
        assertion_msg: ev.assertion_msg,
        telemetry: ev.telemetry,
        canonical_spec: params.to_spec_string(),
        heatmap_rgba: None,
    })
}

#[cfg(feature = "pack02")]
fn eval_n03(spec: &str, sel: &dag::SelectionMask, w: f64, h: f64) -> Result<NotebookFrame, String> {
    let params = n03_bias_variance::N03Params::parse(spec)?;
    let ev = n03_bias_variance::evaluate(params, sel, w, h);
    Ok(NotebookFrame {
        plot: ev.plot,
        table_headers: ev.table_headers,
        table_rows: ev.table_rows,
        assertion_ok: ev.assertion_ok,
        assertion_msg: ev.assertion_msg,
        telemetry: ev.telemetry,
        canonical_spec: params.to_spec_string(),
        heatmap_rgba: None,
    })
}

#[cfg(feature = "pack04")]
fn eval_n04(spec: &str, sel: &dag::SelectionMask, w: f64, h: f64) -> Result<NotebookFrame, String> {
    let params = n04_roc_pr_drift::N04Params::parse(spec)?;
    let ev = n04_roc_pr_drift::evaluate(params, sel, w, h);
    Ok(NotebookFrame {
        plot: ev.plot,
        table_headers: ev.table_headers,
        table_rows: ev.table_rows,
        assertion_ok: ev.assertion_ok,
        assertion_msg: ev.assertion_msg,
        telemetry: ev.telemetry,
        canonical_spec: params.to_spec_string(),
        heatmap_rgba: None,
    })
}

#[cfg(feature = "pack03")]
fn eval_n05(spec: &str, sel: &dag::SelectionMask, w: f64, h: f64) -> Result<NotebookFrame, String> {
    let params = n05_rnaseq_volcano::N05Params::parse(spec)?;
    let ev = n05_rnaseq_volcano::evaluate(params, sel, w, h);
    Ok(NotebookFrame {
        plot: ev.plot,
        table_headers: ev.table_headers,
        table_rows: ev.table_rows,
        assertion_ok: ev.assertion_ok,
        assertion_msg: ev.assertion_msg,
        telemetry: ev.telemetry,
        canonical_spec: params.to_spec_string(),
        heatmap_rgba: None,
    })
}

#[cfg(feature = "pack06")]
fn eval_n06(spec: &str, sel: &dag::SelectionMask, w: f64, h: f64) -> Result<NotebookFrame, String> {
    let params = n06_bio_align::N06Params::parse(spec)?;
    let ev = n06_bio_align::evaluate(params, sel, w, h);
    Ok(NotebookFrame {
        plot: ev.plot,
        table_headers: ev.table_headers,
        table_rows: ev.table_rows,
        assertion_ok: ev.assertion_ok,
        assertion_msg: ev.assertion_msg,
        telemetry: ev.telemetry,
        canonical_spec: params.to_spec_string(),
        heatmap_rgba: ev.heatmap_rgba,
    })
}

/// Evaluate any enabled notebook from raw `key=val` spec, selection bitset, and CSS viewport.
pub fn evaluate_notebook(
    id: NotebookId,
    spec: &str,
    selection: &dag::SelectionMask,
    width: f64,
    height: f64,
) -> Result<NotebookFrame, String> {
    (id.meta().eval)(spec, selection, width, height)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unified_notebook_dispatch_covers_n01_through_n06() {
        assert_eq!(NotebookId::from_attr("N01"), Some(NotebookId::N01Anscombe));
        assert_eq!(NotebookId::from_attr("N02"), Some(NotebookId::N02CpiStl));
        assert_eq!(
            NotebookId::from_attr("N03"),
            Some(NotebookId::N03BiasVariance)
        );
        assert_eq!(
            NotebookId::from_attr("N04"),
            Some(NotebookId::N04RocPrDrift)
        );
        assert_eq!(
            NotebookId::from_attr("N05"),
            Some(NotebookId::N05RnaseqVolcano)
        );
        assert_eq!(NotebookId::from_attr("N06"), Some(NotebookId::N06BioAlign));
        assert_eq!(NotebookId::from_attr("unknown"), None);

        for id in [
            NotebookId::N01Anscombe,
            NotebookId::N02CpiStl,
            NotebookId::N03BiasVariance,
            NotebookId::N04RocPrDrift,
            NotebookId::N05RnaseqVolcano,
            NotebookId::N06BioAlign,
            NotebookId::N15CartPruning,
            NotebookId::N16LogisticPlatt,
            NotebookId::N17MichaelisMenten,
            NotebookId::N18Drift,
        ] {
            assert!(!id.slug().is_empty());
            assert!(!id.title().is_empty());
            assert!(id.seed() > 0);
            let sel = dag::SelectionMask::all_selected(id.row_count());
            let frame = evaluate_notebook(id, &id.default_spec(), &sel, 640.0, 360.0).unwrap();
            assert!(frame.assertion_ok);
            assert!(!frame.plot.to_svg().is_empty());
            assert!(!frame.table_headers.is_empty());
            assert!(!frame.telemetry.is_empty());
        }
    }

    #[test]
    fn macro_registered_notebooks_round_trip_and_keep_main_order() {
        assert_eq!(
            registry().next().map(|m| m.id),
            Some(NotebookId::N01Anscombe)
        );
        for id in [
            NotebookId::N01Anscombe,
            NotebookId::N02CpiStl,
            NotebookId::N03BiasVariance,
            NotebookId::N04RocPrDrift,
            NotebookId::N05RnaseqVolcano,
            NotebookId::N06BioAlign,
            NotebookId::N11Pca,
            NotebookId::N12Kmeans,
            NotebookId::N13Optimizers,
        ] {
            assert_eq!(NotebookId::from_attr(id.slug()), Some(id));
            assert_eq!(NotebookId::from_attr(id.meta().code), Some(id));
            assert_eq!(NotebookId::from_attr(id.meta().preset), Some(id));
            assert_eq!(id.meta().id, id);
        }
    }
}
