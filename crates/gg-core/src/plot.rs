//! Grammar-of-Graphics compiler (`PlotSpec` -> `PlotIr`) supporting 5 marks,
//! 4 stats, 3 scale families, responsive faceting, and 5 composed presets.

use crate::color::{
    discrete_color, oklch_sample, Color, ACCENT, BG_GROUND, BG_SURFACE, BORDER_SUBTLE, CORAL,
    TEXT_MUTED, TEXT_PRIMARY,
};
use crate::ir::{fmt_fixed2, PlotCmd, PlotIr, TextAlign};
use crate::scale::{AxisScale, Domain, FacetPanel, FacetWrap};
use crate::stats::{compute_bins, compute_boxplot, compute_summary, StatKind};

/// Five core marks supported by `gg-core`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkKind {
    Point,
    Path,
    Rect,
    Segment,
    Text,
}

/// One visual layer inside a facet panel.
#[derive(Clone, Debug)]
pub struct Layer {
    pub mark: MarkKind,
    pub stat: StatKind,
    pub xs: Vec<f64>,
    pub ys: Vec<f64>,
    pub x2s: Vec<f64>,
    pub y2s: Vec<f64>,
    pub labels: Vec<String>,
    pub color: Color,
    pub colors: Vec<Color>,
    pub radius: f64,
    pub stroke_width: f64,
    pub dashed: bool,
}

impl Layer {
    /// Construct a point layer.
    pub fn points(xs: Vec<f64>, ys: Vec<f64>, color: Color) -> Self {
        Self::base(MarkKind::Point, StatKind::Identity, xs, ys, color)
    }

    /// Construct a connected polyline path layer.
    pub fn path(xs: Vec<f64>, ys: Vec<f64>, color: Color) -> Self {
        Self::base(MarkKind::Path, StatKind::Identity, xs, ys, color)
    }

    /// Construct a segment layer from `(x, y)` to `(x2, y2)`.
    pub fn segments(
        xs: Vec<f64>,
        ys: Vec<f64>,
        x2s: Vec<f64>,
        y2s: Vec<f64>,
        color: Color,
        dashed: bool,
    ) -> Self {
        let mut l = Self::base(MarkKind::Segment, StatKind::Identity, xs, ys, color);
        l.x2s = x2s;
        l.y2s = y2s;
        l.dashed = dashed;
        l
    }

    /// Construct a text callout layer.
    pub fn text(xs: Vec<f64>, ys: Vec<f64>, labels: Vec<String>, color: Color) -> Self {
        let mut l = Self::base(MarkKind::Text, StatKind::Identity, xs, ys, color);
        l.labels = labels;
        l
    }

    fn base(mark: MarkKind, stat: StatKind, xs: Vec<f64>, ys: Vec<f64>, color: Color) -> Self {
        Self {
            mark,
            stat,
            xs,
            ys,
            x2s: Vec::new(),
            y2s: Vec::new(),
            labels: Vec::new(),
            color,
            colors: Vec::new(),
            radius: 3.5,
            stroke_width: 1.8,
            dashed: false,
        }
    }
}

/// One panel in a faceted or single-panel plot.
#[derive(Clone, Debug)]
pub struct PanelSpec {
    pub title: String,
    pub x_domain: Domain,
    pub y_domain: Domain,
    pub x_scale: AxisScale,
    pub y_scale: AxisScale,
    pub layers: Vec<Layer>,
}

/// Full declarative plot specification compiled to `PlotIr`.
#[derive(Clone, Debug)]
pub struct PlotSpec {
    pub title: String,
    pub x_label: String,
    pub y_label: String,
    pub width: f64,
    pub height: f64,
    pub facet: FacetWrap,
    pub panels: Vec<PanelSpec>,
}

/// Compile a `PlotSpec` into a device-independent `PlotIr` display list.
pub fn compile_plot(spec: &PlotSpec) -> PlotIr {
    let mut ir = PlotIr::new(spec.width, spec.height, &spec.title);
    ir.push(PlotCmd::Rect {
        x: 0.0,
        y: 0.0,
        w: spec.width,
        h: spec.height,
        fill: Some(BG_GROUND),
        stroke: Some(BORDER_SUBTLE),
        stroke_width: 1.0,
    });
    ir.push(PlotCmd::Text {
        x: 14.0,
        y: 20.0,
        text: spec.title.clone(),
        color: TEXT_PRIMARY,
        size: 13.0,
        align: TextAlign::Start,
    });

    let pad_top = 30.0;
    let pad_bot = 26.0;
    let pad_side = 12.0;
    let inner_w = (spec.width - 2.0 * pad_side).max(60.0);
    let inner_h = (spec.height - pad_top - pad_bot).max(60.0);
    let boxes = spec
        .facet
        .layout(pad_side, pad_top, inner_w, inner_h, spec.panels.len());

    for (panel, rect) in spec.panels.iter().zip(boxes.iter()) {
        compile_panel(&mut ir, panel, *rect);
    }

    ir.push(PlotCmd::Text {
        x: spec.width * 0.5,
        y: spec.height - 8.0,
        text: {
            let mut t = String::with_capacity(spec.x_label.len() + spec.y_label.len() + 3);
            t.push_str(&spec.x_label);
            t.push_str(" | ");
            t.push_str(&spec.y_label);
            t
        },
        color: TEXT_MUTED,
        size: 10.0,
        align: TextAlign::Center,
    });
    ir
}

fn compile_panel(ir: &mut PlotIr, panel: &PanelSpec, rect: FacetPanel) {
    ir.push(PlotCmd::Rect {
        x: rect.x,
        y: rect.y,
        w: rect.w,
        h: rect.h,
        fill: Some(BG_SURFACE),
        stroke: Some(BORDER_SUBTLE),
        stroke_width: 1.0,
    });
    ir.push(PlotCmd::Text {
        x: rect.x + 8.0,
        y: rect.y + 14.0,
        text: panel.title.clone(),
        color: TEXT_PRIMARY,
        size: 11.0,
        align: TextAlign::Start,
    });

    let px0 = rect.x + 38.0;
    let px1 = rect.x + rect.w - 10.0;
    let py0 = rect.y + 22.0;
    let py1 = rect.y + rect.h - 22.0;
    if px1 <= px0 || py1 <= py0 {
        return;
    }
    emit_axes(ir, panel, px0, px1, py0, py1);

    ir.push(PlotCmd::ClipPush {
        x: px0,
        y: py0,
        w: px1 - px0,
        h: py1 - py0,
    });
    for layer in &panel.layers {
        emit_layer(ir, panel, layer, px0, px1, py0, py1);
    }
    ir.push(PlotCmd::ClipPop);
}

fn emit_axes(ir: &mut PlotIr, panel: &PanelSpec, px0: f64, px1: f64, py0: f64, py1: f64) {
    for t in panel.y_domain.ticks(panel.y_scale, 4) {
        let py = panel.y_domain.map_px(t, panel.y_scale, py1, py0);
        ir.push(PlotCmd::Line {
            x1: px0,
            y1: py,
            x2: px1,
            y2: py,
            stroke: BORDER_SUBTLE,
            width: 0.7,
            dashed: false,
        });
        ir.push(PlotCmd::Text {
            x: px0 - 4.0,
            y: py + 3.0,
            text: fmt_fixed2(t),
            color: TEXT_MUTED,
            size: 9.0,
            align: TextAlign::End,
        });
    }
    for t in panel.x_domain.ticks(panel.x_scale, 4) {
        let px = panel.x_domain.map_px(t, panel.x_scale, px0, px1);
        ir.push(PlotCmd::Text {
            x: px,
            y: py1 + 12.0,
            text: fmt_fixed2(t),
            color: TEXT_MUTED,
            size: 9.0,
            align: TextAlign::Center,
        });
    }
}

fn emit_layer(
    ir: &mut PlotIr,
    panel: &PanelSpec,
    layer: &Layer,
    px0: f64,
    px1: f64,
    py0: f64,
    py1: f64,
) {
    let map_x = |v: f64| panel.x_domain.map_px(v, panel.x_scale, px0, px1);
    let map_y = |v: f64| panel.y_domain.map_px(v, panel.y_scale, py1, py0);

    match layer.stat {
        StatKind::Bin { bins } => emit_bin_stat(ir, layer, bins, &map_x, &map_y),
        StatKind::Boxplot => emit_boxplot_stat(ir, layer, &map_x, &map_y),
        StatKind::Summary => emit_summary_stat(ir, layer, &map_x, &map_y),
        StatKind::Identity => emit_identity_mark(ir, layer, &map_x, &map_y),
    }
}

fn emit_bin_stat(
    ir: &mut PlotIr,
    layer: &Layer,
    bins: usize,
    map_x: &impl Fn(f64) -> f64,
    map_y: &impl Fn(f64) -> f64,
) {
    let base_y = map_y(0.0);
    for b in compute_bins(&layer.xs, bins) {
        let x0 = map_x(b.x0);
        let x1 = map_x(b.x1);
        let y_top = map_y(b.count as f64);
        ir.push(PlotCmd::Rect {
            x: x0.min(x1),
            y: y_top.min(base_y),
            w: (x1 - x0).abs().max(1.0),
            h: (base_y - y_top).abs(),
            fill: Some(layer.color),
            stroke: Some(BG_GROUND),
            stroke_width: 0.8,
        });
    }
}

fn emit_boxplot_stat(
    ir: &mut PlotIr,
    layer: &Layer,
    map_x: &impl Fn(f64) -> f64,
    map_y: &impl Fn(f64) -> f64,
) {
    let Some(bx) = compute_boxplot(&layer.ys) else {
        return;
    };
    let cx = map_x(layer.xs.first().copied().unwrap_or(0.5));
    let half_w = 14.0;
    ir.push(PlotCmd::Line {
        x1: cx,
        y1: map_y(bx.min),
        x2: cx,
        y2: map_y(bx.max),
        stroke: layer.color,
        width: 1.4,
        dashed: false,
    });
    let y_q3 = map_y(bx.q3);
    let y_q1 = map_y(bx.q1);
    ir.push(PlotCmd::Rect {
        x: cx - half_w,
        y: y_q3.min(y_q1),
        w: half_w * 2.0,
        h: (y_q1 - y_q3).abs().max(2.0),
        fill: Some(layer.color),
        stroke: Some(TEXT_PRIMARY),
        stroke_width: 1.0,
    });
    ir.push(PlotCmd::Line {
        x1: cx - half_w,
        y1: map_y(bx.median),
        x2: cx + half_w,
        y2: map_y(bx.median),
        stroke: BG_GROUND,
        width: 2.0,
        dashed: false,
    });
}

fn emit_summary_stat(
    ir: &mut PlotIr,
    layer: &Layer,
    map_x: &impl Fn(f64) -> f64,
    map_y: &impl Fn(f64) -> f64,
) {
    let sm = compute_summary(&layer.ys);
    if sm.n == 0 {
        return;
    }
    let cx = map_x(layer.xs.first().copied().unwrap_or(0.5));
    ir.push(PlotCmd::Line {
        x1: cx,
        y1: map_y(sm.mean - sm.std_dev),
        x2: cx,
        y2: map_y(sm.mean + sm.std_dev),
        stroke: layer.color,
        width: 1.6,
        dashed: false,
    });
    ir.push(PlotCmd::Circle {
        cx,
        cy: map_y(sm.mean),
        r: 4.5,
        fill: layer.color,
        stroke: Some(TEXT_PRIMARY),
    });
}

fn emit_identity_mark(
    ir: &mut PlotIr,
    layer: &Layer,
    map_x: &impl Fn(f64) -> f64,
    map_y: &impl Fn(f64) -> f64,
) {
    match layer.mark {
        MarkKind::Point => emit_points(ir, layer, map_x, map_y),
        MarkKind::Path => emit_path(ir, layer, map_x, map_y),
        MarkKind::Rect => emit_rects(ir, layer, map_x, map_y),
        MarkKind::Segment => emit_segments(ir, layer, map_x, map_y),
        MarkKind::Text => emit_texts(ir, layer, map_x, map_y),
    }
}

fn emit_points(
    ir: &mut PlotIr,
    layer: &Layer,
    map_x: &impl Fn(f64) -> f64,
    map_y: &impl Fn(f64) -> f64,
) {
    let n = layer.xs.len().min(layer.ys.len());
    for i in 0..n {
        let fill = layer.colors.get(i).copied().unwrap_or(layer.color);
        ir.push(PlotCmd::Circle {
            cx: map_x(layer.xs[i]),
            cy: map_y(layer.ys[i]),
            r: layer.radius,
            fill,
            stroke: Some(BG_GROUND),
        });
    }
}

fn emit_path(
    ir: &mut PlotIr,
    layer: &Layer,
    map_x: &impl Fn(f64) -> f64,
    map_y: &impl Fn(f64) -> f64,
) {
    let n = layer.xs.len().min(layer.ys.len());
    for i in 1..n {
        ir.push(PlotCmd::Line {
            x1: map_x(layer.xs[i - 1]),
            y1: map_y(layer.ys[i - 1]),
            x2: map_x(layer.xs[i]),
            y2: map_y(layer.ys[i]),
            stroke: layer.color,
            width: layer.stroke_width,
            dashed: layer.dashed,
        });
    }
}

fn emit_rects(
    ir: &mut PlotIr,
    layer: &Layer,
    map_x: &impl Fn(f64) -> f64,
    map_y: &impl Fn(f64) -> f64,
) {
    let n = layer
        .xs
        .len()
        .min(layer.ys.len())
        .min(layer.x2s.len())
        .min(layer.y2s.len());
    for i in 0..n {
        let x0 = map_x(layer.xs[i]);
        let x1 = map_x(layer.x2s[i]);
        let y0 = map_y(layer.ys[i]);
        let y1 = map_y(layer.y2s[i]);
        let fill = layer.colors.get(i).copied().unwrap_or(layer.color);
        ir.push(PlotCmd::Rect {
            x: x0.min(x1),
            y: y0.min(y1),
            w: (x1 - x0).abs().max(1.0),
            h: (y1 - y0).abs().max(1.0),
            fill: Some(fill),
            stroke: Some(BG_GROUND),
            stroke_width: 0.6,
        });
    }
}

fn emit_segments(
    ir: &mut PlotIr,
    layer: &Layer,
    map_x: &impl Fn(f64) -> f64,
    map_y: &impl Fn(f64) -> f64,
) {
    let n = layer
        .xs
        .len()
        .min(layer.ys.len())
        .min(layer.x2s.len())
        .min(layer.y2s.len());
    for i in 0..n {
        ir.push(PlotCmd::Line {
            x1: map_x(layer.xs[i]),
            y1: map_y(layer.ys[i]),
            x2: map_x(layer.x2s[i]),
            y2: map_y(layer.y2s[i]),
            stroke: layer.color,
            width: layer.stroke_width,
            dashed: layer.dashed,
        });
    }
}

fn emit_texts(
    ir: &mut PlotIr,
    layer: &Layer,
    map_x: &impl Fn(f64) -> f64,
    map_y: &impl Fn(f64) -> f64,
) {
    let n = layer.xs.len().min(layer.ys.len()).min(layer.labels.len());
    for i in 0..n {
        ir.push(PlotCmd::Text {
            x: map_x(layer.xs[i]),
            y: map_y(layer.ys[i]),
            text: layer.labels[i].clone(),
            color: layer.color,
            size: 10.0,
            align: TextAlign::Start,
        });
    }
}

/// Composed Preset 1: Histogram (`Bin` + `Rect`).
pub fn histogram_spec(title: &str, values: &[f64], bins: usize, w: f64, h: f64) -> PlotSpec {
    let computed = compute_bins(values, bins);
    let max_c = computed.iter().map(|b| b.count).max().unwrap_or(1) as f64;
    let x_dom = Domain::from_values(values, 0.02);
    let mut layer = Layer::base(
        MarkKind::Rect,
        StatKind::Bin { bins },
        values.to_vec(),
        Vec::new(),
        ACCENT,
    );
    layer.stroke_width = 1.0;
    PlotSpec {
        title: title.into(),
        x_label: "value".into(),
        y_label: "count".into(),
        width: w,
        height: h,
        facet: FacetWrap {
            cols: 1,
            gap_x: 8.0,
            gap_y: 8.0,
        },
        panels: vec![PanelSpec {
            title: "Distribution".into(),
            x_domain: x_dom,
            y_domain: Domain::new(0.0, max_c * 1.1),
            x_scale: AxisScale::Linear,
            y_scale: AxisScale::Linear,
            layers: vec![layer],
        }],
    }
}

/// Composed Preset 2: Bar chart (`Identity` + `Rect`).
pub fn bar_spec(title: &str, heights: &[f64], w: f64, h: f64) -> PlotSpec {
    let n = heights.len().max(1);
    let max_y = heights
        .iter()
        .copied()
        .fold(1.0_f64, |acc, v| acc.max(v.abs()));
    let mut layer = Layer::base(
        MarkKind::Rect,
        StatKind::Identity,
        (0..heights.len()).map(|i| i as f64 + 0.1).collect(),
        vec![0.0; heights.len()],
        ACCENT,
    );
    layer.x2s = (0..heights.len()).map(|i| i as f64 + 0.9).collect();
    layer.y2s = heights.to_vec();
    layer.colors = (0..heights.len()).map(discrete_color).collect();
    PlotSpec {
        title: title.into(),
        x_label: "category".into(),
        y_label: "value".into(),
        width: w,
        height: h,
        facet: FacetWrap {
            cols: 1,
            gap_x: 8.0,
            gap_y: 8.0,
        },
        panels: vec![PanelSpec {
            title: "Bars".into(),
            x_domain: Domain::new(0.0, n as f64),
            y_domain: Domain::new(0.0, max_y * 1.1),
            x_scale: AxisScale::Linear,
            y_scale: AxisScale::Linear,
            layers: vec![layer],
        }],
    }
}

/// Composed Preset 3: Heatmap (`Identity` + `Rect` + OKLCh LUT).
pub fn heatmap_spec(
    title: &str,
    rows: usize,
    cols: usize,
    grid: &[f64],
    w: f64,
    h: f64,
) -> PlotSpec {
    let r = rows.max(1);
    let c = cols.max(1);
    let dom = Domain::from_values(grid, 0.0);
    let mut layer = Layer::base(MarkKind::Rect, StatKind::Identity, vec![], vec![], ACCENT);
    for row in 0..r {
        for col in 0..c {
            let val = grid.get(row * c + col).copied().unwrap_or(0.0);
            layer.xs.push(col as f64);
            layer.x2s.push((col + 1) as f64);
            layer.ys.push(row as f64);
            layer.y2s.push((row + 1) as f64);
            layer
                .colors
                .push(oklch_sample(dom.normalize(val, AxisScale::Linear)));
        }
    }
    PlotSpec {
        title: title.into(),
        x_label: "col".into(),
        y_label: "row".into(),
        width: w,
        height: h,
        facet: FacetWrap {
            cols: 1,
            gap_x: 8.0,
            gap_y: 8.0,
        },
        panels: vec![PanelSpec {
            title: "Heatmap".into(),
            x_domain: Domain::new(0.0, c as f64),
            y_domain: Domain::new(0.0, r as f64),
            x_scale: AxisScale::Linear,
            y_scale: AxisScale::Linear,
            layers: vec![layer],
        }],
    }
}

/// Composed Preset 4: Boxplot (`Boxplot` + `Summary` overlay).
pub fn boxplot_spec(title: &str, groups: &[Vec<f64>], w: f64, h: f64) -> PlotSpec {
    let all_vals: Vec<f64> = groups.iter().flatten().copied().collect();
    let y_dom = Domain::from_values(&all_vals, 0.1);
    let mut layers = Vec::new();
    for (idx, g) in groups.iter().enumerate() {
        let mut bx = Layer::base(
            MarkKind::Rect,
            StatKind::Boxplot,
            vec![idx as f64 + 0.5],
            g.clone(),
            discrete_color(idx),
        );
        bx.stroke_width = 1.2;
        layers.push(bx);
    }
    PlotSpec {
        title: title.into(),
        x_label: "group".into(),
        y_label: "value".into(),
        width: w,
        height: h,
        facet: FacetWrap {
            cols: 1,
            gap_x: 8.0,
            gap_y: 8.0,
        },
        panels: vec![PanelSpec {
            title: "Quartiles".into(),
            x_domain: Domain::new(0.0, groups.len().max(1) as f64),
            y_domain: y_dom,
            x_scale: AxisScale::Linear,
            y_scale: AxisScale::Linear,
            layers,
        }],
    }
}

/// Composed Preset 5: Volcano (`Point` + threshold `Segment`s + `Text` callouts).
///
/// `(fc_min, q_min)` are the |log2FC| and -log10(q) a point needs to be highlighted. Each is
/// drawn as a dashed line where the axes reach it.
pub fn volcano_spec(
    title: &str,
    log2fc: &[f64],
    neg_log10_q: &[f64],
    labels: &[String],
    (fc_min, q_min): (f64, f64),
    w: f64,
    h: f64,
) -> PlotSpec {
    let x_dom = Domain::from_values(log2fc, 0.1);
    let y_dom = Domain::from_values(neg_log10_q, 0.1);
    let mut pts = Layer::points(log2fc.to_vec(), neg_log10_q.to_vec(), TEXT_MUTED);
    pts.colors = log2fc
        .iter()
        .zip(neg_log10_q.iter())
        .map(|(&fc, &q)| {
            if fc.abs() >= fc_min && q >= q_min {
                CORAL
            } else {
                TEXT_MUTED
            }
        })
        .collect();
    let lines: Vec<[f64; 4]> = [
        [x_dom.min, q_min, x_dom.max, q_min],
        [-fc_min, y_dom.min, -fc_min, y_dom.max],
        [fc_min, y_dom.min, fc_min, y_dom.max],
    ]
    .into_iter()
    .filter(|l| (x_dom.min..=x_dom.max).contains(&l[0]) && (y_dom.min..=y_dom.max).contains(&l[1]))
    .collect();
    let end = |i: usize| lines.iter().map(|l| l[i]).collect::<Vec<f64>>();
    let thresh = Layer::segments(end(0), end(1), end(2), end(3), ACCENT, true);
    let callouts = Layer::text(
        log2fc.to_vec(),
        neg_log10_q.to_vec(),
        labels.to_vec(),
        TEXT_PRIMARY,
    );
    PlotSpec {
        title: title.into(),
        x_label: "log2FC".into(),
        y_label: "-log10(q)".into(),
        width: w,
        height: h,
        facet: FacetWrap {
            cols: 1,
            gap_x: 8.0,
            gap_y: 8.0,
        },
        panels: vec![PanelSpec {
            title: "Differential".into(),
            x_domain: x_dom,
            y_domain: y_dom,
            x_scale: AxisScale::Linear,
            y_scale: AxisScale::Linear,
            layers: vec![pts, thresh, callouts],
        }],
    }
}

#[cfg(test)]
mod boxplot_stat_geometry_pins_586 {
    use super::*;

    #[test]
    fn boxplot_draws_whisker_box_and_median_at_quartile_heights() {
        // map_x(v) = 100 v (cx = 50), map_y(v) = 100 - 10 v. Quartiles 1.75, 2.5, 3.25 are exact.
        let map_x = |value: f64| value * 100.0;
        let map_y = |value: f64| 100.0 - value * 10.0;
        let mut layer = Layer::points(vec![0.5], vec![1.0, 2.0, 3.0, 4.0], CORAL);
        layer.stat = StatKind::Boxplot;
        let mut ir = PlotIr::new(0.0, 0.0, "");
        emit_boxplot_stat(&mut ir, &layer, &map_x, &map_y);
        assert_eq!(
            ir.cmds,
            vec![
                PlotCmd::Line {
                    x1: 50.0,
                    y1: 90.0,
                    x2: 50.0,
                    y2: 60.0,
                    stroke: CORAL,
                    width: 1.4,
                    dashed: false,
                },
                PlotCmd::Rect {
                    x: 36.0,
                    y: 67.5,
                    w: 28.0,
                    h: 15.0,
                    fill: Some(CORAL),
                    stroke: Some(TEXT_PRIMARY),
                    stroke_width: 1.0,
                },
                PlotCmd::Line {
                    x1: 36.0,
                    y1: 75.0,
                    x2: 64.0,
                    y2: 75.0,
                    stroke: BG_GROUND,
                    width: 2.0,
                    dashed: false,
                },
            ]
        );
    }
}

#[cfg(test)]
mod emit_box_rects_pins_581 {
    use super::*;

    #[test]
    fn rects_stop_at_the_shortest_of_four_arrays() {
        // map_x(v) = 10 v, map_y(v) = 100 - 10 v. xs and ys hold 3 entries, x2s and y2s hold 2.
        let map_x = |value: f64| value * 10.0;
        let map_y = |value: f64| 100.0 - value * 10.0;
        let mut layer = Layer::base(
            MarkKind::Rect,
            StatKind::Identity,
            vec![0.0, 1.0, 2.0],
            vec![0.0, 2.0, 0.0],
            CORAL,
        );
        layer.x2s = vec![1.0, 3.0];
        layer.y2s = vec![1.0, 4.0];
        let mut ir = PlotIr::new(0.0, 0.0, "");
        emit_rects(&mut ir, &layer, &map_x, &map_y);
        let rect = |x: f64, y: f64, w: f64, h: f64| PlotCmd::Rect {
            x,
            y,
            w,
            h,
            fill: Some(CORAL),
            stroke: Some(BG_GROUND),
            stroke_width: 0.6,
        };
        assert_eq!(
            ir.cmds,
            vec![rect(0.0, 90.0, 10.0, 10.0), rect(10.0, 60.0, 20.0, 20.0)]
        );
    }
}

#[cfg(test)]
mod emit_geometry_pins_575 {
    use super::*;

    #[test]
    fn path_draws_one_segment_per_pair_up_to_shortest_series() {
        let map_x = |value: f64| value * 10.0;
        let map_y = |value: f64| 100.0 - value * 10.0;
        // Four xs but three ys: only three points count, so two segments.
        let layer = Layer::path(vec![0.0, 1.0, 2.0, 3.0], vec![1.0, 3.0, 2.0], CORAL);
        let mut ir = PlotIr::new(0.0, 0.0, "");
        emit_path(&mut ir, &layer, &map_x, &map_y);
        assert_eq!(
            ir.cmds,
            vec![
                PlotCmd::Line {
                    x1: 0.0,
                    y1: 90.0,
                    x2: 10.0,
                    y2: 70.0,
                    stroke: CORAL,
                    width: 1.8,
                    dashed: false
                },
                PlotCmd::Line {
                    x1: 10.0,
                    y1: 70.0,
                    x2: 20.0,
                    y2: 80.0,
                    stroke: CORAL,
                    width: 1.8,
                    dashed: false
                },
            ]
        );
    }
}

#[cfg(test)]
mod compile_frame_pins_566 {
    use super::*;
    use crate::ir::TextAlign::{Center, Start};
    #[test]
    fn tiny_panels_keep_frame_and_title_but_skip_axes_and_clip() {
        let mut spec = histogram_spec("Mixed", &[1.0, 2.0], 2, 600.0, 200.0);
        spec.facet.cols = 2;
        spec.facet.gap_x = 560.0;
        spec.panels.push(spec.panels[0].clone());
        let frame = |px: f64, py: f64, pw: f64, ph: f64, fill: Color| PlotCmd::Rect {
            x: px,
            y: py,
            w: pw,
            h: ph,
            fill: Some(fill),
            stroke: Some(BORDER_SUBTLE),
            stroke_width: 1.0,
        };
        let label = |px: f64, py: f64, text: &str, color: Color, size: f64, align: TextAlign| {
            PlotCmd::Text {
                x: px,
                y: py,
                text: text.into(),
                color,
                size,
                align,
            }
        };
        assert_eq!(
            compile_plot(&spec).cmds,
            vec![
                frame(0.0, 0.0, 600.0, 200.0, BG_GROUND),
                label(14.0, 20.0, "Mixed", TEXT_PRIMARY, 13.0, TextAlign::Start),
                frame(12.0, 30.0, 24.0, 144.0, BG_SURFACE),
                label(20.0, 44.0, "Distribution", TEXT_PRIMARY, 11.0, Start),
                frame(596.0, 30.0, 24.0, 144.0, BG_SURFACE),
                label(604.0, 44.0, "Distribution", TEXT_PRIMARY, 11.0, Start),
                label(300.0, 192.0, "value | count", TEXT_MUTED, 10.0, Center),
            ]
        );
    }
}

#[cfg(test)]
mod heatmap_boxplot_pins_560 {
    use super::*;

    fn near(got: &[f64], want: &[f64]) -> bool {
        got.len() == want.len() && got.iter().zip(want).all(|(g, w)| (g - w).abs() < 1e-9)
    }

    #[test]
    fn heatmap_2x3_cells_are_row_major_unit_rects() {
        // Two rows, three columns: cell i sits at row i / 3 and column i % 3.
        let spec = heatmap_spec("H", 2, 3, &[0.0, 1.0, 2.0, 3.0, 4.0, 5.0], 100.0, 80.0);
        let panel = &spec.panels[0];
        let layer = &panel.layers[0];
        assert_eq!(layer.mark, MarkKind::Rect);
        assert_eq!(layer.xs, [0.0, 1.0, 2.0, 0.0, 1.0, 2.0]);
        assert_eq!(layer.x2s, [1.0, 2.0, 3.0, 1.0, 2.0, 3.0]);
        assert_eq!(layer.ys, [0.0, 0.0, 0.0, 1.0, 1.0, 1.0]);
        assert_eq!(layer.y2s, [1.0, 1.0, 1.0, 2.0, 2.0, 2.0]);
        assert_eq!(layer.colors.len(), 6);
        // The x domain spans the 3 columns and the y domain the 2 rows.
        assert_eq!(panel.x_domain, Domain::new(0.0, 3.0));
        assert_eq!(panel.y_domain, Domain::new(0.0, 2.0));
    }

    #[test]
    fn boxplot_layers_sit_at_group_centres_and_keep_empty_groups() {
        let groups = [vec![1.0, 2.0, 3.0, 4.0], vec![]];
        let spec = boxplot_spec("B", &groups, 400.0, 220.0);
        let panel = &spec.panels[0];
        // One layer per group, even an empty one; group i is centred at x = i + 0.5.
        assert_eq!(panel.layers.len(), 2);
        let first = &panel.layers[0];
        let second = &panel.layers[1];
        assert_eq!(first.xs, [0.5]);
        assert_eq!(second.xs, [1.5]);
        assert_eq!(first.ys, [1.0, 2.0, 3.0, 4.0]);
        assert!(second.ys.is_empty());
        assert_eq!(first.stat, StatKind::Boxplot);
        assert_eq!(first.stroke_width, 1.2);
        assert_eq!(panel.x_domain, Domain::new(0.0, 2.0));
        // Values 1 to 4 have span 3 and pad 0.1 of it: 1 - 0.3 and 4 + 0.3.
        assert!(near(&[panel.y_domain.min, panel.y_domain.max], &[0.7, 4.3]));
    }
}

#[cfg(test)]
mod bin_stat_pins_536 {
    use super::*;

    #[test]
    fn bin_bars_map_to_pixel_rects() {
        // Inner box x 50..378, y 52..172: map_x(v) = 50 + 82 v, map_y(v) = 172 - 30 v.
        // Bins [0, 1.5) and [1.5, 3] hold 2 values each, so both bars top out at y 112.
        let mut spec = histogram_spec("H", &[0.0, 1.0, 2.0, 3.0], 2, 400.0, 220.0);
        spec.panels[0].x_domain = Domain::new(0.0, 4.0);
        spec.panels[0].y_domain = Domain::new(0.0, 4.0);
        let ir = compile_plot(&spec);
        let clip = ir
            .cmds
            .iter()
            .position(|cmd| matches!(cmd, PlotCmd::ClipPush { .. }))
            .expect("panel clip push");
        // Every value is an exact binary fraction, so whole-command equality is exact.
        let bar = |left: f64, top: f64| PlotCmd::Rect {
            x: left,
            y: top,
            w: 123.0,
            h: 60.0,
            fill: Some(ACCENT),
            stroke: Some(BG_GROUND),
            stroke_width: 0.8,
        };
        assert_eq!(
            ir.cmds[clip + 1..clip + 3],
            [bar(50.0, 112.0), bar(173.0, 112.0)]
        );
        // Exactly two bars: the next command after the second bar closes the clip.
        assert!(matches!(ir.cmds[clip + 3], PlotCmd::ClipPop));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::BLUE;

    #[test]
    fn all_composed_presets_and_stats_compile_to_svg() {
        let h_ir = compile_plot(&histogram_spec(
            "Hist",
            &[1.0, 2.0, 2.5, 4.0],
            3,
            400.0,
            220.0,
        ));
        assert!(h_ir.to_svg().contains("<rect"));

        let b_ir = compile_plot(&bar_spec("Bars", &[2.0, 5.0, 3.0], 400.0, 220.0));
        assert!(b_ir.to_svg().contains("<rect"));

        let hm_ir = compile_plot(&heatmap_spec(
            "Heat",
            2,
            2,
            &[0.0, 0.5, 1.0, 0.2],
            400.0,
            220.0,
        ));
        assert!(hm_ir.cmds.len() > 8);

        let bx_ir = compile_plot(&boxplot_spec(
            "Box",
            &[vec![1.0, 2.0, 3.0, 4.0], vec![]],
            400.0,
            220.0,
        ));
        assert!(bx_ir.to_svg().contains("<line"));

        let volcano = |limits: (f64, f64)| {
            volcano_spec(
                "Volcano",
                &[-2.0, 0.1, 2.2],
                &[2.5, 0.4, 3.1],
                &["G1".into(), "G2".into(), "G3".into()],
                limits,
                400.0,
                220.0,
            )
        };
        let v_spec = volcano((1.0, 1.3));
        let v_ir = compile_plot(&v_spec);
        assert!(v_ir.to_svg().contains("G1"));
        // Either threshold moves its line; one past the axes draws no line and lights no point.
        for limits in [(2.1, 1.3), (1.0, 2.8)] {
            assert_ne!(compile_plot(&volcano(limits)), v_ir, "{limits:?}");
        }
        assert_eq!(v_spec.panels[0].layers[1].xs.len(), 3);
        let beyond = volcano((9.0, 300.0));
        assert!(beyond.panels[0].layers[1].xs.is_empty());
        assert!(beyond.panels[0].layers[0]
            .colors
            .iter()
            .all(|&c| c == TEXT_MUTED));

        // Exercise Path, Summary (non-empty + empty), and tiny panel early return
        let summary_layer = Layer::base(
            MarkKind::Point,
            StatKind::Summary,
            vec![0.5],
            vec![1.0, 2.0, 3.0],
            BLUE,
        );
        let empty_summary =
            Layer::base(MarkKind::Point, StatKind::Summary, vec![0.5], vec![], BLUE);
        let path_layer = Layer::path(vec![0.0, 0.5, 1.0], vec![1.0, 2.0, 1.5], ACCENT);
        let spec = PlotSpec {
            title: "Mixed".into(),
            x_label: "x".into(),
            y_label: "y".into(),
            width: 320.0,
            height: 200.0,
            facet: FacetWrap {
                cols: 1,
                gap_x: 6.0,
                gap_y: 6.0,
            },
            panels: vec![PanelSpec {
                title: "P".into(),
                x_domain: Domain::new(0.0, 1.0),
                y_domain: Domain::new(0.0, 4.0),
                x_scale: AxisScale::Linear,
                y_scale: AxisScale::Linear,
                layers: vec![summary_layer, empty_summary, path_layer],
            }],
        };
        assert!(!compile_plot(&spec).digest_hex().is_empty());

        let tiny = PlotSpec {
            width: 40.0,
            height: 40.0,
            facet: FacetWrap {
                cols: 2,
                gap_x: 80.0,
                gap_y: 80.0,
            },
            panels: vec![spec.panels[0].clone(), spec.panels[0].clone()],
            ..spec
        };
        assert!(compile_plot(&tiny).to_svg().starts_with("<svg"));
    }
}

#[cfg(test)]
mod bar_histogram_pins_534 {
    use super::*;

    fn near(got: &[f64], want: &[f64]) -> bool {
        got.len() == want.len() && got.iter().zip(want).all(|(g, w)| (g - w).abs() < 1e-9)
    }

    #[test]
    fn bar_negative_height_domain_follows_abs() {
        let spec = bar_spec("Bars", &[-6.0, 2.0], 400.0, 220.0);
        let panel = &spec.panels[0];
        // The y-max fold uses abs(), so the -6 bar sets the top: 6 * 1.1 = 6.6.
        assert!(near(&[panel.y_domain.min, panel.y_domain.max], &[0.0, 6.6]));
        assert!(near(&[panel.x_domain.min, panel.x_domain.max], &[0.0, 2.0]));
        let layer = &panel.layers[0];
        assert!(near(&layer.xs, &[0.1, 1.1]));
        assert!(near(&layer.x2s, &[0.9, 1.9]));
        assert!(near(&layer.ys, &[0.0, 0.0]));
        // Heights keep their sign in the y2 positions.
        assert!(near(&layer.y2s, &[-6.0, 2.0]));
        assert_eq!(layer.colors.len(), 2);
    }

    #[test]
    fn histogram_domains_follow_bin_counts() {
        let spec = histogram_spec("Hist", &[1.0, 2.0, 2.5, 4.0], 3, 400.0, 220.0);
        let panel = &spec.panels[0];
        // Bin counts are [1, 2, 1]: the tallest bin is 2, so y max is 2 * 1.1.
        assert!(near(&[panel.y_domain.min, panel.y_domain.max], &[0.0, 2.2]));
        // Values pad by 0.02 of their span 3, giving 1 - 0.06 and 4 + 0.06.
        assert!(near(
            &[panel.x_domain.min, panel.x_domain.max],
            &[0.94, 4.06]
        ));
        assert_eq!(panel.layers[0].stat, StatKind::Bin { bins: 3 });
        assert_eq!(panel.layers[0].mark, MarkKind::Rect);
    }
}

#[cfg(test)]
mod volcano_pins_535 {
    use super::*;
    fn close(actual: &[f64], expected: &[f64]) {
        assert_eq!(actual.len(), expected.len(), "{actual:?}");
        for (a, e) in actual.iter().zip(expected) {
            assert!((a - e).abs() < 1e-9, "{actual:?} != {expected:?}");
        }
    }

    #[test]
    fn highlight_flips_exactly_at_both_thresholds() {
        let lfc = [1.0, -1.0, 0.98, 1.02];
        let nlq = [2.0, 2.05, 3.0, 1.95];
        let labels: [String; 4] = ["a".into(), "b".into(), "c".into(), "d".into()];
        let spec = volcano_spec("V", &lfc, &nlq, &labels, (1.0, 2.0), 400.0, 220.0);
        let colors = &spec.panels[0].layers[0].colors;
        assert_eq!(colors.as_slice(), [CORAL, CORAL, TEXT_MUTED, TEXT_MUTED]);
    }

    #[test]
    fn threshold_lines_drop_only_outside_the_axes() {
        let lfc = [1.0, -1.0, 0.99];
        let nlq = [2.0, 1.0, 5.0];
        let labels: [String; 3] = ["a".into(), "b".into(), "c".into()];
        let far_fc = volcano_spec("V", &lfc, &nlq, &labels, (5.0, 2.0), 400.0, 220.0);
        let horiz = &far_fc.panels[0].layers[1];
        close(&horiz.xs, &[-1.2]);
        close(&horiz.ys, &[2.0]);
        close(&horiz.x2s, &[1.2]);
        close(&horiz.y2s, &[2.0]);
        let far_q = volcano_spec("V", &lfc, &nlq, &labels, (1.0, 9.0), 400.0, 220.0);
        let verts = &far_q.panels[0].layers[1];
        close(&verts.xs, &[-1.0, 1.0]);
        close(&verts.ys, &[0.6, 0.6]);
        close(&verts.x2s, &[-1.0, 1.0]);
        close(&verts.y2s, &[5.4, 5.4]);
    }
}
