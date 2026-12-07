//! Zero-dependency Grammar of Graphics display-list compiler (`PlotIr`) and SVG emitter.

pub mod color;
pub mod ir;
pub mod plot;
pub mod scale;
pub mod stats;

pub use color::{
    discrete_color, oklch_sample, Color, ACCENT, BG_ELEV, BG_GROUND, BG_SURFACE, BLUE,
    BORDER_SUBTLE, CORAL, DISCRETE_12, GREEN, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
pub use ir::{
    fmt_coord, fmt_fixed2, xml_escape, FixedTextMetrics, PlotCmd, PlotIr, TextAlign, TextMetrics,
};
pub use plot::{
    bar_spec, boxplot_spec, compile_plot, heatmap_spec, histogram_spec, volcano_spec, Layer,
    MarkKind, PanelSpec, PlotSpec,
};
pub use scale::{AxisScale, Domain, FacetPanel, FacetWrap};
pub use stats::{
    clamp_f64, compute_bins, compute_boxplot, compute_ols, compute_summary, sort_f64_asc,
    BinBucket, BoxStats, OlsFit, StatKind, SummaryStats,
};
