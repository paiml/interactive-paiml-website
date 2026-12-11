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
pub mod n20_needleman_wunsch;
pub mod n21_did;
pub mod n22_propensity_ipw;
pub mod n23_acf_pacf;
pub mod n24_pinball;
pub mod n25_shapley;
pub mod n26_bandit;
pub mod n27_upgma;
pub mod n28_pwm;
pub mod n29_sir;
pub mod n30_gsea;
pub mod stat_lab;
pub mod stat_plot;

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
    "pack10", n10_power, N10Power, "N10", "power_analysis_mde_curves", "power-analysis-mde-curves", "Statistical Power, Sample Size & Minimum Detectable Effect", 1988, n10_power::ROWS, "effect=0.50\nn=80\nalpha=0.05\ntarget=0.80\ntails=2", n10_power::eval;
    "pack08", n08_survival, N08Survival, "N08", "kaplan_meier_logrank_survival", "kaplan-meier-logrank-survival", "Kaplan-Meier Survival Curves & Log-Rank Test", 1963, n08_survival::ROWS, "horizon=35\nalpha=0.05\nweight=0", n08_survival::eval;
    "pack07", n07_bayesian_ab, N07BayesianAb, "N07", "bayesian_ab_beta_binomial", "bayesian-ab-beta-binomial", "Bayesian A/B Testing & Beta-Binomial Credible Intervals", 2007, n07_bayesian_ab::DAYS, "rate_a=0.10\nrate_b=0.15\nvisitors=40\nprior=0", n07_bayesian_ab::eval;
    "pack09", n09_resampling, N09Resampling, "N09", "bootstrap_permutation_ci", "bootstrap-permutation-ci", "Nonparametric Bootstrap & Exact Permutation Confidence Intervals", n09_resampling::SEED, n09_resampling::ROWS, "shift=3.00\nreps=1000\nlevel=0.95\nstat=0", n09_resampling::eval;
    "pack11", n11_pca, N11Pca, "N11", "pca_scree_loadings_biplot", "pca-scree-loadings-biplot", "Principal Component Analysis: Scree Plot, Loadings & Biplot", 1901, n11_pca::ROWS, "scale=0\nunit=3.00\nnoise=0.50\ntilt=0", n11_pca::eval;
    "pack12", n12_kmeans, N12Kmeans, "N12", "kmeans_elbow_silhouette_drift", "kmeans-elbow-silhouette-drift", "K-Means Clustering: Elbow & Silhouette", 1957, n12_kmeans::ROWS, "k=3\ninit=0\nspread=0.80\nshift=0.00", n12_kmeans::eval;
    "pack13", n13_optimizers, N13Optimizers, "N13", "gradient_descent_momentum_adam", "gradient-descent-momentum-adam", "Gradient Descent, Nesterov Momentum & Adam", 1960, n13_optimizers::STEPS, "surface=0\nkappa=50\nstep=1.00\nmomentum=0.90\nadam=0.10", n13_optimizers::eval;
    "pack14", n14_conformal, N14Conformal, "N14", "conformal_prediction_intervals", "conformal-prediction-intervals", "Split Conformal Prediction Intervals", 2005, n14_conformal::ROWS, "alpha=0.10\ncalib=60\nnoise=0.30\nmethod=0\nshift=0.00", n14_conformal::eval;
    "pack15", n15_cart_pruning, N15CartPruning, "N15", "decision_tree_gini_entropy_pruning", "decision-tree-gini-entropy-pruning", "CART Gini vs Entropy Splits & Cost-Complexity Pruning", n15_cart_pruning::SEED, n15_cart_pruning::TRAIN_ROWS, "criterion=0\nmax_depth=6\nalpha=0.020\nflip=0.15", n15_cart_pruning::eval;
    "pack16", n16_logistic_platt, N16LogisticPlatt, "N16", "logistic_log_loss_calibration", "logistic-log-loss-calibration", "IRLS Logistic Regression, Log-Loss & Platt Scaling", n16_logistic_platt::SEED, n16_logistic_platt::TRAIN_ROWS, "sharpen=3.00\ncal_shift=0.00\nslope=1.50\nview=0", n16_logistic_platt::eval;
    "pack17", n17_michaelis_menten, N17MichaelisMenten, "N17", "michaelis_menten_enzyme_kinetics", "michaelis-menten-enzyme-kinetics", "Michaelis-Menten Enzyme Kinetics & Lineweaver-Burk Residuals", 1974, n17_michaelis_menten::TREATED.len(), "state=0\nlow_scale=1.00\nmin_conc=0.00\nview=0", n17_michaelis_menten::eval;
    "pack18", n18_drift, N18Drift, "N18", "hardy_weinberg_wright_fisher_drift", "hardy-weinberg-wright-fisher-drift", "Hardy-Weinberg Equilibrium & Wright-Fisher Genetic Drift", n18_drift::SEED, n18_drift::POPULATIONS, "middle=138\npop_size=50\ngenerations=40\nadvantage=0.00\nview=0", n18_drift::eval;
    "pack19", n19_codon_rscu, N19CodonRscu, "N19", "codon_usage_rscu_bias", "codon-usage-rscu-bias", "Relative Synonymous Codon Usage (RSCU) & Effective Number of Codons", n19_codon_rscu::SEED, n19_codon_rscu::ROWS, "gc3=0.00", n19_codon_rscu::eval;
}

#[cfg(feature = "n11-n14")]
pub mod n11_n14;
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
    #[cfg(feature = "pack10")]
    N10Power,
    #[cfg(feature = "pack08")]
    N08Survival,
    #[cfg(feature = "pack07")]
    N07BayesianAb,
    #[cfg(feature = "pack09")]
    N09Resampling,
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
    #[cfg(feature = "pack19")]
    N19CodonRscu,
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

fn registry() -> impl Iterator<Item = &'static NotebookMeta> {
    MACRO_REGISTRY.iter()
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
            NotebookId::N19CodonRscu,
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
        assert_eq!(registry().next().unwrap().id, NotebookId::N01Anscombe);
        for id in [
            NotebookId::N01Anscombe,
            NotebookId::N02CpiStl,
            NotebookId::N03BiasVariance,
            NotebookId::N04RocPrDrift,
            NotebookId::N05RnaseqVolcano,
            NotebookId::N06BioAlign,
            NotebookId::N10Power,
            NotebookId::N11Pca,
            NotebookId::N12Kmeans,
            NotebookId::N13Optimizers,
            NotebookId::N14Conformal,
            NotebookId::N15CartPruning,
            NotebookId::N16LogisticPlatt,
            NotebookId::N17MichaelisMenten,
            NotebookId::N18Drift,
            NotebookId::N19CodonRscu,
        ] {
            assert_eq!(NotebookId::from_attr(id.slug()), Some(id));
            assert_eq!(NotebookId::from_attr(id.meta().code), Some(id));
            assert_eq!(NotebookId::from_attr(id.meta().preset), Some(id));
        }
    }
}
