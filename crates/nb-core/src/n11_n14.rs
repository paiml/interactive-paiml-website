//! Shared plumbing for notebooks N11-N14: parameter tables, the reactive cell run,
//! seeded normal draws, and each notebook's scenario and falsify presets.

use crate::crypto::{derive_cell_seed, ChaCha8Rng};
use crate::dag::{DagGraph, DagStages, NodeKind, SelectionMask};
use crate::fmt::{cos_compact, fmt_fixed2, parse_f64_decimal, parse_kv_pairs};
use crate::{NotebookFrame, NotebookId};
use gg_core::{
    clamp_f64, Color, FacetWrap, Layer, PanelSpec, PlotIr, PlotSpec, ACCENT, TEXT_MUTED,
};

/// What the Scenario and Falsify buttons do on one notebook.
pub struct Preset {
    id: NotebookId,
    /// The two parameter lines the Scenario button swaps.
    pub toggle: (&'static str, &'static str),
    /// Parameters that break the notebook's contract.
    pub falsify: &'static str,
}

const PRESETS: &[Preset] = &[
    #[cfg(feature = "pack11")]
    Preset {
        id: NotebookId::N11Pca,
        toggle: ("scale=0", "scale=1"),
        falsify: "tilt=30",
    },
    #[cfg(feature = "pack12")]
    Preset {
        id: NotebookId::N12Kmeans,
        toggle: ("k=3", "k=5"),
        falsify: "shift=2.00",
    },
    #[cfg(feature = "pack13")]
    Preset {
        id: NotebookId::N13Optimizers,
        toggle: ("surface=0", "surface=1"),
        falsify: "step=2.20",
    },
    #[cfg(feature = "pack14")]
    Preset {
        id: NotebookId::N14Conformal,
        toggle: ("method=0", "method=1"),
        falsify: "shift=1.00",
    },
];

/// The presets of one of N11-N14.
pub fn preset(id: NotebookId) -> &'static Preset {
    PRESETS.iter().find(|p| p.id == id).unwrap_or(&PRESETS[0])
}

/// One numeric parameter: its name, default, allowed range, and whether it is whole.
pub struct Param {
    key: &'static str,
    default: f64,
    min: f64,
    max: f64,
    whole: bool,
}

impl Param {
    /// A parameter written with two decimals.
    pub const fn real(key: &'static str, default: f64, min: f64, max: f64) -> Self {
        Self {
            key,
            default,
            min,
            max,
            whole: false,
        }
    }

    /// A whole-number parameter.
    pub const fn whole(key: &'static str, default: f64, min: f64, max: f64) -> Self {
        Self {
            key,
            default,
            min,
            max,
            whole: true,
        }
    }

    fn show(&self, v: f64) -> String {
        if self.whole {
            whole(v)
        } else {
            fmt_fixed2(v)
        }
    }

    fn read(&self, raw: &str) -> Result<f64, String> {
        parse_f64_decimal(raw)
            // The compact parser can land a hair past a bound it was given exactly.
            .filter(|v| *v >= self.min - 1e-9 && *v <= self.max + 1e-9)
            .map(|v| clamp_f64(v, self.min, self.max))
            .filter(|v| !self.whole || v.fract() == 0.0)
            .ok_or_else(|| {
                join(&[
                    self.key,
                    " must be from ",
                    &self.show(self.min),
                    " to ",
                    &self.show(self.max),
                ])
            })
    }
}

/// Read a `key=val` spec against `table`; a missing key takes its default.
pub fn parse_params(table: &[Param], spec: &str) -> Result<Vec<f64>, String> {
    let mut values: Vec<f64> = table.iter().map(|p| p.default).collect();
    for (key, raw) in parse_kv_pairs(spec)? {
        let i = table
            .iter()
            .position(|p| p.key == key)
            .ok_or_else(|| join(&["unknown parameter ", &key]))?;
        values[i] = table[i].read(&raw)?;
    }
    Ok(values)
}

/// Write `values` as the canonical spec of `table`.
pub fn spec_string(table: &[Param], values: &[f64]) -> String {
    let mut out = String::new();
    for (p, &v) in table.iter().zip(values) {
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(p.key);
        out.push('=');
        out.push_str(&p.show(v));
    }
    out
}

/// Concatenate text without the formatting machinery.
pub fn join(parts: &[&str]) -> String {
    parts.concat()
}

/// A number with no decimals.
pub fn whole(v: f64) -> String {
    let mut s = String::new();
    crate::colab::push_i32(&mut s, v as i32);
    s
}

/// A share of one, as a percentage with one decimal.
pub fn percent(share: f64) -> String {
    let mut s = crate::fmt::fmt_fixed3(share * 10.0 * 10.0);
    s.truncate(s.len() - 2);
    s.push('%');
    s
}

/// A generator for one named stream of a notebook's seed.
pub fn stream(seed: u64, name: &str) -> ChaCha8Rng {
    ChaCha8Rng::from_seed(derive_cell_seed(seed, name, "v1"))
}

/// One standard normal draw.
pub fn normal(rng: &mut ChaCha8Rng) -> f64 {
    let u = clamp_f64(rng.next_f64(), 1e-12, 1.0 - 1e-12);
    let v = rng.next_f64();
    (-2.0 * u.ln()).sqrt() * cos_compact(core::f64::consts::TAU * v)
}

/// What the cells of one notebook show for one set of parameters.
pub trait Cells {
    /// The plot's panels, with its title and axis captions.
    fn plot(&self) -> PlotSpec;
    /// The table's headers and rows.
    fn table(&self) -> (Vec<String>, Vec<Vec<String>>);
    /// Whether the contract holds, and why.
    fn verdict(&self) -> (bool, String);
}

/// An unsized plot of `panels`, side by side.
pub fn plot_of(title: &str, x_label: &str, y_label: &str, panels: Vec<PanelSpec>) -> PlotSpec {
    PlotSpec {
        title: title.into(),
        x_label: x_label.into(),
        y_label: y_label.into(),
        width: 0.0,
        height: 0.0,
        facet: FacetWrap {
            cols: 2,
            gap_x: 10.0,
            gap_y: 10.0,
        },
        panels,
    }
}

/// Points in `color`, with the rows the reader has not selected greyed out.
pub fn brushed_points(
    xs: Vec<f64>,
    ys: Vec<f64>,
    sel: &SelectionMask,
    color: impl Fn(usize) -> Color,
) -> Layer {
    let colors = (0..xs.len())
        .map(|i| {
            if sel.is_selected(i) {
                color(i)
            } else {
                TEXT_MUTED
            }
        })
        .collect();
    let mut layer = Layer::points(xs, ys, ACCENT);
    layer.colors = colors;
    layer
}

/// The graph every N11-N14 notebook runs: parameters and selection feed one computation,
/// which feeds the plot, the table and the verdict.
pub fn build_dag() -> DagGraph {
    let mut g = DagGraph::new();
    let _ = g.add_node("data", NodeKind::SourceDataset, &[]);
    let _ = g.add_node("params", NodeKind::SourceParam, &[]);
    let _ = g.add_node("selection", NodeKind::SourceSelection, &[]);
    let _ = g.add_node(
        "compute",
        NodeKind::Transform,
        &["data", "params", "selection"],
    );
    let _ = g.add_node("plot", NodeKind::ViewPlot, &["compute"]);
    let _ = g.add_node("table", NodeKind::ViewTable, &["compute"]);
    let _ = g.add_node("verdict", NodeKind::ViewAssertion, &["compute"]);
    g
}

struct Run<'a> {
    compute: &'a dyn Fn() -> Box<dyn Cells>,
    cells: Option<Box<dyn Cells>>,
    size: (f64, f64),
    frame: NotebookFrame,
}

impl DagStages for Run<'_> {
    fn transform(&mut self) {
        self.cells = Some((self.compute)());
    }

    fn view_plot(&mut self) {
        let drawn = self.cells.as_ref().map(|c| c.plot());
        self.frame.plot = drawn.map_or_else(PlotIr::default, |mut spec| {
            (spec.width, spec.height) = self.size;
            gg_core::compile_plot(&spec)
        });
    }

    fn view_table(&mut self) {
        let table = self.cells.as_ref().map(|c| c.table());
        (self.frame.table_headers, self.frame.table_rows) = table.unwrap_or_default();
    }

    fn view_assertion(&mut self) {
        let verdict = self.cells.as_ref().map(|c| c.verdict());
        let (ok, why) = verdict.unwrap_or_default();
        self.frame.assertion_ok = ok;
        self.frame.assertion_msg = join(&[if ok { "OK: " } else { "FALSIFIED: " }, &why]);
    }
}

/// Run a notebook's cells in dependency order.
pub fn run_cells(
    code: &str,
    spec: String,
    size: (f64, f64),
    compute: &dyn Fn() -> Box<dyn Cells>,
) -> NotebookFrame {
    let mut run = Run {
        compute,
        cells: None,
        size,
        frame: NotebookFrame::default(),
    };
    build_dag().run(&mut run);
    let mut frame = run.frame;
    frame.telemetry = join(&[
        code,
        " | ",
        &spec.replace('\n', " "),
        " | digest=",
        &frame.plot.digest_hex(),
        " | ",
        &frame.assertion_msg,
    ]);
    frame.canonical_spec = spec;
    frame
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::colab::NotebookController;

    const FOUR: [NotebookId; 4] = [
        NotebookId::N11Pca,
        NotebookId::N12Kmeans,
        NotebookId::N13Optimizers,
        NotebookId::N14Conformal,
    ];

    fn controller(id: NotebookId, w: f64, h: f64) -> NotebookController {
        NotebookController::new(id, w, h, "d".into(), "w".into(), "g".into())
    }

    #[test]
    fn every_button_does_what_it_says() {
        for id in FOUR {
            let mut c = controller(id, 900.0, 380.0);
            let first = c.frame.clone();
            assert!(first.assertion_ok, "{id:?} {}", first.assertion_msg);
            assert!(first.assertion_msg.starts_with("OK: "));
            assert_eq!(first.canonical_spec, id.default_spec(), "{id:?}");
            assert!(first.telemetry.is_ascii() && first.telemetry.contains("| digest="));

            c.cycle_scenario();
            assert!(c.frame.assertion_ok, "{id:?} {}", c.frame.assertion_msg);
            assert_ne!(c.frame.plot, first.plot, "{id:?}");
            c.cycle_scenario();
            assert_eq!(c.frame.plot, first.plot, "{id:?}");

            c.falsify();
            assert!(!c.frame.assertion_ok, "{id:?}");
            assert!(c.frame.assertion_msg.starts_with("FALSIFIED: "));
            assert_ne!(c.frame.plot, first.plot, "{id:?}");
            c.repair();
            assert_eq!(c.frame.plot, first.plot, "{id:?}");
            assert!(c.frame.assertion_ok);

            c.commit_brush(90.0, 20.0, 450.0, 200.0);
            assert_ne!(c.frame.plot, first.plot, "{id:?} ignored the brush");
            assert!(c.frame.assertion_ok, "{id:?} brush changed the verdict");
            assert!(c.resize(343.0, 460.0));
            assert!(c.frame.plot.to_svg().starts_with("<svg"));
            assert!(
                c.frame.table_headers.len() <= 6,
                "{id:?} too wide for a phone"
            );
            for row in &c.frame.table_rows {
                assert_eq!(row.len(), c.frame.table_headers.len());
            }
        }
    }

    #[test]
    fn ids_resolve_from_code_slug_and_preset() {
        for (code, id) in ["N11", "N12", "N13", "N14"].into_iter().zip(FOUR) {
            assert_eq!(NotebookId::from_attr(code), Some(id));
            assert_eq!(NotebookId::from_attr(id.slug()), Some(id));
            assert!(preset(id).id == id);
        }
        // Another notebook's id has no preset here; the first stands in.
        assert!(preset(NotebookId::N01Anscombe).id == NotebookId::N11Pca);
    }

    struct Fixed;

    impl Cells for Fixed {
        fn plot(&self) -> PlotSpec {
            plot_of("title", "x", "y", vec![])
        }
        fn table(&self) -> (Vec<String>, Vec<Vec<String>>) {
            (vec!["h".into()], vec![vec!["1".into()]])
        }
        fn verdict(&self) -> (bool, String) {
            (true, "fine".into())
        }
    }

    #[test]
    fn the_cells_show_nothing_until_the_computation_runs() {
        let mut run = Run {
            compute: &|| Box::new(Fixed),
            cells: None,
            size: (640.0, 380.0),
            frame: NotebookFrame::default(),
        };
        run.view_plot();
        run.view_table();
        run.view_assertion();
        assert!(!run.frame.assertion_ok);
        assert!(run.frame.table_rows.is_empty());
        assert_eq!(run.frame.plot, PlotIr::default());

        run.transform();
        run.view_plot();
        run.view_table();
        run.view_assertion();
        assert_eq!(run.frame.assertion_msg, "OK: fine");
        assert_eq!(run.frame.table_rows, [["1"]]);
        assert_ne!(run.frame.plot, PlotIr::default());
    }

    #[test]
    fn specs_are_read_strictly() {
        let table = [
            Param::real("a", 0.5, 0.0, 1.0),
            Param::whole("k", 3.0, 1.0, 8.0),
        ];
        let read = |s: &str| parse_params(&table, s);
        assert_eq!(read("").unwrap(), [0.5, 3.0]);
        assert_eq!(read("k=8\na=0.25").unwrap(), [0.25, 8.0]);
        assert_eq!(spec_string(&table, &[0.25, 8.0]), "a=0.25\nk=8");
        assert_eq!(read("k=9").unwrap_err(), "k must be from 1 to 8");
        assert_eq!(read("a=1.01").unwrap_err(), "a must be from 0.00 to 1.00");
        assert!(read("k=2.5").is_err());
        assert!(read("a=x").is_err());
        assert_eq!(read("z=1").unwrap_err(), "unknown parameter z");
        assert!(read("nonsense").is_err());
    }

    #[test]
    fn text_helpers_write_plain_numbers() {
        assert_eq!(whole(-12.0), "-12");
        assert_eq!(percent(0.904), "90.4%");
        assert_eq!(percent(1.0), "100.0%");
    }
}
