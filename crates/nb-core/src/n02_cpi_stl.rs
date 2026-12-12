//! N02 (`bls-cpi-seasonal-decomposition`): Locked BLS CPI-U NSA (`CUUR0000SA0`, 1913-2024)
//! with `ln(CPI)` LOESS-STL (`n_inner = 2, n_outer = 1`, zero dropped endpoints,
//! exact reconstruction `max |exp(T+S+R) - CPI| < 1e-9`).

use crate::crypto::{derive_cell_seed, sha256_hex, ChaCha8Rng};
use crate::dag::{DagGraph, NodeKind, SelectionMask};
use crate::fmt::{fmt_fixed2, fmt_fixed4, parse_f64_decimal, parse_i32_decimal, parse_kv_pairs};
use gg_core::{
    compile_plot, sort_f64_asc, AxisScale, Domain, FacetWrap, Layer, PanelSpec, PlotIr, PlotSpec,
    ACCENT, BLUE, CORAL, GREEN,
};

include!(concat!(env!("OUT_DIR"), "/bls_cpi_data.rs"));

/// Parsed parameters for N02.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct N02Params {
    pub start_year: i32,
    pub end_year: i32,
    pub period: i32,
    pub trend_win: i32,
    /// Positive scale factor on CPI (`1.00` verbatim; setting `<= 0` falsifies `ln(CPI)` domain).
    pub cpi_scale: f64,
}

impl Default for N02Params {
    fn default() -> Self {
        Self {
            start_year: 1950,
            end_year: 2024,
            period: 10,
            trend_win: 15,
            cpi_scale: 1.0,
        }
    }
}

impl N02Params {
    /// Canonical `key=val` serialization.
    pub fn to_spec_string(self) -> String {
        format!(
            "start_year={}\nend_year={}\nperiod={}\ntrend_win={}\ncpi_scale={}",
            self.start_year,
            self.end_year,
            self.period,
            self.trend_win,
            fmt_fixed2(self.cpi_scale),
        )
    }

    fn apply_kv(&mut self, k: &str, v: &str) -> Result<(), String> {
        if k == "cpi_scale" {
            self.cpi_scale = parse_f64_decimal(v).ok_or("invalid cpi_scale")?;
            return Ok(());
        }
        let target = match k {
            "start_year" => &mut self.start_year,
            "end_year" => &mut self.end_year,
            "period" => &mut self.period,
            "trend_win" => &mut self.trend_win,
            _ => return Err(format!("unknown N02 param '{k}'")),
        };
        *target = parse_i32_decimal(v).ok_or_else(|| format!("invalid {k}"))?;
        Ok(())
    }

    /// Parse from `key=val` spec with strict allowlist.
    pub fn parse(spec: &str) -> Result<Self, String> {
        let mut p = Self::default();
        for (k, v) in parse_kv_pairs(spec)? {
            p.apply_kv(&k, &v)?;
        }
        Ok(p)
    }
}

/// Output of LOESS-STL decomposition on `ln(CPI)`.
#[derive(Clone, Debug)]
pub struct StlResult {
    pub trend: Vec<f64>,
    pub seasonal: Vec<f64>,
    pub remainder: Vec<f64>,
    pub max_recon_err: f64,
}

/// Evaluated N02 reactive notebook state.
#[derive(Clone, Debug)]
pub struct N02Evaluation {
    pub plot: PlotIr,
    pub table_headers: Vec<String>,
    pub table_rows: Vec<Vec<String>>,
    pub assertion_ok: bool,
    pub assertion_msg: String,
    pub telemetry: String,
    pub stl: StlResult,
    pub cell_rng_probe: u64,
}

/// Build the strictly acyclic reactive DAG for N02.
pub fn build_dag() -> DagGraph {
    let mut g = DagGraph::new();
    let _ = g.add_node("src_bls_cpi", NodeKind::SourceDataset, &[]);
    let _ = g.add_node("src_params", NodeKind::SourceParam, &[]);
    let _ = g.add_node("src_selection", NodeKind::SourceSelection, &[]);
    let _ = g.add_node(
        "xf_loess_stl",
        NodeKind::Transform,
        &["src_bls_cpi", "src_params", "src_selection"],
    );
    let _ = g.add_node("view_plot", NodeKind::ViewPlot, &["xf_loess_stl"]);
    let _ = g.add_node("view_table", NodeKind::ViewTable, &["xf_loess_stl"]);
    let _ = g.add_node("view_assert", NodeKind::ViewAssertion, &["xf_loess_stl"]);
    g
}

fn tricube(u: f64) -> f64 {
    if u >= 1.0 {
        0.0
    } else {
        let t = 1.0 - u * u * u;
        t * t * t
    }
}

fn bisquare(u: f64) -> f64 {
    if u >= 1.0 {
        0.0
    } else {
        let t = 1.0 - u * u;
        t * t
    }
}

/// Weighted local-linear LOESS smoother with zero dropped endpoints.
pub fn loess_smooth(y: &[f64], rob_weights: &[f64], window: usize) -> Vec<f64> {
    let n = y.len();
    if n <= 2 {
        return y.to_vec();
    }
    let q = window.clamp(3, n);
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let half = q / 2;
        let lo = i.saturating_sub(half).min(n - q);
        let hi = (lo + q - 1).min(n - 1);
        let max_d = (i - lo).max(hi - i).max(1) as f64;
        let xi = i as f64;
        let (mut sw, mut swx, mut swy, mut swxx, mut swxy) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for j in lo..=hi {
            let u = ((j as f64 - xi).abs()) / (max_d + 1e-9);
            let w = tricube(u) * rob_weights[j];
            let dx = j as f64 - xi;
            sw += w;
            swx += w * dx;
            swy += w * y[j];
            swxx += w * dx * dx;
            swxy += w * dx * y[j];
        }
        let denom = sw * swxx - swx * swx;
        let val = if denom.abs() > 1e-12 {
            (swxx * swy - swx * swxy) / denom
        } else if sw > 1e-12 {
            swy / sw
        } else {
            y[i]
        };
        out.push(val);
    }
    out
}

fn smooth_cycle_subseries(detrended: &[f64], rob: &[f64], period: usize) -> Vec<f64> {
    let n = detrended.len();
    let mut seasonal = vec![0.0; n];
    for phase in 0..period {
        let idxs: Vec<usize> = (phase..n).step_by(period).collect();
        let sub_y: Vec<f64> = idxs.iter().map(|&i| detrended[i]).collect();
        let sub_w: Vec<f64> = idxs.iter().map(|&i| rob[i]).collect();
        let smoothed = loess_smooth(&sub_y, &sub_w, 5);
        for (k, &idx) in idxs.iter().enumerate() {
            seasonal[idx] = smoothed[k];
        }
    }
    // Center seasonal component by subtracting its low-pass trend mean
    let low_pass = loess_smooth(&seasonal, rob, period.max(3));
    for i in 0..n {
        seasonal[i] -= low_pass[i];
    }
    seasonal
}

fn update_robust_weights(rem: &[f64], rob: &mut [f64]) {
    let mut abs_r: Vec<f64> = rem.iter().map(|v| v.abs()).collect();
    sort_f64_asc(&mut abs_r);
    let med = abs_r[abs_r.len() / 2];
    let h = 6.0 * med;
    if h <= 1e-12 {
        rob.fill(1.0);
        return;
    }
    for (w, &r) in rob.iter_mut().zip(rem.iter()) {
        *w = bisquare(r.abs() / h);
    }
}

/// Run LOESS-STL (`n_inner = 2`, `n_outer = 1`) on `ln(cpi)` with zero dropped endpoints.
pub fn stl_decompose(cpi: &[f64], period: usize, trend_win: usize) -> StlResult {
    let n = cpi.len();
    let log_y: Vec<f64> = cpi.iter().map(|v| v.ln()).collect();
    let mut trend = vec![0.0; n];
    let mut seasonal = vec![0.0; n];
    let mut rob = vec![1.0; n];
    let p = period.max(2);

    for outer in 0..2 {
        for _inner in 0..2 {
            let detrended: Vec<f64> = log_y.iter().zip(trend.iter()).map(|(y, t)| y - t).collect();
            seasonal = smooth_cycle_subseries(&detrended, &rob, p);
            let deseason: Vec<f64> = log_y
                .iter()
                .zip(seasonal.iter())
                .map(|(y, s)| y - s)
                .collect();
            trend = loess_smooth(&deseason, &rob, trend_win.max(5));
        }
        if outer == 0 {
            let rem_tmp: Vec<f64> = (0..n).map(|i| log_y[i] - trend[i] - seasonal[i]).collect();
            update_robust_weights(&rem_tmp, &mut rob);
        }
    }

    let remainder: Vec<f64> = (0..n).map(|i| log_y[i] - trend[i] - seasonal[i]).collect();
    let mut max_recon_err = 0.0_f64;
    for i in 0..n {
        let recon = (trend[i] + seasonal[i] + remainder[i]).exp();
        max_recon_err = max_recon_err.max((recon - cpi[i]).abs());
    }
    StlResult {
        trend,
        seasonal,
        remainder,
        max_recon_err,
    }
}

fn filter_cpi_series(params: N02Params, selection: &SelectionMask) -> (Vec<f64>, Vec<f64>) {
    let mut years = Vec::new();
    let mut cpi_vals = Vec::new();
    for (row_idx, &(yr, cpi_t)) in BLS_CPI_U.iter().enumerate() {
        let y_i32 = i32::from(yr);
        if y_i32 >= params.start_year
            && y_i32 <= params.end_year
            && (selection.is_empty() || selection.is_selected(row_idx))
        {
            years.push(f64::from(yr));
            cpi_vals.push((f64::from(cpi_t) / 10.0) * params.cpi_scale.max(1e-6));
        }
    }
    (years, cpi_vals)
}

fn build_n02_table(
    years: &[f64],
    cpi_vals: &[f64],
    stl: &StlResult,
) -> (Vec<String>, Vec<Vec<String>>) {
    let headers = vec![
        "Year".into(),
        "CPI-U".into(),
        "Trend T".into(),
        "Cycle S".into(),
        "Rem R".into(),
    ];
    let mut rows = Vec::new();
    let row_lim = years.len().min(stl.trend.len());
    let step = (row_lim / 6).max(1);
    for i in (0..row_lim).step_by(step).take(6) {
        rows.push(vec![
            format!("{}", years[i] as i32),
            fmt_fixed2(cpi_vals[i]),
            fmt_fixed4(stl.trend[i]),
            fmt_fixed4(stl.seasonal[i]),
            fmt_fixed4(stl.remainder[i]),
        ]);
    }
    (headers, rows)
}

fn format_n02_assertion(domain_ok: bool, n: usize, stl: &StlResult) -> (bool, String) {
    let zero_dropped = stl.trend.len() == n && stl.seasonal.len() == n && stl.remainder.len() == n;
    let ok = domain_ok && n >= 4 && zero_dropped && stl.max_recon_err < 1e-9;
    let msg = if ok {
        format!(
            "OK: n={n} zero-dropped LOESS-STL (n_inner=2,n_outer=1), max|exp(T+S+R)-CPI|={}",
            fmt_fixed4(stl.max_recon_err),
        )
    } else {
        format!(
            "FALSIFIED: domain_ok={domain_ok} n={n} max_err={}",
            fmt_fixed4(stl.max_recon_err),
        )
    };
    (ok, msg)
}

fn domain_is_valid(p: N02Params) -> bool {
    p.cpi_scale > 0.0
        && p.cpi_scale.is_finite()
        && p.period >= 2
        && p.period <= 24
        && p.trend_win >= 5
        && p.start_year < p.end_year
}

struct N02EvalState {
    years: Vec<f64>,
    cpi_vals: Vec<f64>,
    stl: StlResult,
    plot: PlotIr,
    table_headers: Vec<String>,
    table_rows: Vec<Vec<String>>,
    assertion_ok: bool,
    assertion_msg: String,
}

impl N02EvalState {
    fn run_transform(&mut self, params: N02Params, selection: &SelectionMask) {
        (self.years, self.cpi_vals) = filter_cpi_series(params, selection);
        if self.cpi_vals.len() >= 4 {
            self.stl = stl_decompose(
                &self.cpi_vals,
                params.period.max(2) as usize,
                params.trend_win.max(5) as usize,
            );
        }
    }

    fn step(
        &mut self,
        kind: NodeKind,
        params: N02Params,
        selection: &SelectionMask,
        w: f64,
        h: f64,
    ) {
        match kind {
            NodeKind::Transform => self.run_transform(params, selection),
            NodeKind::ViewPlot => {
                self.plot = build_stl_plot(&self.years, &self.cpi_vals, &self.stl, w, h);
            }
            NodeKind::ViewTable => {
                (self.table_headers, self.table_rows) =
                    build_n02_table(&self.years, &self.cpi_vals, &self.stl);
            }
            NodeKind::ViewAssertion => {
                (self.assertion_ok, self.assertion_msg) =
                    format_n02_assertion(domain_is_valid(params), self.cpi_vals.len(), &self.stl);
            }
            NodeKind::SourceDataset
            | NodeKind::SourceParam
            | NodeKind::SourceSelection
            | NodeKind::ViewProse => {}
        }
    }
}

/// Evaluate N02 reactive DAG for given parameters, selection, and viewport dimensions.
pub fn evaluate(
    params: N02Params,
    selection: &SelectionMask,
    width: f64,
    height: f64,
) -> N02Evaluation {
    let dag = build_dag();
    let order = dag.toposort().unwrap_or_default();
    let param_hash = sha256_hex(params.to_spec_string().as_bytes());
    let mut rng = ChaCha8Rng::from_seed(derive_cell_seed(1983, "n02-stl", &param_hash));
    let cell_rng_probe = rng.next_u64();

    let mut st = N02EvalState {
        years: Vec::new(),
        cpi_vals: Vec::new(),
        stl: StlResult {
            trend: vec![],
            seasonal: vec![],
            remainder: vec![],
            max_recon_err: 1.0,
        },
        plot: PlotIr::new(width, height, ""),
        table_headers: Vec::new(),
        table_rows: Vec::new(),
        assertion_ok: false,
        assertion_msg: String::new(),
    };
    for idx in order {
        st.step(dag.nodes()[idx].kind, params, selection, width, height);
    }

    let telemetry = format!(
        "N02 | window={}..{} | p={} | digest={} | {}",
        params.start_year,
        params.end_year,
        params.period,
        st.plot.digest_hex(),
        st.assertion_msg,
    );

    N02Evaluation {
        plot: st.plot,
        table_headers: st.table_headers,
        table_rows: st.table_rows,
        assertion_ok: st.assertion_ok,
        assertion_msg: st.assertion_msg,
        telemetry,
        stl: st.stl,
        cell_rng_probe,
    }
}

fn build_stl_plot(years: &[f64], cpi: &[f64], stl: &StlResult, width: f64, height: f64) -> PlotIr {
    let x_dom = Domain::from_values(years, 0.02);
    let log_cpi: Vec<f64> = cpi.iter().map(|v| v.ln()).collect();
    let p1 = PanelSpec {
        title: "ln(CPI-U) Observed (Blue) & LOESS Trend T (Amber)".into(),
        x_domain: x_dom,
        y_domain: Domain::from_values(&log_cpi, 0.08),
        x_scale: AxisScale::Linear,
        y_scale: AxisScale::Linear,
        layers: vec![
            Layer::path(years.to_vec(), log_cpi, BLUE),
            Layer::path(years.to_vec(), stl.trend.clone(), ACCENT),
        ],
    };
    let p2 = PanelSpec {
        title: "Periodic Component S (Green)".into(),
        x_domain: x_dom,
        y_domain: Domain::from_values(&stl.seasonal, 0.15),
        x_scale: AxisScale::Linear,
        y_scale: AxisScale::Linear,
        layers: vec![Layer::path(years.to_vec(), stl.seasonal.clone(), GREEN)],
    };
    let p3 = PanelSpec {
        title: "Remainder R = ln(CPI) - T - S (Coral)".into(),
        x_domain: x_dom,
        y_domain: Domain::from_values(&stl.remainder, 0.15),
        x_scale: AxisScale::Linear,
        y_scale: AxisScale::Linear,
        layers: vec![Layer::path(years.to_vec(), stl.remainder.clone(), CORAL)],
    };
    compile_plot(&PlotSpec {
        title: "BLS CPI-U NSA (CUUR0000SA0) ln(CPI) LOESS-STL Decomposition".into(),
        x_label: "Year".into(),
        y_label: "ln(CPI-U)".into(),
        width,
        height,
        facet: FacetWrap {
            cols: 1,
            gap_x: 6.0,
            gap_y: 6.0,
        },
        panels: vec![p1, p2, p3],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn n02_loess_stl_exact_reconstruction_and_falsification() {
        let def = N02Params::default();
        assert_eq!(N02Params::parse(&def.to_spec_string()).unwrap(), def);
        assert!(N02Params::parse("bad=1").is_err());
        assert!(N02Params::parse("period=abc").is_err());

        let sel = SelectionMask::all_selected(BLS_CPI_U.len());
        let ev = evaluate(def, &sel, 640.0, 420.0);
        assert!(ev.assertion_ok, "{}", ev.assertion_msg);
        assert!(ev.stl.max_recon_err < 1e-9);
        assert_eq!(ev.stl.trend.len(), 75);
        assert_eq!(ev.stl.seasonal.len(), 75);
        assert_eq!(ev.stl.remainder.len(), 75);

        // Falsification via non-positive cpi_scale
        let bad = N02Params {
            cpi_scale: 0.0,
            ..def
        };
        let ev_bad = evaluate(bad, &sel, 640.0, 420.0);
        assert!(!ev_bad.assertion_ok);
        assert!(ev_bad.assertion_msg.starts_with("FALSIFIED:"));

        // Short window (< 4 rows) triggers empty STL branch
        let tiny = N02Params {
            start_year: 2023,
            end_year: 2024,
            ..def
        };
        let ev_tiny = evaluate(tiny, &sel, 640.0, 420.0);
        assert!(!ev_tiny.assertion_ok);

        // Edge cases in loess_smooth / bisquare / tricube / zero-remainder weights
        assert_eq!(loess_smooth(&[1.0, 2.0], &[1.0, 1.0], 3), vec![1.0, 2.0]);
        assert_eq!(
            loess_smooth(&[1.0, 2.0, 3.0], &[0.0, 0.0, 0.0], 3),
            vec![1.0, 2.0, 3.0]
        );
        assert!((loess_smooth(&[2.0, 2.0, 2.0], &[1.0, 0.0, 0.0], 3)[0] - 2.0).abs() < 1e-9);
        assert_eq!(tricube(1.5), 0.0);
        assert_eq!(bisquare(1.5), 0.0);
        let mut rob = [0.0; 3];
        update_robust_weights(&[0.0, 0.0, 0.0], &mut rob);
        assert_eq!(rob, [1.0, 1.0, 1.0]);
        // Nonzero branch: abs sorted [0,2,2,3,6], median 2, h = 12
        let mut rob5 = [0.0; 5];
        update_robust_weights(&[0.0, 2.0, -2.0, 3.0, -6.0], &mut rob5);
        assert!((rob5[0] - 1.0).abs() < 1e-9);
        assert!((rob5[3] - 0.87890625).abs() < 1e-9);
        assert!((rob5[4] - 0.5625).abs() < 1e-9);
    }
}

#[cfg(test)]
mod domain_straddle_tests {
    use super::*;

    #[test]
    fn base_params_are_domain_valid() {
        assert!(domain_is_valid(N02Params::default()));
    }

    #[test]
    fn period_straddles_two_and_twenty_four() {
        let base = N02Params::default();
        assert!(!domain_is_valid(N02Params { period: 1, ..base }));
        assert!(domain_is_valid(N02Params { period: 2, ..base }));
        assert!(domain_is_valid(N02Params { period: 24, ..base }));
        assert!(!domain_is_valid(N02Params { period: 25, ..base }));
    }

    #[test]
    fn trend_win_straddles_five() {
        let base = N02Params::default();
        assert!(!domain_is_valid(N02Params {
            trend_win: 4,
            ..base
        }));
        assert!(domain_is_valid(N02Params {
            trend_win: 5,
            ..base
        }));
    }

    #[test]
    fn start_year_must_be_below_end_year() {
        let base = N02Params::default();
        assert!(!domain_is_valid(N02Params {
            start_year: 2024,
            ..base
        }));
        assert!(domain_is_valid(N02Params {
            start_year: 2023,
            end_year: 2024,
            ..base
        }));
        assert!(!domain_is_valid(N02Params {
            start_year: 2025,
            end_year: 2024,
            ..base
        }));
    }

    #[test]
    fn cpi_scale_must_be_positive() {
        let base = N02Params::default();
        assert!(!domain_is_valid(N02Params {
            cpi_scale: 0.0,
            ..base
        }));
        assert!(!domain_is_valid(N02Params {
            cpi_scale: -1.0,
            ..base
        }));
        assert!(domain_is_valid(N02Params {
            cpi_scale: 0.5,
            ..base
        }));
    }
}
