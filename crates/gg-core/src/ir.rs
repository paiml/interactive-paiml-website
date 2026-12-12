//! Device-independent Display List (`PlotIr`), fixed-width text measurement,
//! `xml_escape()`d SVG serializer, and deterministic FNV-1a 64-bit digest.

use crate::color::Color;

/// Horizontal text alignment for `PlotCmd::Text`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextAlign {
    Start,
    Center,
    End,
}

impl TextAlign {
    /// SVG `text-anchor` attribute value.
    pub fn svg_anchor(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Center => "middle",
            Self::End => "end",
        }
    }
}

/// Device-independent text width measurement trait (stubbed in native tests).
pub trait TextMetrics {
    fn measure_width(&self, text: &str, font_size: f64) -> f64;
}

/// Deterministic monospace width estimator (`0.60 * font_size * chars`).
#[derive(Clone, Copy, Debug)]
pub struct FixedTextMetrics;

impl TextMetrics for FixedTextMetrics {
    fn measure_width(&self, text: &str, font_size: f64) -> f64 {
        (text.chars().count() as f64) * font_size * 0.60
    }
}

/// Single drawing command in `PlotIr`.
#[derive(Clone, Debug, PartialEq)]
pub enum PlotCmd {
    Rect {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        fill: Option<Color>,
        stroke: Option<Color>,
        stroke_width: f64,
    },
    Line {
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        stroke: Color,
        width: f64,
        dashed: bool,
    },
    Circle {
        cx: f64,
        cy: f64,
        r: f64,
        fill: Color,
        stroke: Option<Color>,
    },
    Text {
        x: f64,
        y: f64,
        text: String,
        color: Color,
        size: f64,
        align: TextAlign,
    },
    ClipPush {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
    },
    ClipPop,
}

/// Device-independent plot display list shared by Canvas2D, SVG export, and playback hashing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlotIr {
    pub width: f64,
    pub height: f64,
    pub title: String,
    pub cmds: Vec<PlotCmd>,
}

impl PlotIr {
    /// Create an empty display list with logical CSS dimensions.
    pub fn new(width: f64, height: f64, title: impl Into<String>) -> Self {
        Self {
            width,
            height,
            title: title.into(),
            cmds: Vec::new(),
        }
    }

    /// Push a drawing command.
    pub fn push(&mut self, cmd: PlotCmd) {
        self.cmds.push(cmd);
    }

    /// Serialize the display list to a self-contained, XML-escaped SVG string.
    pub fn to_svg(&self) -> String {
        let mut out = String::with_capacity(self.cmds.len() * 64 + 256);
        out.push_str("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 ");
        out.push_str(&fmt_coord(self.width));
        out.push(' ');
        out.push_str(&fmt_coord(self.height));
        out.push_str("\" width=\"");
        out.push_str(&fmt_coord(self.width));
        out.push_str("\" height=\"");
        out.push_str(&fmt_coord(self.height));
        out.push_str("\" role=\"img\" aria-label=\"");
        out.push_str(&xml_escape(&self.title));
        out.push_str("\">");
        let mut clip_id = 0usize;
        for cmd in &self.cmds {
            emit_svg_cmd(&mut out, cmd, &mut clip_id);
        }
        out.push_str("</svg>");
        out
    }

    /// Deterministic FNV-1a 64-bit hash over quantized display-list coordinates and primitives.
    pub fn fnv1a_64(&self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        fnv_f64(&mut h, self.width);
        fnv_f64(&mut h, self.height);
        fnv_bytes(&mut h, self.title.as_bytes());
        for cmd in &self.cmds {
            hash_cmd(&mut h, cmd);
        }
        h
    }

    /// 16-char lowercase hex display-list digest.
    pub fn digest_hex(&self) -> String {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let v = self.fnv1a_64();
        let mut s = String::with_capacity(16);
        for shift in (0..16).rev() {
            s.push(HEX[((v >> (shift * 4)) & 0xf) as usize] as char);
        }
        s
    }
}

fn push_u64_dec(out: &mut String, mut n: u64) {
    if n == 0 {
        out.push('0');
        return;
    }
    let mut buf = [0u8; 20];
    let mut len = 0;
    while n > 0 {
        buf[len] = b'0' + (n % 10) as u8;
        n /= 10;
        len += 1;
    }
    for &b in buf[..len].iter().rev() {
        out.push(b as char);
    }
}

/// Format a coordinate to 1 decimal place without `core::fmt::float`.
pub fn fmt_coord(v: f64) -> String {
    if !v.is_finite() {
        return "0.0".into();
    }
    let tenths = (v * 10.0).round() as i64;
    let abs = tenths.unsigned_abs();
    let mut s = String::with_capacity(12);
    if tenths < 0 {
        s.push('-');
    }
    push_u64_dec(&mut s, abs / 10);
    s.push('.');
    s.push((b'0' + (abs % 10) as u8) as char);
    s
}

/// Format a finite `f64` to 2 decimal places without `core::fmt::float`.
pub fn fmt_fixed2(v: f64) -> String {
    if !v.is_finite() {
        return "0.00".into();
    }
    let scaled = (v * 100.0).round() as i64;
    let abs = scaled.unsigned_abs();
    let mut s = String::with_capacity(12);
    if scaled < 0 {
        s.push('-');
    }
    push_u64_dec(&mut s, abs / 100);
    s.push('.');
    let rem = (abs % 100) as u8;
    s.push((b'0' + rem / 10) as char);
    s.push((b'0' + rem % 10) as char);
    s
}

const XML_ESCAPES: &[(char, &str)] = &[
    ('&', "&amp;"),
    ('<', "&lt;"),
    ('>', "&gt;"),
    ('"', "&quot;"),
    ('\'', "&#39;"),
];

/// Escape XML special characters for safe SVG text and attribute emission.
pub fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        if let Some(&(_, esc)) = XML_ESCAPES.iter().find(|&&(k, _)| k == ch) {
            out.push_str(esc);
        } else {
            out.push(ch);
        }
    }
    out
}

fn push_attr(out: &mut String, name: &str, val: &str) {
    out.push(' ');
    out.push_str(name);
    out.push_str("=\"");
    out.push_str(val);
    out.push('"');
}

fn emit_svg_clip_push(out: &mut String, clip_id: &mut usize, x: f64, y: f64, w: f64, h: f64) {
    *clip_id += 1;
    out.push_str("<defs><clipPath id=\"c");
    push_u64_dec(out, *clip_id as u64);
    out.push_str("\"><rect");
    push_attr(out, "x", &fmt_coord(x));
    push_attr(out, "y", &fmt_coord(y));
    push_attr(out, "width", &fmt_coord(w));
    push_attr(out, "height", &fmt_coord(h));
    out.push_str("/></clipPath></defs><g clip-path=\"url(#c");
    push_u64_dec(out, *clip_id as u64);
    out.push_str(")\">");
}

fn emit_svg_cmd(out: &mut String, cmd: &PlotCmd, clip_id: &mut usize) {
    emit_svg_shape(out, cmd);
    emit_svg_meta_cmd(out, cmd, clip_id);
}

fn emit_svg_shape(out: &mut String, cmd: &PlotCmd) {
    match cmd {
        PlotCmd::Rect {
            x,
            y,
            w,
            h,
            fill,
            stroke,
            stroke_width,
        } => emit_svg_rect(out, *x, *y, *w, *h, *fill, *stroke, *stroke_width),
        PlotCmd::Line {
            x1,
            y1,
            x2,
            y2,
            stroke,
            width,
            dashed,
        } => emit_svg_line(out, *x1, *y1, *x2, *y2, *stroke, *width, *dashed),
        PlotCmd::Circle {
            cx,
            cy,
            r,
            fill,
            stroke,
        } => emit_svg_circle(out, *cx, *cy, *r, *fill, *stroke),
        PlotCmd::Text { .. } | PlotCmd::ClipPush { .. } | PlotCmd::ClipPop => {}
    }
}

fn emit_svg_meta_cmd(out: &mut String, cmd: &PlotCmd, clip_id: &mut usize) {
    match cmd {
        PlotCmd::Text {
            x,
            y,
            text,
            color,
            size,
            align,
        } => emit_svg_text(out, *x, *y, text, *color, *size, *align),
        PlotCmd::ClipPush { x, y, w, h } => emit_svg_clip_push(out, clip_id, *x, *y, *w, *h),
        PlotCmd::ClipPop => out.push_str("</g>"),
        PlotCmd::Rect { .. } | PlotCmd::Line { .. } | PlotCmd::Circle { .. } => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_svg_rect(
    out: &mut String,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    fill: Option<Color>,
    stroke: Option<Color>,
    stroke_width: f64,
) {
    let fill_str = fill.map_or_else(|| "none".to_string(), Color::to_css);
    out.push_str("<rect");
    push_attr(out, "x", &fmt_coord(x));
    push_attr(out, "y", &fmt_coord(y));
    push_attr(out, "width", &fmt_coord(w.max(0.0)));
    push_attr(out, "height", &fmt_coord(h.max(0.0)));
    push_attr(out, "fill", &fill_str);
    if let Some(sc) = stroke {
        push_attr(out, "stroke", &sc.to_css());
        push_attr(out, "stroke-width", &fmt_coord(stroke_width));
    }
    out.push_str("/>");
}

#[allow(clippy::too_many_arguments)]
fn emit_svg_line(
    out: &mut String,
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
    stroke: Color,
    width: f64,
    dashed: bool,
) {
    out.push_str("<line");
    push_attr(out, "x1", &fmt_coord(x1));
    push_attr(out, "y1", &fmt_coord(y1));
    push_attr(out, "x2", &fmt_coord(x2));
    push_attr(out, "y2", &fmt_coord(y2));
    push_attr(out, "stroke", &stroke.to_css());
    push_attr(out, "stroke-width", &fmt_coord(width));
    if dashed {
        out.push_str(" stroke-dasharray=\"4,3\"");
    }
    out.push_str("/>");
}

fn emit_svg_circle(out: &mut String, cx: f64, cy: f64, r: f64, fill: Color, stroke: Option<Color>) {
    out.push_str("<circle");
    push_attr(out, "cx", &fmt_coord(cx));
    push_attr(out, "cy", &fmt_coord(cy));
    push_attr(out, "r", &fmt_coord(r.max(0.0)));
    push_attr(out, "fill", &fill.to_css());
    if let Some(sc) = stroke {
        push_attr(out, "stroke", &sc.to_css());
        out.push_str(" stroke-width=\"1.0\"");
    }
    out.push_str("/>");
}

fn emit_svg_text(
    out: &mut String,
    x: f64,
    y: f64,
    text: &str,
    color: Color,
    size: f64,
    align: TextAlign,
) {
    out.push_str("<text");
    push_attr(out, "x", &fmt_coord(x));
    push_attr(out, "y", &fmt_coord(y));
    push_attr(out, "fill", &color.to_css());
    push_attr(out, "font-size", &fmt_coord(size));
    out.push_str(" font-family=\"monospace\"");
    push_attr(out, "text-anchor", align.svg_anchor());
    out.push('>');
    out.push_str(&xml_escape(text));
    out.push_str("</text>");
}

fn fnv_bytes(h: &mut u64, bytes: &[u8]) {
    for &b in bytes {
        *h ^= u64::from(b);
        *h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
}

fn fnv_f64(h: &mut u64, v: f64) {
    let q = if v.is_finite() {
        (v * 100.0).round() as i64
    } else {
        0
    };
    fnv_bytes(h, &q.to_le_bytes());
}

fn fnv_color(h: &mut u64, c: Color) {
    fnv_bytes(h, &[c.r, c.g, c.b, c.a]);
}

fn fnv_f64s(h: &mut u64, vals: &[f64]) {
    for &v in vals {
        fnv_f64(h, v);
    }
}

fn fnv_opt_color(h: &mut u64, opt: Option<Color>) {
    if let Some(c) = opt {
        fnv_color(h, c);
    }
}

fn hash_cmd(h: &mut u64, cmd: &PlotCmd) {
    hash_shape_cmd(h, cmd);
    hash_meta_cmd(h, cmd);
}

fn hash_shape_cmd(h: &mut u64, cmd: &PlotCmd) {
    match cmd {
        PlotCmd::Rect {
            x,
            y,
            w,
            h: ht,
            fill,
            stroke,
            stroke_width,
        } => {
            fnv_bytes(h, &[1]);
            fnv_f64s(h, &[*x, *y, *w, *ht, *stroke_width]);
            fnv_opt_color(h, *fill);
            fnv_opt_color(h, *stroke);
        }
        PlotCmd::Line {
            x1,
            y1,
            x2,
            y2,
            stroke,
            width,
            dashed,
        } => {
            fnv_bytes(h, &[2, u8::from(*dashed)]);
            fnv_f64s(h, &[*x1, *y1, *x2, *y2, *width]);
            fnv_color(h, *stroke);
        }
        PlotCmd::Circle {
            cx,
            cy,
            r,
            fill,
            stroke,
        } => {
            fnv_bytes(h, &[3]);
            fnv_f64s(h, &[*cx, *cy, *r]);
            fnv_color(h, *fill);
            fnv_opt_color(h, *stroke);
        }
        PlotCmd::Text { .. } | PlotCmd::ClipPush { .. } | PlotCmd::ClipPop => {}
    }
}

fn hash_meta_cmd(h: &mut u64, cmd: &PlotCmd) {
    match cmd {
        PlotCmd::Text {
            x,
            y,
            text,
            color,
            size,
            align,
        } => {
            fnv_bytes(h, &[4, *align as u8]);
            fnv_f64s(h, &[*x, *y, *size]);
            fnv_color(h, *color);
            fnv_bytes(h, text.as_bytes());
        }
        PlotCmd::ClipPush { x, y, w, h: ht } => {
            fnv_bytes(h, &[5]);
            fnv_f64s(h, &[*x, *y, *w, *ht]);
        }
        PlotCmd::ClipPop => fnv_bytes(h, &[6]),
        PlotCmd::Rect { .. } | PlotCmd::Line { .. } | PlotCmd::Circle { .. } => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::{ACCENT, BG_GROUND, BLUE, TEXT_PRIMARY};

    #[test]
    fn xml_escape_and_formatters_handle_edge_cases() {
        assert_eq!(
            xml_escape("<a & \"b\" 'c'>"),
            "&lt;a &amp; &quot;b&quot; &#39;c&#39;&gt;"
        );
        assert_eq!(fmt_coord(-12.34), "-12.3");
        assert_eq!(fmt_coord(f64::NAN), "0.0");
        assert_eq!(fmt_fixed2(-3.5), "-3.50");
        assert_eq!(fmt_fixed2(f64::INFINITY), "0.00");
        let tm = FixedTextMetrics;
        assert!((tm.measure_width("abcd", 10.0) - 24.0).abs() < 1e-9);
    }

    #[test]
    fn plot_ir_emits_escaped_svg_and_deterministic_digest() {
        let mut ir = PlotIr::new(320.0, 200.0, "A < B & C");
        ir.push(PlotCmd::Rect {
            x: 0.0,
            y: 0.0,
            w: 320.0,
            h: 200.0,
            fill: Some(BG_GROUND),
            stroke: Some(ACCENT),
            stroke_width: 1.0,
        });
        ir.push(PlotCmd::ClipPush {
            x: 10.0,
            y: 10.0,
            w: 300.0,
            h: 180.0,
        });
        ir.push(PlotCmd::Line {
            x1: 10.0,
            y1: 100.0,
            x2: 310.0,
            y2: 100.0,
            stroke: BLUE,
            width: 1.5,
            dashed: true,
        });
        ir.push(PlotCmd::Circle {
            cx: 160.0,
            cy: 100.0,
            r: 4.0,
            fill: ACCENT,
            stroke: Some(TEXT_PRIMARY),
        });
        ir.push(PlotCmd::Circle {
            cx: 170.0,
            cy: 100.0,
            r: 3.0,
            fill: ACCENT,
            stroke: None,
        });
        ir.push(PlotCmd::Text {
            x: 160.0,
            y: 20.0,
            text: "x < 5".into(),
            color: TEXT_PRIMARY,
            size: 12.0,
            align: TextAlign::Center,
        });
        ir.push(PlotCmd::Text {
            x: 12.0,
            y: 40.0,
            text: "L".into(),
            color: TEXT_PRIMARY,
            size: 10.0,
            align: TextAlign::Start,
        });
        ir.push(PlotCmd::Text {
            x: 308.0,
            y: 40.0,
            text: "R".into(),
            color: TEXT_PRIMARY,
            size: 10.0,
            align: TextAlign::End,
        });
        ir.push(PlotCmd::ClipPop);

        let svg = ir.to_svg();
        assert!(svg.contains("A &lt; B &amp; C"));
        assert!(svg.contains("x &lt; 5"));
        assert!(svg.contains("stroke-dasharray=\"4,3\""));
        assert!(svg.contains("<clipPath id=\"c1\">"));
        assert!(svg.ends_with("</svg>"));
        assert_eq!(ir.digest_hex().len(), 16);
        assert_eq!(ir.fnv1a_64(), ir.fnv1a_64());
        // Verify non-finite value hashing doesn't panic
        let mut ir2 = PlotIr::new(f64::NAN, 100.0, "t");
        ir2.push(PlotCmd::Rect {
            x: 0.0,
            y: 0.0,
            w: 10.0,
            h: 10.0,
            fill: None,
            stroke: None,
            stroke_width: 0.0,
        });
        assert!(ir2.to_svg().contains("fill=\"none\""));
        assert!(!ir2.digest_hex().is_empty());
    }
}

#[cfg(test)]
mod carry_sign_and_clamp_pins {
    use super::*;

    #[test]
    fn fmt_carry_negative_zero_and_svg_width_clamp_boundaries() {
        // Tenths boundary at 12.95: 12.96 carries to 13.0, 12.94 stays 12.9.
        assert_eq!(fmt_coord(12.96), "13.0");
        assert_eq!(fmt_coord(12.94), "12.9");
        // Zero boundary: -0.04 rounds to tenths 0 (no sign), -0.051 keeps the sign.
        assert_eq!(fmt_coord(-0.04), "0.0");
        assert_eq!(fmt_coord(-0.051), "-0.1");
        // Hundredths carry: 0.999 scales to 99.9 and rounds to 100.
        assert_eq!(fmt_fixed2(0.999), "1.00");
        // Hundredths boundary at 0.995: 0.994 stays 0.99.
        assert_eq!(fmt_fixed2(0.994), "0.99");
        // Negative zero: -0.001 scales to -0.1 and rounds to 0 (no sign).
        assert_eq!(fmt_fixed2(-0.001), "0.00");
        // SVG rect width clamps negatives to 0.0 and leaves positives unchanged.
        let mut ir = PlotIr::new(10.0, 10.0, "t");
        ir.push(PlotCmd::Rect {
            x: 0.0,
            y: 0.0,
            w: -5.0,
            h: 2.0,
            fill: None,
            stroke: None,
            stroke_width: 0.0,
        });
        ir.push(PlotCmd::Rect {
            x: 0.0,
            y: 0.0,
            w: 7.5,
            h: 2.0,
            fill: None,
            stroke: None,
            stroke_width: 0.0,
        });
        let svg = ir.to_svg();
        assert!(
            svg.contains("<rect x=\"0.0\" y=\"0.0\" width=\"0.0\" height=\"2.0\" fill=\"none\"/>")
        );
        assert!(
            svg.contains("<rect x=\"0.0\" y=\"0.0\" width=\"7.5\" height=\"2.0\" fill=\"none\"/>")
        );
    }
}
