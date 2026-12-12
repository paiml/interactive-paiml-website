//! N01 (`anscombe-simpson-paradox`): Verbatim Anscombe (1973) 4x11 quartet +
//! Bickel, Hammel & O'Connell (1975) UC Berkeley 6-department admissions (n = 4,526).

use crate::crypto::{derive_cell_seed, sha256_hex, ChaCha8Rng};
use crate::dag::{DagGraph, NodeKind, SelectionMask};
use crate::fmt::{fmt_fixed2, fmt_fixed3, parse_f64_decimal, parse_i32_decimal, parse_kv_pairs};
use gg_core::{
    clamp_f64, compile_plot, compute_ols, compute_summary, discrete_color, AxisScale, Domain,
    FacetWrap, Layer, MarkKind, PanelSpec, PlotIr, PlotSpec, StatKind, ACCENT, BLUE, CORAL, GREEN,
    TEXT_MUTED,
};

/// Verbatim Anscombe (1973) Table 1 — common X for I, II, III.
pub const ANSCOMBE_X123: [f64; 11] = [10.0, 8.0, 13.0, 9.0, 11.0, 14.0, 6.0, 4.0, 12.0, 7.0, 5.0];
pub const ANSCOMBE_Y1: [f64; 11] = [
    8.04, 6.95, 7.58, 8.81, 8.33, 9.96, 7.24, 4.26, 10.84, 4.82, 5.68,
];
pub const ANSCOMBE_Y2: [f64; 11] = [
    9.14, 8.14, 8.74, 8.77, 9.26, 8.10, 6.13, 3.10, 9.13, 7.26, 4.74,
];
pub const ANSCOMBE_Y3: [f64; 11] = [
    7.46, 6.77, 12.74, 7.11, 7.81, 8.84, 6.08, 5.39, 8.15, 6.42, 5.73,
];
pub const ANSCOMBE_X4: [f64; 11] = [8.0, 8.0, 8.0, 8.0, 8.0, 8.0, 8.0, 19.0, 8.0, 8.0, 8.0];
pub const ANSCOMBE_Y4: [f64; 11] = [
    6.58, 5.76, 7.71, 8.84, 8.47, 7.04, 5.25, 12.50, 5.56, 7.91, 6.89,
];

/// Verbatim Bickel et al. (1975) UC Berkeley 6-department admissions (`n = 4,526`).
/// `(dept, men_admitted, men_rejected, women_admitted, women_rejected)`
pub const BERKELEY_DEPTS: [(&str, u32, u32, u32, u32); 6] = [
    ("A", 512, 313, 89, 19),
    ("B", 353, 207, 17, 8),
    ("C", 120, 205, 202, 391),
    ("D", 138, 279, 131, 244),
    ("E", 53, 138, 94, 299),
    ("F", 22, 351, 24, 317),
];

/// Parsed parameters for N01.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct N01Params {
    /// `0` = Anscombe 2x2 facet view, `1` = UC Berkeley Simpson's Paradox view.
    pub view: i32,
    /// Editable Anscombe III point index 2 (`12.74` verbatim; perturbing falsifies invariant).
    pub outlier_y3: f64,
    /// Multiplier on UC Berkeley Dept A men applications (`1.00` verbatim).
    pub dept_a_weight: f64,
}

impl Default for N01Params {
    fn default() -> Self {
        Self {
            view: 0,
            outlier_y3: 12.74,
            dept_a_weight: 1.0,
        }
    }
}

impl N01Params {
    /// Canonical `key=val` serialization.
    pub fn to_spec_string(self) -> String {
        format!(
            "view={}\noutlier_y3={}\ndept_a_weight={}",
            self.view,
            fmt_fixed2(self.outlier_y3),
            fmt_fixed2(self.dept_a_weight),
        )
    }

    /// Parse from `key=val` spec with strict key allowlist and hard bounds.
    pub fn parse(spec: &str) -> Result<Self, String> {
        let mut p = Self::default();
        for (k, v) in parse_kv_pairs(spec)? {
            match k.as_str() {
                "view" => {
                    let parsed = parse_i32_decimal(&v).ok_or("invalid view")?;
                    p.view = parsed.clamp(0, 1);
                }
                "outlier_y3" => {
                    let parsed = parse_f64_decimal(&v).ok_or("invalid outlier_y3")?;
                    p.outlier_y3 = clamp_f64(parsed, 0.0, 40.0);
                }
                "dept_a_weight" => {
                    let parsed = parse_f64_decimal(&v).ok_or("invalid dept_a_weight")?;
                    p.dept_a_weight = clamp_f64(parsed, 0.1, 5.0);
                }
                _ => return Err(format!("unknown N01 param '{k}'")),
            }
        }
        Ok(p)
    }
}

/// Evaluated N01 reactive notebook state.
#[derive(Clone, Debug)]
pub struct N01Evaluation {
    pub plot: PlotIr,
    pub table_headers: Vec<String>,
    pub table_rows: Vec<Vec<String>>,
    pub assertion_ok: bool,
    pub assertion_msg: String,
    pub telemetry: String,
    pub cell_rng_probe: u64,
}

/// Build the strictly acyclic reactive DAG for N01.
pub fn build_dag() -> DagGraph {
    let mut g = DagGraph::new();
    let _ = g.add_node("src_datasets", NodeKind::SourceDataset, &[]);
    let _ = g.add_node("src_params", NodeKind::SourceParam, &[]);
    let _ = g.add_node("src_selection", NodeKind::SourceSelection, &[]);
    let _ = g.add_node(
        "xf_stats",
        NodeKind::Transform,
        &["src_datasets", "src_params", "src_selection"],
    );
    let _ = g.add_node("view_plot", NodeKind::ViewPlot, &["xf_stats"]);
    let _ = g.add_node("view_table", NodeKind::ViewTable, &["xf_stats"]);
    let _ = g.add_node("view_assert", NodeKind::ViewAssertion, &["xf_stats"]);
    g
}

fn quartet_data(outlier_y3: f64) -> [(&'static str, [f64; 11], [f64; 11]); 4] {
    let mut y3 = ANSCOMBE_Y3;
    y3[2] = outlier_y3;
    [
        ("I: Linear", ANSCOMBE_X123, ANSCOMBE_Y1),
        ("II: Quadratic", ANSCOMBE_X123, ANSCOMBE_Y2),
        ("III: Outlier", ANSCOMBE_X123, y3),
        ("IV: Leverage", ANSCOMBE_X4, ANSCOMBE_Y4),
    ]
}

fn dept_selected(selection: &SelectionMask, dept_idx: usize) -> bool {
    let n = selection.len();
    if n == 0 || selection.selected_count() == 0 {
        return true;
    }
    let lo = (dept_idx * n) / BERKELEY_DEPTS.len();
    let hi = (((dept_idx + 1) * n) / BERKELEY_DEPTS.len())
        .max(lo + 1)
        .min(n);
    (lo..hi).any(|i| selection.is_selected(i))
}

fn selected_quartet_points(
    xs: &[f64; 11],
    ys: &[f64; 11],
    q_idx: usize,
    selection: &SelectionMask,
) -> (Vec<f64>, Vec<f64>, Vec<f64>, Vec<f64>) {
    let mut sel_x = Vec::new();
    let mut sel_y = Vec::new();
    let mut dim_x = Vec::new();
    let mut dim_y = Vec::new();
    for i in 0..11 {
        let row_id = q_idx * 11 + i;
        if selection.is_selected(row_id) {
            sel_x.push(xs[i]);
            sel_y.push(ys[i]);
        } else {
            dim_x.push(xs[i]);
            dim_y.push(ys[i]);
        }
    }
    (sel_x, sel_y, dim_x, dim_y)
}

fn berkeley_summary(
    dept_a_weight: f64,
    selection: &SelectionMask,
) -> (f64, f64, usize, Vec<Vec<String>>) {
    let mut m_adm = 0.0;
    let mut m_tot = 0.0;
    let mut w_adm = 0.0;
    let mut w_tot = 0.0;
    let mut women_higher = 0usize;
    let mut rows = Vec::with_capacity(7);
    for (idx, &(dept, ma, mr, wa, wr)) in BERKELEY_DEPTS.iter().enumerate() {
        if !dept_selected(selection, idx) {
            continue;
        }
        let scale = if idx == 0 { dept_a_weight } else { 1.0 };
        let ma_f = f64::from(ma) * scale;
        let mr_f = f64::from(mr) * scale;
        let mt = ma_f + mr_f;
        let wa_f = f64::from(wa);
        let wt = wa_f + f64::from(wr);
        let m_rate = ma_f / mt;
        let w_rate = wa_f / wt;
        if w_rate > m_rate {
            women_higher += 1;
        }
        m_adm += ma_f;
        m_tot += mt;
        w_adm += wa_f;
        w_tot += wt;
        rows.push(vec![
            format!("Dept {dept}"),
            format!("{}%", fmt_fixed2(m_rate * 100.0)),
            format!("{}%", fmt_fixed2(w_rate * 100.0)),
            format!("{}pp", fmt_fixed2((w_rate - m_rate) * 100.0)),
        ]);
    }
    let agg_m = m_adm / m_tot;
    let agg_w = w_adm / w_tot;
    rows.push(vec![
        "Aggregate".into(),
        format!("{}%", fmt_fixed2(agg_m * 100.0)),
        format!("{}%", fmt_fixed2(agg_w * 100.0)),
        format!("{}pp", fmt_fixed2((agg_w - agg_m) * 100.0)),
    ]);
    (agg_m, agg_w, women_higher, rows)
}

fn build_anscombe_plot(
    quartets: &[(&'static str, [f64; 11], [f64; 11]); 4],
    selection: &SelectionMask,
    width: f64,
    height: f64,
) -> PlotIr {
    let mut panels = Vec::with_capacity(4);
    for (q_idx, &(label, xs, ys)) in quartets.iter().enumerate() {
        let (sel_x, sel_y, dim_x, dim_y) = selected_quartet_points(&xs, &ys, q_idx, selection);
        let fit = if sel_x.len() >= 2 {
            compute_ols(&sel_x, &sel_y).or_else(|| compute_ols(&xs, &ys))
        } else {
            compute_ols(&xs, &ys)
        };
        let mut layers = Vec::new();
        if !dim_x.is_empty() {
            layers.push(Layer::points(dim_x, dim_y, TEXT_MUTED));
        }
        layers.push(Layer::points(sel_x, sel_y, discrete_color(q_idx)));
        layers.extend(fit.map(|f| {
            Layer::segments(
                vec![3.0],
                vec![f.intercept + f.slope * 3.0],
                vec![20.0],
                vec![f.intercept + f.slope * 20.0],
                ACCENT,
                true,
            )
        }));
        panels.push(PanelSpec {
            title: label.into(),
            x_domain: Domain::new(3.0, 20.0),
            y_domain: Domain::new(2.0, 14.5),
            x_scale: AxisScale::Linear,
            y_scale: AxisScale::Linear,
            layers,
        });
    }
    compile_plot(&PlotSpec {
        title: "Anscombe Quartet (1973) - Identical OLS, Distinct Geometry".into(),
        x_label: "x".into(),
        y_label: "y".into(),
        width,
        height,
        facet: FacetWrap {
            cols: 2,
            gap_x: 10.0,
            gap_y: 10.0,
        },
        panels,
    })
}

fn build_berkeley_plot(
    dept_a_weight: f64,
    selection: &SelectionMask,
    agg_m: f64,
    agg_w: f64,
    width: f64,
    height: f64,
) -> PlotIr {
    let mut m_layer = Layer::points(vec![], vec![], BLUE);
    m_layer.mark = MarkKind::Rect;
    m_layer.stat = StatKind::Identity;
    let mut w_layer = Layer::points(vec![], vec![], GREEN);
    w_layer.mark = MarkKind::Rect;
    w_layer.stat = StatKind::Identity;
    let mut dim_layer = Layer::points(vec![], vec![], TEXT_MUTED);
    dim_layer.mark = MarkKind::Rect;
    dim_layer.stat = StatKind::Identity;

    for (i, &(_, ma, mr, wa, wr)) in BERKELEY_DEPTS.iter().enumerate() {
        let scale = if i == 0 { dept_a_weight } else { 1.0 };
        let m_pct = 100.0 * (f64::from(ma) * scale) / (f64::from(ma + mr) * scale);
        let w_pct = 100.0 * f64::from(wa) / f64::from(wa + wr);
        let base = i as f64;
        if dept_selected(selection, i) {
            m_layer.xs.push(base + 0.10);
            m_layer.x2s.push(base + 0.45);
            m_layer.ys.push(0.0);
            m_layer.y2s.push(m_pct);
            w_layer.xs.push(base + 0.50);
            w_layer.x2s.push(base + 0.85);
            w_layer.ys.push(0.0);
            w_layer.y2s.push(w_pct);
        } else {
            dim_layer.xs.push(base + 0.10);
            dim_layer.x2s.push(base + 0.45);
            dim_layer.ys.push(0.0);
            dim_layer.y2s.push(m_pct);
            dim_layer.xs.push(base + 0.50);
            dim_layer.x2s.push(base + 0.85);
            dim_layer.ys.push(0.0);
            dim_layer.y2s.push(w_pct);
        }
    }

    let agg_lines = Layer::segments(
        vec![0.0, 0.0],
        vec![agg_m * 100.0, agg_w * 100.0],
        vec![6.0, 6.0],
        vec![agg_m * 100.0, agg_w * 100.0],
        CORAL,
        true,
    );
    let mut layers = vec![m_layer, w_layer, agg_lines];
    if !dim_layer.xs.is_empty() {
        layers.insert(0, dim_layer);
    }

    compile_plot(&PlotSpec {
        title: "UC Berkeley Admissions (1975, n=4,526) - Simpson's Paradox".into(),
        x_label: "Department A..F (Blue=Men, Green=Women)".into(),
        y_label: "Admit %".into(),
        width,
        height,
        facet: FacetWrap {
            cols: 1,
            gap_x: 8.0,
            gap_y: 8.0,
        },
        panels: vec![PanelSpec {
            title: "Department Admit Rate (%) vs Aggregate Dashed".into(),
            x_domain: Domain::new(0.0, 6.0),
            y_domain: Domain::new(0.0, 95.0),
            x_scale: AxisScale::Linear,
            y_scale: AxisScale::Linear,
            layers,
        }],
    })
}

fn compute_anscombe_rows(
    quartets: &[(&'static str, [f64; 11], [f64; 11]); 4],
    selection: &SelectionMask,
) -> (bool, Vec<Vec<String>>) {
    let mut anscombe_ok = true;
    let mut rows = Vec::with_capacity(4);
    for (q_idx, &(label, xs, ys)) in quartets.iter().enumerate() {
        let (sel_x, sel_y, _, _) = selected_quartet_points(&xs, &ys, q_idx, selection);
        let (use_x, use_y): (&[f64], &[f64]) = if sel_x.len() >= 2 {
            (&sel_x, &sel_y)
        } else {
            (&xs, &ys)
        };
        let sx = compute_summary(use_x);
        let sy = compute_summary(use_y);
        let fit = compute_ols(use_x, use_y)
            .or_else(|| compute_ols(&xs, &ys))
            .unwrap_or_default();
        if (sx.mean - 9.0).abs() > 1e-9
            || (sy.mean - 7.5009).abs() > 2e-3
            || (fit.slope - 0.500).abs() > 2e-3
            || (fit.r - 0.816).abs() > 2e-3
        {
            anscombe_ok = false;
        }
        rows.push(vec![
            label.into(),
            fmt_fixed2(sx.mean),
            fmt_fixed2(sy.mean),
            fmt_fixed3(fit.slope),
            fmt_fixed3(fit.r),
        ]);
    }
    (anscombe_ok, rows)
}

fn format_n01_assertion(
    params: N01Params,
    anscombe_ok: bool,
    agg_m: f64,
    agg_w: f64,
    women_higher: usize,
) -> (bool, String) {
    let simpson_ok = agg_m > agg_w && women_higher >= 4;
    let ok = anscombe_ok && simpson_ok;
    let msg = if ok {
        format!(
            "OK: 4x11 OLS invariant (slope=0.500, r=0.816); Simpson reversal ({women_higher}/6 depts favor women, agg {}% vs {}%)",
            fmt_fixed2(agg_m * 100.0),
            fmt_fixed2(agg_w * 100.0),
        )
    } else {
        format!(
            "FALSIFIED: anscombe_ok={anscombe_ok} simpson_ok={simpson_ok} (outlier_y3={}, dept_a_weight={})",
            fmt_fixed2(params.outlier_y3),
            fmt_fixed2(params.dept_a_weight),
        )
    };
    (ok, msg)
}

fn n01_table_view(
    view: i32,
    anscombe_rows: &[Vec<String>],
    berk_rows: &[Vec<String>],
) -> (Vec<String>, Vec<Vec<String>>) {
    if view == 0 {
        (
            vec![
                "Quartet".into(),
                "Mean X".into(),
                "Mean Y".into(),
                "Slope".into(),
                "Pearson r".into(),
            ],
            anscombe_rows.to_vec(),
        )
    } else {
        (
            vec![
                "Stratum".into(),
                "Men %".into(),
                "Women %".into(),
                "W - M".into(),
            ],
            berk_rows.to_vec(),
        )
    }
}

struct N01EvalState {
    quartets: [(&'static str, [f64; 11], [f64; 11]); 4],
    anscombe_ok: bool,
    anscombe_rows: Vec<Vec<String>>,
    agg_m: f64,
    agg_w: f64,
    women_higher: usize,
    berk_rows: Vec<Vec<String>>,
    plot: PlotIr,
    table_headers: Vec<String>,
    table_rows: Vec<Vec<String>>,
    assertion_ok: bool,
    assertion_msg: String,
}

impl N01EvalState {
    fn build_view_plot(
        &self,
        params: N01Params,
        selection: &SelectionMask,
        w: f64,
        h: f64,
    ) -> PlotIr {
        if params.view == 0 {
            build_anscombe_plot(&self.quartets, selection, w, h)
        } else {
            build_berkeley_plot(
                params.dept_a_weight,
                selection,
                self.agg_m,
                self.agg_w,
                w,
                h,
            )
        }
    }

    fn step(
        &mut self,
        kind: NodeKind,
        params: N01Params,
        selection: &SelectionMask,
        w: f64,
        h: f64,
    ) {
        match kind {
            NodeKind::Transform => {
                (self.anscombe_ok, self.anscombe_rows) =
                    compute_anscombe_rows(&self.quartets, selection);
                (self.agg_m, self.agg_w, self.women_higher, self.berk_rows) =
                    berkeley_summary(params.dept_a_weight, selection);
            }
            NodeKind::ViewPlot => self.plot = self.build_view_plot(params, selection, w, h),
            NodeKind::ViewTable => {
                (self.table_headers, self.table_rows) =
                    n01_table_view(params.view, &self.anscombe_rows, &self.berk_rows);
            }
            NodeKind::ViewAssertion => {
                (self.assertion_ok, self.assertion_msg) = format_n01_assertion(
                    params,
                    self.anscombe_ok,
                    self.agg_m,
                    self.agg_w,
                    self.women_higher,
                );
            }
            NodeKind::SourceDataset
            | NodeKind::SourceParam
            | NodeKind::SourceSelection
            | NodeKind::ViewProse => {}
        }
    }
}

/// Evaluate N01 reactive DAG for given parameters, brush selection, and viewport dimensions.
pub fn evaluate(
    params: N01Params,
    selection: &SelectionMask,
    width: f64,
    height: f64,
) -> N01Evaluation {
    let dag = build_dag();
    let order = dag.toposort().unwrap_or_default();
    let param_hash = sha256_hex(params.to_spec_string().as_bytes());
    let mut rng = ChaCha8Rng::from_seed(derive_cell_seed(1973, "n01-stats", &param_hash));
    let cell_rng_probe = rng.next_u64();

    let mut st = N01EvalState {
        quartets: quartet_data(params.outlier_y3),
        anscombe_ok: true,
        anscombe_rows: Vec::new(),
        agg_m: 0.0,
        agg_w: 0.0,
        women_higher: 0,
        berk_rows: Vec::new(),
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
        "N01 | view={} | sel={}/{} | digest={} | {}",
        params.view,
        selection.selected_count(),
        selection.len(),
        st.plot.digest_hex(),
        st.assertion_msg,
    );

    N01Evaluation {
        plot: st.plot,
        table_headers: st.table_headers,
        table_rows: st.table_rows,
        assertion_ok: st.assertion_ok,
        assertion_msg: st.assertion_msg,
        telemetry,
        cell_rng_probe,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn n01_default_passes_and_mutation_falsifies() {
        let def = N01Params::default();
        assert_eq!(N01Params::parse(&def.to_spec_string()).unwrap(), def);
        assert!(N01Params::parse("unknown=1").is_err());

        let mut sel = SelectionMask::all_selected(44);
        let ev0 = evaluate(def, &sel, 640.0, 360.0);
        assert!(ev0.assertion_ok, "{}", ev0.assertion_msg);
        assert!(ev0.assertion_msg.starts_with("OK:"));
        assert_eq!(ev0.table_rows.len(), 4);

        // Partial brush selection (< 2 points in quartet I) falls back to full quartet OLS,
        // while empty mask falls back to all 6 Berkeley depts
        let empty = SelectionMask::empty(44);
        let ev_empty = evaluate(def, &empty, 375.0, 480.0);
        assert!(ev_empty.assertion_ok);

        // Proper subset brush (>= 2 points in quartet I and subset of Berkeley depts) updates stats & table rows
        sel = SelectionMask::empty(44);
        for i in 0..6 {
            sel.select(i);
        }
        // Also select 2 points in Quartet IV with identical X=8.0 to exercise OLS fallback
        sel.select(33);
        sel.select(34);
        let ev_brushed = evaluate(def, &sel, 375.0, 480.0);
        assert_ne!(ev_brushed.table_rows[0], ev0.table_rows[0]);

        // Full Berkeley view
        let full = SelectionMask::all_selected(44);
        let ev1 = evaluate(N01Params { view: 1, ..def }, &full, 640.0, 360.0);
        assert!(ev1.assertion_ok);
        assert_eq!(ev1.table_rows.len(), 7);

        // Brushed Berkeley view filters departments and dims unselected bars
        let ev1_brushed = evaluate(N01Params { view: 1, ..def }, &sel, 640.0, 360.0);
        assert!(ev1_brushed.table_rows.len() < 7);

        // Mutation falsifies assertion
        let mutated = N01Params {
            outlier_y3: 25.0,
            ..def
        };
        let ev_bad = evaluate(mutated, &full, 640.0, 360.0);
        assert!(!ev_bad.assertion_ok);
        assert!(ev_bad.assertion_msg.starts_with("FALSIFIED:"));
    }

    #[test]
    fn n01_parse_clamps_pin_bounds() {
        // view clamps to [0, 1]: 7 -> 1
        assert_eq!(N01Params::parse("view=7").unwrap().view, 1);
        // outlier_y3 clamps to [0.0, 40.0]: 99.5 -> 40.0
        assert_eq!(
            N01Params::parse("outlier_y3=99.5").unwrap().outlier_y3,
            40.0
        );
        // dept_a_weight clamps to [0.1, 5.0]: 0.01 -> 0.1, 50 -> 5.0
        assert_eq!(
            N01Params::parse("dept_a_weight=0.01")
                .unwrap()
                .dept_a_weight,
            0.1
        );
        assert_eq!(
            N01Params::parse("dept_a_weight=50").unwrap().dept_a_weight,
            5.0
        );
    }

    #[test]
    fn n01_single_index_brush_keeps_one_dept_row() {
        // 44 rows over 6 depts: dept B spans indices 7..14, so index 7 selects only B.
        let def = N01Params::default();
        let mut sel = SelectionMask::empty(44);
        sel.select(7);
        let ev = evaluate(N01Params { view: 1, ..def }, &sel, 640.0, 360.0);
        // one dept row plus the aggregate row
        assert_eq!(ev.table_rows.len(), 2);
    }
}
