//! Plot builders shared by the statistics notebooks (`N07-N10`): panels, facet plots,
//! dashed rules, labels, bars and step curves, plus the `Draft` that wraps a notebook's result.

use crate::NotebookFrame;
use gg_core::{
    compile_plot, AxisScale, Color, Domain, FacetWrap, Layer, MarkKind, PanelSpec, PlotIr, PlotSpec,
};

/// One linear panel.
pub fn panel(title: &str, x: (f64, f64), y: (f64, f64), layers: Vec<Layer>) -> PanelSpec {
    PanelSpec {
        title: title.into(),
        x_domain: Domain::new(x.0, x.1),
        y_domain: Domain::new(y.0, y.1),
        x_scale: AxisScale::Linear,
        y_scale: AxisScale::Linear,
        layers,
    }
}

/// Two panels: side by side on a wide plot, stacked on a narrow one.
pub fn plot(title: &str, axes: (&str, &str), size: (f64, f64), panels: Vec<PanelSpec>) -> PlotIr {
    compile_plot(&PlotSpec {
        title: title.into(),
        x_label: axes.0.into(),
        y_label: axes.1.into(),
        width: size.0,
        height: size.1,
        facet: FacetWrap {
            cols: if size.0 < 540.0 { 1 } else { 2 },
            gap_x: 10.0,
            gap_y: 10.0,
        },
        panels,
    })
}

/// A dashed line from one point to another.
pub fn dash(from: (f64, f64), to: (f64, f64), color: Color) -> Layer {
    Layer::segments(
        vec![from.0],
        vec![from.1],
        vec![to.0],
        vec![to.1],
        color,
        true,
    )
}

/// A short label whose left end is at `(x, y)`.
pub fn label(x: f64, y: f64, text: &str, color: Color) -> Layer {
    Layer::text(vec![x], vec![y], vec![text.into()], color)
}

/// Bars of equal `width`, the first starting at `x0`, with these heights.
pub fn bars(x0: f64, width: f64, heights: &[f64], color: Color) -> Layer {
    let at = |i: usize| x0 + width * i as f64;
    let mut l = Layer::points(
        (0..heights.len()).map(at).collect(),
        vec![0.0; heights.len()],
        color,
    );
    l.mark = MarkKind::Rect;
    l.x2s = (1..=heights.len()).map(at).collect();
    l.y2s = heights.to_vec();
    l
}

/// A step curve that holds each value until the next `x`, as Kaplan-Meier curves are drawn.
/// Non-finite points are dropped; a non-finite `end` leaves the curve ending at its last point.
pub fn steps(points: &[(f64, f64)], end: f64, color: Color) -> Layer {
    let (mut xs, mut ys) = (Vec::new(), Vec::new());
    for &(x, y) in points.iter().filter(|p| p.0.is_finite() && p.1.is_finite()) {
        if let Some(&last) = ys.last() {
            xs.push(x);
            ys.push(last);
        }
        xs.push(x);
        ys.push(y);
    }
    if let Some(&last) = ys.last().filter(|_| end.is_finite()) {
        xs.push(end);
        ys.push(last);
    }
    Layer::path(xs, ys, color)
}

/// What a notebook worked out, before it is wrapped in a frame.
pub struct Draft<'a> {
    pub code: &'a str,
    pub spec: String,
    pub plot: PlotIr,
    pub headers: &'a [&'a str],
    pub rows: Vec<Vec<String>>,
    pub ok: bool,
    pub claim: String,
}

/// Wrap a draft in the frame the page shows.
pub fn frame(d: Draft) -> NotebookFrame {
    let verdict = if d.ok { "OK: " } else { "FALSIFIED: " };
    let msg = [verdict, &d.claim].concat();
    let telemetry = [d.code, " | digest=", &d.plot.digest_hex(), " | ", &msg].concat();
    NotebookFrame {
        plot: d.plot,
        table_headers: d.headers.iter().map(|h| (*h).into()).collect(),
        table_rows: d.rows,
        assertion_ok: d.ok,
        assertion_msg: msg,
        telemetry,
        canonical_spec: d.spec,
        heatmap_rgba: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gg_core::{PlotCmd, BG_SURFACE, BLUE, CORAL};

    fn origins(ir: &PlotIr) -> Vec<(f64, f64)> {
        ir.cmds
            .iter()
            .filter_map(|c| match c {
                PlotCmd::Rect { x, y, fill, .. } if *fill == Some(BG_SURFACE) => Some((*x, *y)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn panels_and_plots_stack_on_narrow_widths() {
        let p = panel("t", (0.0, 1.0), (0.0, 1.0), vec![]);
        let wide = plot("w", ("x", "y"), (640.0, 380.0), vec![p.clone(), p.clone()]);
        let narrow = plot("n", ("x", "y"), (343.0, 460.0), vec![p.clone(), p]);
        let (w, n) = (origins(&wide), origins(&narrow));
        assert_eq!((w.len(), n.len()), (2, 2));
        assert!(w[0].1 == w[1].1 && w[0].0 != w[1].0, "wide: side by side");
        assert!(n[0].0 == n[1].0 && n[0].1 != n[1].1, "narrow: stacked");
    }

    #[test]
    fn dash_label_and_bars_have_matching_geometry() {
        let d = dash((0.0, 1.0), (2.0, 3.0), BLUE);
        assert_eq!((d.xs[0], d.ys[0], d.x2s[0], d.y2s[0]), (0.0, 1.0, 2.0, 3.0));
        assert_eq!(label(1.0, 2.0, "hi", BLUE).labels, ["hi"]);
        let b = bars(10.0, 2.0, &[5.0, 7.0, 9.0], CORAL);
        assert_eq!(b.mark, MarkKind::Rect);
        assert_eq!(b.xs, [10.0, 12.0, 14.0]);
        assert_eq!(b.x2s, [12.0, 14.0, 16.0]);
        assert_eq!(b.y2s, [5.0, 7.0, 9.0]);
        assert!(bars(0.0, 1.0, &[], BLUE).xs.is_empty());
        let zero = bars(3.0, 0.0, &[1.0, 2.0], BLUE);
        assert_eq!(zero.xs, [3.0, 3.0]);
        assert_eq!(zero.x2s, [3.0, 3.0]);
    }

    #[test]
    fn steps_hold_values_and_drop_non_finite_input() {
        let l = steps(&[(0.0, 1.0), (2.0, 0.5)], 3.0, BLUE);
        assert_eq!(l.xs, [0.0, 2.0, 2.0, 3.0]);
        assert_eq!(l.ys, [1.0, 1.0, 0.5, 0.5]);
        assert!(steps(&[], 1.0, BLUE).xs.is_empty());
        let single = steps(&[(1.0, 4.0)], 2.0, BLUE);
        assert_eq!((single.xs, single.ys), (vec![1.0, 2.0], vec![4.0, 4.0]));
        let nan = steps(&[(0.0, f64::NAN), (1.0, 2.0)], f64::NAN, BLUE);
        assert_eq!((nan.xs, nan.ys), (vec![1.0], vec![2.0]));
        let inf_x = steps(&[(0.0, 1.0), (f64::INFINITY, 2.0)], 3.0, BLUE);
        assert_eq!((inf_x.xs, inf_x.ys), (vec![0.0, 3.0], vec![1.0, 1.0]));
    }

    #[test]
    fn plot_flips_to_two_columns_at_564() {
        let p = panel("t", (0.0, 1.0), (0.0, 1.0), vec![]);
        // gg-core lays out inside `width - 24` and collapses below 540, so the rendered flip is at 564.
        let below = origins(&plot(
            "b",
            ("x", "y"),
            (563.0, 380.0),
            vec![p.clone(), p.clone()],
        ));
        let at = origins(&plot("a", ("x", "y"), (564.0, 380.0), vec![p.clone(), p]));
        assert!(
            below[0].0 == below[1].0 && below[0].1 != below[1].1,
            "563: stacked"
        );
        assert!(
            at[0].1 == at[1].1 && at[0].0 != at[1].0,
            "564: side by side"
        );
    }

    #[test]
    fn frame_carries_verdict_digest_and_table() {
        let plot = plot("f", ("x", "y"), (640.0, 380.0), vec![]);
        let ok = frame(Draft {
            code: "N07",
            spec: "a=1".into(),
            plot: plot.clone(),
            headers: &["h1", "h2"],
            rows: vec![vec!["1".into(), "2".into()]],
            ok: true,
            claim: "fine".into(),
        });
        assert!(ok.assertion_ok);
        assert_eq!(ok.table_headers, ["h1", "h2"]);
        let digest = plot.digest_hex();
        assert_eq!(
            ok.telemetry,
            ["N07 | digest=", &digest, " | OK: fine"].concat()
        );
        let bad = frame(Draft {
            code: "N07",
            spec: String::new(),
            plot,
            headers: &[],
            rows: Vec::new(),
            ok: false,
            claim: "broke".into(),
        });
        assert!(!bad.assertion_ok && bad.assertion_msg.starts_with("FALSIFIED: "));
    }
}
