//! Reconstructs delta-encoded fixed-point `i32` FRED Treasury tables into `f64` series at runtime.

include!(concat!(env!("OUT_DIR"), "/finance_pack_03_data.rs"));

pub const TREASURY_END_YEAR: i32 = TREASURY_START_YEAR + TREASURY_LEN as i32 - 1;

/// Reconstruct index `idx` of a delta-encoded fixed-point `i32` table into `f64`.
pub fn decode_at_f64(deltas: &[i32], idx: usize, scale: f64) -> f64 {
    let clamped = idx.min(deltas.len().saturating_sub(1));
    let mut acc = 0i64;
    for &d in &deltas[..=clamped] {
        acc += i64::from(d);
    }
    (acc as f64) / scale
}

/// Annual FRED US Treasury yield row (`1977..=2025`, percentages in `f64`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TreasuryRow {
    pub year: i32,
    pub dtb3: f64,
    pub dgs2: f64,
    pub dgs10: f64,
}

impl TreasuryRow {
    /// Exact 10Y-2Y Treasury spread (`DGS10 - DGS2`) in percentage points.
    pub fn spread_10y_2y(self) -> f64 {
        self.dgs10 - self.dgs2
    }
}

/// Look up FRED Treasury row for `year` (clamped to `1977..=2025`).
pub fn treasury_row(year: i32) -> TreasuryRow {
    let y = year.clamp(TREASURY_START_YEAR, TREASURY_END_YEAR);
    let idx = (y - TREASURY_START_YEAR) as usize;
    TreasuryRow {
        year: y,
        dtb3: decode_at_f64(&TREASURY_DTB3_D100, idx, 100.0),
        dgs2: decode_at_f64(&TREASURY_DGS2_D100, idx, 100.0),
        dgs10: decode_at_f64(&TREASURY_DGS10_D100, idx, 100.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn treasury_delta_tables_reconstruct_accurately() {
        assert_eq!(TREASURY_START_YEAR, 1977);
        assert_eq!(TREASURY_END_YEAR, 2025);

        let r1981 = treasury_row(1981);
        assert!((r1981.dtb3 - 14.03).abs() < 1e-9);
        assert!((r1981.dgs2 - 14.56).abs() < 1e-9);
        assert!((r1981.dgs10 - 13.92).abs() < 1e-9);
        assert!((r1981.spread_10y_2y() - (-0.64)).abs() < 1e-9);

        let r2023 = treasury_row(2023);
        assert!((r2023.dtb3 - 5.07).abs() < 1e-9);
        assert!((r2023.dgs2 - 4.58).abs() < 1e-9);
        assert!((r2023.dgs10 - 3.96).abs() < 1e-9);
        assert!((r2023.spread_10y_2y() - (-0.62)).abs() < 1e-9);

        let r2025 = treasury_row(2025);
        assert!((r2025.dgs10 - 4.42).abs() < 1e-9);
        assert!(r2025.spread_10y_2y() > 0.0);
    }
}
