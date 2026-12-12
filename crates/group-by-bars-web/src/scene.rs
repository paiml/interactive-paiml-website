//! Pure timeline and layout for the group-by-bars plate.
//!
//! The plate is 10 s at 60 fps. Time `t` is milliseconds since the scene mounted.
//! Phases: rows fall into their group columns (0-2 s); bars grow in input order
//! with a stagger (2-6 s); the columns slide into display order (6-8 s); hold (8-10 s).
//! Everything here is a pure function of the payload and `t`, so a frame is reproducible.

use crate::payload::{Group, Order, Payload};

/// Canvas width in pixels (1080p plate).
pub const WIDTH: f64 = 1920.0;
/// Canvas height in pixels.
pub const HEIGHT: f64 = 1080.0;
/// Left edge of the chart area.
pub const CHART_LEFT: f64 = 160.0;
/// Width of the chart area.
pub const CHART_WIDTH: f64 = 1600.0;
/// Baseline y coordinate (pixels from the top).
pub const BASE_Y: f64 = 900.0;
/// Tallest bar, in pixels.
pub const MAX_BAR_HEIGHT: f64 = 680.0;
/// Most falling row markers drawn per group.
pub const MAX_DOTS: usize = 24;
/// Start of the grow phase.
pub const GROW_START_MS: f64 = 2000.0;
/// Delay between consecutive groups' grow animations.
pub const GROW_STAGGER_MS: f64 = 120.0;
/// Length of one bar's grow animation.
pub const GROW_MS: f64 = 1600.0;
/// Start of the sort phase.
pub const SORT_START_MS: f64 = 6000.0;
/// End of the sort phase.
pub const SORT_END_MS: f64 = 8000.0;
/// Plate length.
pub const END_MS: f64 = 10000.0;

const FALL_MS: f64 = 700.0;
const DOT_SIZE: f64 = 10.0;
const DOT_STAGGER_MS: f64 = 30.0;
const GROUP_FALL_STAGGER_MS: f64 = 60.0;

const BAR_RGBA: [f32; 4] = [0.486, 0.769, 1.0, 1.0];
const HIGHLIGHT_RGBA: [f32; 4] = [1.0, 0.690, 0.0, 1.0];
const DOT_RGBA: [f32; 4] = [0.769, 0.749, 0.702, 1.0];
const RULE_RGBA: [f32; 4] = [0.180, 0.169, 0.141, 1.0];

/// Page and canvas background, `#0a0a0a`. Cleared before the first paint so no frame is white.
pub const BACKGROUND_HEX: &str = "#0a0a0a";
/// The same background as clear-colour RGBA.
pub const BACKGROUND_RGBA: [f32; 4] = [10.0 / 255.0, 10.0 / 255.0, 10.0 / 255.0, 1.0];

/// One filled rectangle in pixel space (top-left origin) with RGBA colour.
#[derive(Clone, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub rgba: [f32; 4],
}

/// Which text a label carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LabelKind {
    Name,
    Value,
}

/// A text label anchored at the centre-bottom (`Name`) or centre-bottom of a bar (`Value`).
#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub kind: LabelKind,
    pub highlight: bool,
}

/// Everything drawn at one instant.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub rects: Vec<Rect>,
    pub labels: Vec<Label>,
}

/// Ease-out cubic on `[0, 1]`; inputs outside the range clamp.
#[must_use]
pub fn ease(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// Linear progress of `t` through `[start, start + len]`, clamped to `[0, 1]`.
#[must_use]
pub fn progress(t: f64, start: f64, len: f64) -> f64 {
    ((t - start) / len).clamp(0.0, 1.0)
}

/// Display slot of each group (indexed by input position) under the payload's order.
///
/// Ties on the measure fall back to key order, so the result is deterministic.
#[must_use]
pub fn ranks(payload: &Payload) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..payload.groups.len()).collect();
    idx.sort_by(|&a, &b| {
        let (ga, gb) = (&payload.groups[a], &payload.groups[b]);
        match payload.order {
            Order::Key => ga.key.cmp(&gb.key),
            Order::Asc => payload
                .value(ga)
                .total_cmp(&payload.value(gb))
                .then_with(|| ga.key.cmp(&gb.key)),
            Order::Desc => payload
                .value(gb)
                .total_cmp(&payload.value(ga))
                .then_with(|| ga.key.cmp(&gb.key)),
        }
    });
    let mut rank = vec![0; idx.len()];
    for (slot, &input) in idx.iter().enumerate() {
        rank[input] = slot;
    }
    rank
}

/// Printed text for one bar value.
#[must_use]
pub fn format_value(payload: &Payload, value: f64) -> String {
    format!("{value:.*}", payload.decimals())
}

/// Lay out one frame of the plate at time `t` (ms since mount).
pub fn frame(payload: &Payload, t: f64) -> Frame {
    let n = payload.groups.len();
    let rank = ranks(payload);
    let values: Vec<f64> = payload.groups.iter().map(|g| payload.value(g)).collect();
    let max = values
        .iter()
        .copied()
        .fold(0.0_f64, f64::max)
        .max(f64::MIN_POSITIVE);
    let slot_w = CHART_WIDTH / n as f64;
    let bar_w = slot_w * 0.6;
    let sort = ease(progress(t, SORT_START_MS, SORT_END_MS - SORT_START_MS));

    let mut rects = vec![Rect {
        x: CHART_LEFT,
        y: BASE_Y,
        w: CHART_WIDTH,
        h: 2.0,
        rgba: RULE_RGBA,
    }];
    let mut labels = Vec::with_capacity(2 * n);
    for (i, group) in payload.groups.iter().enumerate() {
        let slot = (rank[i] as f64 - i as f64).mul_add(sort, i as f64);
        let cx = (slot + 0.5).mul_add(slot_w, CHART_LEFT);
        let grow = ease(progress(
            t,
            (i as f64).mul_add(GROW_STAGGER_MS, GROW_START_MS),
            GROW_MS,
        ));
        let highlight = payload.highlight.as_deref() == Some(group.key.as_str());
        let bar_h = values[i] / max * MAX_BAR_HEIGHT * grow;
        let colour = if highlight { HIGHLIGHT_RGBA } else { BAR_RGBA };
        rects.push(Rect {
            x: cx - bar_w / 2.0,
            y: BASE_Y - bar_h,
            w: bar_w,
            h: bar_h,
            rgba: colour,
        });
        rects.extend(falling_rows(group, i, cx, grow, t));
        labels.push(Label {
            text: group.key.clone(),
            x: cx,
            y: BASE_Y + 18.0,
            kind: LabelKind::Name,
            highlight,
        });
        labels.push(Label {
            text: format_value(payload, values[i]),
            x: cx,
            y: BASE_Y - bar_h - 28.0,
            kind: LabelKind::Value,
            highlight,
        });
    }
    Frame { rects, labels }
}

/// Row markers for one group: they fall in, then fade as the bar grows.
fn falling_rows(group: &Group, index: usize, cx: f64, grow: f64, t: f64) -> Vec<Rect> {
    let dots = (group.count as usize).min(MAX_DOTS);
    (0..dots)
        .filter_map(|j| {
            let start = (j as f64).mul_add(DOT_STAGGER_MS, index as f64 * GROUP_FALL_STAGGER_MS);
            let fall = ease(progress(t, start, FALL_MS));
            let alpha = (fall * (1.0 - grow)) as f32;
            if alpha <= 0.0 {
                return None;
            }
            let target_y = ((j / 4) as f64).mul_add(-16.0, BASE_Y - 16.0);
            let y = (target_y + 40.0).mul_add(fall, -40.0);
            let x = ((j % 4) as f64 - 1.5).mul_add(18.0, cx);
            Some(Rect {
                x: x - DOT_SIZE / 2.0,
                y,
                w: DOT_SIZE,
                h: DOT_SIZE,
                rgba: [DOT_RGBA[0], DOT_RGBA[1], DOT_RGBA[2], alpha],
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payload(order: Order, groups: &str) -> Payload {
        Payload::parse(&format!(
            r#"{{"measure":"mean","order":"{}","groups":{groups}}}"#,
            match order {
                Order::Desc => "desc",
                Order::Asc => "asc",
                Order::Key => "key",
            }
        ))
        .expect("payload")
    }

    fn three(order: Order) -> Payload {
        let mut p = payload(
            order,
            r#"[{"key":"B","count":2,"sum":4.0},{"key":"A","count":3,"sum":9.0},{"key":"C","count":30,"sum":3.0}]"#,
        );
        p.highlight = Some("B".into());
        p
    }

    #[test]
    fn ease_and_progress_clamp() {
        assert_eq!(ease(-1.0), 0.0);
        assert_eq!(ease(2.0), 1.0);
        assert!((ease(0.5) - 0.875).abs() < 1e-12);
        assert_eq!(progress(0.0, 10.0, 5.0), 0.0);
        assert_eq!(progress(12.5, 10.0, 5.0), 0.5);
        assert_eq!(progress(99.0, 10.0, 5.0), 1.0);
    }

    #[test]
    fn ranks_follow_the_order() {
        // Input order is B, A, C with values 2.0, 3.0, 0.1 (mean of count and sum).
        assert_eq!(ranks(&three(Order::Desc)), vec![1, 0, 2]);
        assert_eq!(ranks(&three(Order::Asc)), vec![1, 2, 0]);
        assert_eq!(ranks(&three(Order::Key)), vec![1, 0, 2]);
    }

    #[test]
    fn ties_break_by_key() {
        let p = payload(
            Order::Desc,
            r#"[{"key":"Z","count":1,"sum":2.0},{"key":"M","count":1,"sum":2.0}]"#,
        );
        // Equal values: M sorts before Z under the key tie-break.
        assert_eq!(ranks(&p), vec![1, 0]);
        let asc = payload(
            Order::Asc,
            r#"[{"key":"Z","count":1,"sum":2.0},{"key":"M","count":1,"sum":2.0}]"#,
        );
        assert_eq!(ranks(&asc), vec![1, 0]);
    }

    #[test]
    fn format_value_uses_measure_decimals() {
        let p = three(Order::Desc);
        assert_eq!(format_value(&p, 3.08159), "3.08");
        let mut counts = p;
        counts.measure = crate::payload::Measure::Count;
        assert_eq!(format_value(&counts, 30.0), "30");
    }

    #[test]
    fn background_hex_matches_clear_colour() {
        // The CSS background and the WebGL clear colour must agree, or the first paint is not dark.
        let hex = BACKGROUND_HEX.trim_start_matches('#');
        let channel = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).unwrap();
        for (i, c) in [channel(0), channel(2), channel(4)].into_iter().enumerate() {
            let rgba_channel = (BACKGROUND_RGBA[i] * 255.0).round() as u8;
            assert_eq!(c, rgba_channel);
        }
        assert_eq!(BACKGROUND_RGBA[3], 1.0);
    }

    #[test]
    fn frame_at_start_has_no_bars_and_falling_rows() {
        let p = three(Order::Desc);
        let f = frame(&p, 0.0);
        // Baseline rule, then one bar per group (zero height at t = 0).
        assert_eq!(f.rects[0].h, 2.0);
        let bars: Vec<&Rect> = f
            .rects
            .iter()
            .skip(1)
            .filter(|r| r.rgba[0] > 0.4 && r.w > 10.0)
            .collect();
        assert_eq!(bars.len(), 3);
        assert!(bars.iter().all(|r| r.h == 0.0));
        // Row markers start at zero alpha, so none are drawn at t = 0.
        assert!(f.rects.iter().all(|r| r.w != DOT_SIZE));
        assert_eq!(f.labels.len(), 6);
    }

    #[test]
    fn frame_at_end_has_full_bars_sorted_and_highlighted() {
        let p = three(Order::Desc);
        let f = frame(&p, END_MS);
        // The highlight group B is accent-coloured.
        let highlighted: Vec<&Label> = f
            .labels
            .iter()
            .filter(|l| l.highlight && l.kind == LabelKind::Name)
            .collect();
        assert_eq!(highlighted.len(), 1);
        assert_eq!(highlighted[0].text, "B");
        // Full height for the tallest bar (A, mean 3.0), sorted to slot 0 (leftmost).
        let a_label = f
            .labels
            .iter()
            .find(|l| l.kind == LabelKind::Name && l.text == "A")
            .expect("A label");
        let b_label = f
            .labels
            .iter()
            .find(|l| l.kind == LabelKind::Name && l.text == "B")
            .expect("B label");
        let c_label = f
            .labels
            .iter()
            .find(|l| l.kind == LabelKind::Name && l.text == "C")
            .expect("C label");
        assert!(a_label.x < b_label.x && b_label.x < c_label.x);
        let a_value = f
            .labels
            .iter()
            .find(|l| l.kind == LabelKind::Value && l.text == "3.00")
            .expect("A value");
        assert!((a_value.y - (BASE_Y - MAX_BAR_HEIGHT - 28.0)).abs() < 1e-6);
        // Row markers are gone once the bars are full: no dot rects remain.
        assert!(f.rects.iter().all(|r| r.w != DOT_SIZE));
    }

    #[test]
    fn frame_mid_sort_interpolates_positions() {
        let p = three(Order::Desc);
        let end = frame(&p, END_MS);
        let mid = frame(&p, f64::midpoint(SORT_START_MS, SORT_END_MS));
        let start = frame(&p, SORT_START_MS);
        let x_of = |f: &Frame, name: &str| {
            f.labels
                .iter()
                .find(|l| l.kind == LabelKind::Name && l.text == name)
                .expect("label")
                .x
        };
        // Group C starts in slot 2 and ends in slot 2 (no move); B moves from slot 0 to slot 1.
        assert!((x_of(&start, "C") - x_of(&end, "C")).abs() < 1e-9);
        let b0 = x_of(&start, "B");
        let b1 = x_of(&mid, "B");
        let b2 = x_of(&end, "B");
        assert!(b0 < b1 && b1 < b2 || b0 > b1 && b1 > b2);
    }

    #[test]
    fn zero_values_do_not_divide_by_zero() {
        let p = payload(
            Order::Key,
            r#"[{"key":"A","count":0,"sum":0.0},{"key":"B","count":0,"sum":0.0}]"#,
        );
        let f = frame(&p, END_MS);
        assert!(f.rects.iter().all(|r| r.h.is_finite()));
        assert!(f.labels.iter().all(|l| !l.x.is_nan()));
    }

    #[test]
    fn row_markers_cap_at_max_dots() {
        let p = payload(Order::Key, r#"[{"key":"A","count":500,"sum":1000.0}]"#);
        // Mid-fall, before growth starts: dots are visible but capped.
        let f = frame(&p, 1000.0);
        let dots = f.rects.iter().filter(|r| r.w == DOT_SIZE).count();
        assert_eq!(dots, MAX_DOTS);
    }

    #[test]
    fn dots_are_hidden_before_they_start_falling() {
        let p = payload(Order::Key, r#"[{"key":"A","count":3,"sum":3.0}]"#);
        // At t = 0 the first dot has zero progress, so its alpha is 0 and it is skipped.
        let f = frame(&p, 0.0);
        assert!(f.rects.iter().all(|r| r.w != DOT_SIZE || r.rgba[3] == 0.0));
        // Mid fall, dots are partway down and visible.
        let mid = frame(&p, 300.0);
        assert!(mid.rects.iter().any(|r| r.w == DOT_SIZE && r.rgba[3] > 0.0));
    }

    #[test]
    fn group_without_highlight_uses_bar_colour() {
        let p = payload(Order::Key, r#"[{"key":"A","count":1,"sum":1.0}]"#);
        let f = frame(&p, END_MS);
        let bar = f
            .rects
            .iter()
            .find(|r| r.w > 10.0 && r.rgba[0] > 0.4 && r.h > 2.0)
            .expect("bar");
        assert_eq!(bar.rgba, BAR_RGBA);
        assert!(f.labels.iter().all(|l| !l.highlight));
    }
}
