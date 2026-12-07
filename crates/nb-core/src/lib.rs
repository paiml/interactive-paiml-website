//! Zero-dependency Sovereign Notebook engine (`nb-core`):
//! reactive DAG, order-independent ChaCha8 per-cell PRNG, canonical `.apr-nb.json` & `.ipynb`,
//! and Pack 01 notebooks (`N01` Anscombe + Simpson's Paradox, `N02` BLS CPI-U LOESS-STL).

pub mod crypto;
pub mod dag;
pub mod export;
pub mod fmt;
pub mod n01_anscombe;
pub mod n02_cpi_stl;

use gg_core::PlotIr;

/// Identifier for Pack 01 notebooks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotebookId {
    N01Anscombe,
    N02CpiStl,
}

impl NotebookId {
    /// Parse from DOM `data-notebook-preset` or slug attribute.
    pub fn from_attr(raw: &str) -> Option<Self> {
        match raw.trim() {
            "anscombe_simpson_paradox" | "anscombe-simpson-paradox" | "N01" => {
                Some(Self::N01Anscombe)
            }
            "bls_cpi_seasonal_decomposition" | "bls-cpi-seasonal-decomposition" | "N02" => {
                Some(Self::N02CpiStl)
            }
            _ => None,
        }
    }

    /// Canonical route slug.
    pub fn slug(self) -> &'static str {
        match self {
            Self::N01Anscombe => "anscombe-simpson-paradox",
            Self::N02CpiStl => "bls-cpi-seasonal-decomposition",
        }
    }

    /// Canonical notebook display title.
    pub fn title(self) -> &'static str {
        match self {
            Self::N01Anscombe => "Anscombe's Quartet & UC Berkeley Simpson's Paradox",
            Self::N02CpiStl => "BLS CPI-U (CUUR0000SA0) ln(CPI) LOESS-STL Decomposition",
        }
    }

    /// Deterministic default seed.
    pub fn seed(self) -> u64 {
        match self {
            Self::N01Anscombe => 1973,
            Self::N02CpiStl => 1983,
        }
    }

    /// Default row count for brush `SelectionMask`.
    pub fn row_count(self) -> usize {
        match self {
            Self::N01Anscombe => 44,
            Self::N02CpiStl => n02_cpi_stl::BLS_CPI_U.len(),
        }
    }

    /// Default parameter spec string.
    pub fn default_spec(self) -> String {
        match self {
            Self::N01Anscombe => n01_anscombe::N01Params::default().to_spec_string(),
            Self::N02CpiStl => n02_cpi_stl::N02Params::default().to_spec_string(),
        }
    }
}

/// Unified evaluation output rendered by `nb-pack-01-web`.
#[derive(Clone, Debug, Default)]
pub struct NotebookFrame {
    pub plot: PlotIr,
    pub table_headers: Vec<String>,
    pub table_rows: Vec<Vec<String>>,
    pub assertion_ok: bool,
    pub assertion_msg: String,
    pub telemetry: String,
    pub canonical_spec: String,
}

/// Evaluate either N01 or N02 from raw `key=val` spec, selection bitset, and CSS viewport.
pub fn evaluate_notebook(
    id: NotebookId,
    spec: &str,
    selection: &dag::SelectionMask,
    width: f64,
    height: f64,
) -> Result<NotebookFrame, String> {
    match id {
        NotebookId::N01Anscombe => {
            let params = n01_anscombe::N01Params::parse(spec)?;
            let ev = n01_anscombe::evaluate(params, selection, width, height);
            Ok(NotebookFrame {
                plot: ev.plot,
                table_headers: ev.table_headers,
                table_rows: ev.table_rows,
                assertion_ok: ev.assertion_ok,
                assertion_msg: ev.assertion_msg,
                telemetry: ev.telemetry,
                canonical_spec: params.to_spec_string(),
            })
        }
        NotebookId::N02CpiStl => {
            let params = n02_cpi_stl::N02Params::parse(spec)?;
            let ev = n02_cpi_stl::evaluate(params, selection, width, height);
            Ok(NotebookFrame {
                plot: ev.plot,
                table_headers: ev.table_headers,
                table_rows: ev.table_rows,
                assertion_ok: ev.assertion_ok,
                assertion_msg: ev.assertion_msg,
                telemetry: ev.telemetry,
                canonical_spec: params.to_spec_string(),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unified_notebook_dispatch_covers_n01_and_n02() {
        assert_eq!(NotebookId::from_attr("N01"), Some(NotebookId::N01Anscombe));
        assert_eq!(
            NotebookId::from_attr("bls-cpi-seasonal-decomposition"),
            Some(NotebookId::N02CpiStl)
        );
        assert_eq!(NotebookId::from_attr("unknown"), None);

        for id in [NotebookId::N01Anscombe, NotebookId::N02CpiStl] {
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
