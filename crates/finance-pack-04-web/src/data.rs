//! Reconstructs delta-encoded fixed-point `i32` FRED Taylor Rule (F07) and FHFA HPI (F08) tables into `f64` series at runtime.

include!(concat!(env!("OUT_DIR"), "/finance_pack_04_data.rs"));

pub const TAYLOR_END_YEAR: i32 = TAYLOR_START_YEAR + TAYLOR_LEN as i32 - 1;
pub const HPI_END_YEAR: i32 = HPI_START_YEAR + HPI_LEN as i32 - 1;

/// Reconstruct index `idx` of a delta-encoded fixed-point `i32` table into `f64`.
pub fn decode_at_f64(deltas: &[i32], idx: usize, scale: f64) -> f64 {
    let clamped = idx.min(deltas.len().saturating_sub(1));
    let mut acc = 0i64;
    for &d in &deltas[..=clamped] {
        acc += i64::from(d);
    }
    (acc as f64) / scale
}

/// Annual FRED Taylor Rule benchmark row (`1960..=2024`, percentages in `f64`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TaylorDataRow {
    pub year: i32,
    pub fedfunds: f64,
    pub core_pce: f64,
    pub output_gap: f64,
}

/// Look up FRED Taylor Rule row for `year` (clamped to `1960..=2024`).
pub fn taylor_row(year: i32) -> TaylorDataRow {
    let y = year.clamp(TAYLOR_START_YEAR, TAYLOR_END_YEAR);
    let idx = (y - TAYLOR_START_YEAR) as usize;
    TaylorDataRow {
        year: y,
        fedfunds: decode_at_f64(&TAYLOR_FEDFUNDS_D100, idx, 100.0),
        core_pce: decode_at_f64(&TAYLOR_CORE_PCE_D100, idx, 100.0),
        output_gap: decode_at_f64(&TAYLOR_OUTPUT_GAP_D100, idx, 100.0),
    }
}

/// Annual US FHFA HPI, BLS CPI-U, Census Median Household Income, and 30Y Fixed Mortgage Rate (`1975..=2024`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HpiDataRow {
    pub year: i32,
    pub hpi_nom: f64,
    pub cpi_u: f64,
    pub median_income: f64,
    pub mortgage_rate: f64,
}

/// Look up FHFA HPI affordability row for `year` (clamped to `1975..=2024`).
pub fn hpi_row(year: i32) -> HpiDataRow {
    let y = year.clamp(HPI_START_YEAR, HPI_END_YEAR);
    let idx = (y - HPI_START_YEAR) as usize;
    HpiDataRow {
        year: y,
        hpi_nom: decode_at_f64(&HPI_NOM_D100, idx, 100.0),
        cpi_u: decode_at_f64(&HPI_CPI_D10, idx, 10.0),
        median_income: decode_at_f64(&HPI_INCOME_D1, idx, 1.0),
        mortgage_rate: decode_at_f64(&HPI_MORTGAGE_D100, idx, 100.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taylor_delta_tables_reconstruct_accurately() {
        assert_eq!(TAYLOR_START_YEAR, 1960);
        assert_eq!(TAYLOR_END_YEAR, 2024);
        assert_eq!(TAYLOR_LEN, 65);

        let r1960 = taylor_row(1960);
        assert!((r1960.fedfunds - 3.22).abs() < 1e-9);
        assert!((r1960.core_pce - 1.76).abs() < 1e-9);
        assert!((r1960.output_gap - (-0.65)).abs() < 1e-9);

        let r1981 = taylor_row(1981);
        assert!((r1981.fedfunds - 16.38).abs() < 1e-9);
        assert!((r1981.core_pce - 8.71).abs() < 1e-9);
        assert!((r1981.output_gap - (-1.65)).abs() < 1e-9);

        let r2009 = taylor_row(2009);
        assert!((r2009.fedfunds - 0.16).abs() < 1e-9);
        assert!((r2009.core_pce - 1.22).abs() < 1e-9);
        assert!((r2009.output_gap - (-5.65)).abs() < 1e-9);

        let r2024 = taylor_row(2024);
        assert!((r2024.fedfunds - 5.14).abs() < 1e-9);
        assert!((r2024.core_pce - 2.82).abs() < 1e-9);
        assert!((r2024.output_gap - 1.65).abs() < 1e-9);
    }

    #[test]
    fn hpi_delta_tables_reconstruct_accurately() {
        assert_eq!(HPI_START_YEAR, 1975);
        assert_eq!(HPI_END_YEAR, 2024);
        assert_eq!(HPI_LEN, 50);

        let r1975 = hpi_row(1975);
        assert!((r1975.hpi_nom - 61.50).abs() < 1e-9);
        assert!((r1975.cpi_u - 53.8).abs() < 1e-9);
        assert!((r1975.median_income - 11800.0).abs() < 1e-9);
        assert!((r1975.mortgage_rate - 9.05).abs() < 1e-9);

        let r1981 = hpi_row(1981);
        assert!((r1981.hpi_nom - 106.50).abs() < 1e-9);
        assert!((r1981.mortgage_rate - 16.63).abs() < 1e-9);

        let r2006 = hpi_row(2006);
        assert!((r2006.hpi_nom - 376.80).abs() < 1e-9);
        assert!((r2006.median_income - 48201.0).abs() < 1e-9);

        let r2024 = hpi_row(2024);
        assert!((r2024.hpi_nom - 679.40).abs() < 1e-9);
        assert!((r2024.cpi_u - 313.7).abs() < 1e-9);
        assert!((r2024.median_income - 83730.0).abs() < 1e-9);
        assert!((r2024.mortgage_rate - 6.72).abs() < 1e-9);
    }
}
