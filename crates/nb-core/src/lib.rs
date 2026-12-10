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

#[cfg(feature = "pack01")]
pub mod n01_anscombe;
#[cfg(feature = "pack05")]
pub mod n02_cpi_stl;
#[cfg(feature = "pack02")]
pub mod n03_bias_variance;
#[cfg(feature = "pack04")]
pub mod n04_roc_pr_drift;
#[cfg(feature = "pack03")]
pub mod n05_rnaseq_volcano;
#[cfg(feature = "pack06")]
pub mod n06_bio_align;
#[cfg(feature = "pack07")]
pub mod n07_bayesian_ab;
#[cfg(feature = "pack08")]
pub mod n08_survival;
#[cfg(feature = "pack09")]
pub mod n09_resampling;
#[cfg(feature = "pack10")]
pub mod n10_power;
#[cfg(feature = "n11-n14")]
pub mod n11_n14;
#[cfg(feature = "pack11")]
pub mod n11_pca;
#[cfg(feature = "pack12")]
pub mod n12_kmeans;
#[cfg(feature = "pack13")]
pub mod n13_optimizers;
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
#[cfg(any(
    feature = "pack07",
    feature = "pack08",
    feature = "pack09",
    feature = "pack10"
))]
pub mod stat_lab;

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
    #[cfg(feature = "pack07")]
    N07BayesianAb,
    #[cfg(feature = "pack08")]
    N08Survival,
    #[cfg(feature = "pack09")]
    N09Resampling,
    #[cfg(feature = "pack10")]
    N10Power,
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
    #[cfg(feature = "pack01")]
    NotebookMeta {
        id: NotebookId::N01Anscombe,
        code: "N01",
        preset: "anscombe_simpson_paradox",
        slug: "anscombe-simpson-paradox",
        title: "Anscombe's Quartet & UC Berkeley Simpson's Paradox",
        seed: 1973,
        rows: 44,
        default_spec: "view=0\noutlier_y3=12.74\ndept_a_weight=1.00",
        eval: eval_n01,
    },
    #[cfg(feature = "pack05")]
    NotebookMeta {
        id: NotebookId::N02CpiStl,
        code: "N02",
        preset: "bls_cpi_seasonal_decomposition",
        slug: "bls-cpi-seasonal-decomposition",
        title: "BLS CPI-U (CUUR0000SA0) ln(CPI) LOESS-STL Decomposition",
        seed: 1983,
        rows: n02_cpi_stl::BLS_CPI_U.len(),
        default_spec: "start_year=1950\nend_year=2024\nperiod=10\ntrend_win=15\ncpi_scale=1.00",
        eval: eval_n02,
    },
    #[cfg(feature = "pack02")]
    NotebookMeta {
        id: NotebookId::N03BiasVariance,
        code: "N03",
        preset: "bias_variance_regularization",
        slug: "bias-variance-regularization",
        title: "Bias-Variance Tradeoff & Ridge/Lasso Regularization",
        seed: 2025,
        rows: 40,
        default_spec: "degree=5\nlambda=0.0500\nnoise_std=0.25\nmodel=0",
        eval: eval_n03,
    },
    #[cfg(feature = "pack04")]
    NotebookMeta {
        id: NotebookId::N04RocPrDrift,
        code: "N04",
        preset: "roc_pr_calibration_drift",
        slug: "roc-pr-calibration-drift",
        title: "ROC/PR Curves, Equal-Mass Calibration (ECE) & PSI Drift",
        seed: 2026,
        rows: 200,
        default_spec: "drift_shift=0.45\ntemp_scale=1.35\nbins=10\npos_rate=0.35",
        eval: eval_n04,
    },
    #[cfg(feature = "pack03")]
    NotebookMeta {
        id: NotebookId::N05RnaseqVolcano,
        code: "N05",
        preset: "rnaseq_volcano_differential_expr",
        slug: "rnaseq-volcano-differential-expr",
        title: "RNA-seq Differential Expression & BH-FDR Volcano Plot",
        seed: 2014,
        rows: n05_rnaseq_volcano::AIRWAY_GENES.len(),
        default_spec: "lfc_thresh=1.00\nfdr_alpha=0.0500\nmin_base_mean=10.00",
        eval: eval_n05,
    },
    #[cfg(feature = "pack06")]
    NotebookMeta {
        id: NotebookId::N06BioAlign,
        code: "N06",
        preset: "protein_kmer_gc_alignment",
        slug: "protein-kmer-gc-alignment",
        title: "HBB RefSeq GC%/k-mers, Kyte-Doolittle & BLOSUM62 Gotoh SW",
        seed: 1992,
        rows: 147,
        default_spec: "view=0\nkd_window=9\nkmer_k=3\ngap_open=10\ngap_extend=1",
        eval: eval_n06,
    },
    #[cfg(feature = "pack07")]
    NotebookMeta {
        id: NotebookId::N07BayesianAb,
        code: "N07",
        preset: "bayesian_ab_beta_binomial",
        slug: "bayesian-ab-beta-binomial",
        title: "Bayesian A/B Testing & Beta-Binomial Credible Intervals",
        seed: n07_bayesian_ab::SEED,
        rows: n07_bayesian_ab::DAYS,
        default_spec: "rate_a=0.10\nrate_b=0.15\nvisitors=40\nprior=0",
        eval: n07_bayesian_ab::eval,
    },
    #[cfg(feature = "pack08")]
    NotebookMeta {
        id: NotebookId::N08Survival,
        code: "N08",
        preset: "kaplan_meier_logrank_survival",
        slug: "kaplan-meier-logrank-survival",
        title: "Kaplan-Meier Survival Curves & Log-Rank Test",
        seed: 1963,
        rows: n08_survival::ROWS,
        default_spec: "horizon=35\nalpha=0.05\nweight=0",
        eval: n08_survival::eval,
    },
    #[cfg(feature = "pack09")]
    NotebookMeta {
        id: NotebookId::N09Resampling,
        code: "N09",
        preset: "bootstrap_permutation_ci",
        slug: "bootstrap-permutation-ci",
        title: "Bootstrap Intervals & Permutation Tests",
        seed: n09_resampling::SEED,
        rows: n09_resampling::ROWS,
        default_spec: "shift=3.00\nreps=1000\nlevel=0.95\nstat=0",
        eval: n09_resampling::eval,
    },
    #[cfg(feature = "pack10")]
    NotebookMeta {
        id: NotebookId::N10Power,
        code: "N10",
        preset: "power_analysis_mde_curves",
        slug: "power-analysis-mde-curves",
        title: "Statistical Power, Sample Size & Minimum Detectable Effect",
        seed: 1988,
        rows: n10_power::ROWS,
        default_spec: "effect=0.50\nn=80\nalpha=0.05\ntarget=0.80\ntails=2",
        eval: n10_power::eval,
    },
    #[cfg(feature = "pack11")]
    NotebookMeta {
        id: NotebookId::N11Pca,
        code: "N11",
        preset: "pca_scree_loadings_biplot",
        slug: "pca-scree-loadings-biplot",
        title: "Principal Component Analysis: Scree Plot, Loadings & Biplot",
        seed: 1901,
        rows: n11_pca::ROWS,
        default_spec: "scale=0\nunit=3.00\nnoise=0.50\ntilt=0",
        eval: n11_pca::eval,
    },
    #[cfg(feature = "pack12")]
    NotebookMeta {
        id: NotebookId::N12Kmeans,
        code: "N12",
        preset: "kmeans_elbow_silhouette_drift",
        slug: "kmeans-elbow-silhouette-drift",
        title: "K-Means Clustering: Elbow & Silhouette",
        seed: 1957,
        rows: n12_kmeans::ROWS,
        default_spec: "k=3\ninit=0\nspread=0.80\nshift=0.00",
        eval: n12_kmeans::eval,
    },
    #[cfg(feature = "pack13")]
    NotebookMeta {
        id: NotebookId::N13Optimizers,
        code: "N13",
        preset: "gradient_descent_momentum_adam",
        slug: "gradient-descent-momentum-adam",
        title: "Gradient Descent, Nesterov Momentum & Adam",
        seed: 1960,
        rows: n13_optimizers::STEPS,
        default_spec: "surface=0\nkappa=50\nstep=1.00\nmomentum=0.90\nadam=0.10",
        eval: n13_optimizers::eval,
    },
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

impl NotebookId {
    fn meta(self) -> &'static NotebookMeta {
        REGISTRY
            .iter()
            .find(|m| m.id == self)
            .unwrap_or(&REGISTRY[0])
    }

    /// Parse from DOM `data-notebook-preset`, slug, or code attribute.
    pub fn from_attr(raw: &str) -> Option<Self> {
        let key = raw.trim();
        REGISTRY
            .iter()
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
}
