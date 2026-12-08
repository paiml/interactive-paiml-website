//! Reconstructs delta-encoded fixed-point `i32` FRED Taylor Rule tables into `f64` series at runtime.

include!(concat!(env!("OUT_DIR"), "/finance_pack_04_data.rs"));

pub const TAYLOR_END_YEAR: i32 = TAYLOR_START_YEAR + TAYLOR_LEN as i32 - 1;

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
}
