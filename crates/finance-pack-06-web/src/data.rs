//! Reconstructs delta-encoded fixed-point `i32` FRED Phillips Curve & NAIRU (F11) tables into `f64` series at runtime.

include!(concat!(env!("OUT_DIR"), "/finance_pack_06_data.rs"));

pub const PHILLIPS_END_YEAR: i32 = PHILLIPS_START_YEAR + PHILLIPS_LEN as i32 - 1;

/// Reconstruct index `idx` of a delta-encoded fixed-point `i32` table into `f64`.
pub fn decode_at_f64(deltas: &[i32], idx: usize, scale: f64) -> f64 {
    let clamped = idx.min(deltas.len().saturating_sub(1));
    let mut acc = 0i64;
    for &d in &deltas[..=clamped] {
        acc += i64::from(d);
    }
    (acc as f64) / scale
}

/// Annual FRED UNRATE, CPIAUCSL YoY inflation, and CBO NROU row (`1960..=2024`, percentages in `f64`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhillipsDataRow {
    pub year: i32,
    pub unrate: f64,
    pub cpi_yoy: f64,
    pub nrou: f64,
}

/// Look up FRED Phillips Curve / NAIRU row for `year` (clamped to `1960..=2024`).
pub fn phillips_row(year: i32) -> PhillipsDataRow {
    let y = year.clamp(PHILLIPS_START_YEAR, PHILLIPS_END_YEAR);
    let idx = (y - PHILLIPS_START_YEAR) as usize;
    PhillipsDataRow {
        year: y,
        unrate: decode_at_f64(&PHILLIPS_UNRATE_D100, idx, 100.0),
        cpi_yoy: decode_at_f64(&PHILLIPS_CPI_YOY_D100, idx, 100.0),
        nrou: decode_at_f64(&PHILLIPS_NROU_D100, idx, 100.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phillips_delta_tables_reconstruct_accurately() {
        assert_eq!(PHILLIPS_START_YEAR, 1960);
        assert_eq!(PHILLIPS_END_YEAR, 2024);
        assert_eq!(PHILLIPS_LEN, 65);

        let r1960 = phillips_row(1960);
        assert!((r1960.unrate - 5.54).abs() < 1e-9);
        assert!((r1960.cpi_yoy - 1.46).abs() < 1e-9);
        assert!((r1960.nrou - 5.48).abs() < 1e-9);

        let r1980 = phillips_row(1980);
        assert!((r1980.unrate - 7.18).abs() < 1e-9);
        assert!((r1980.cpi_yoy - 13.55).abs() < 1e-9);
        assert!((r1980.nrou - 6.21).abs() < 1e-9);

        let r2009 = phillips_row(2009);
        assert!((r2009.unrate - 9.28).abs() < 1e-9);
        assert!((r2009.cpi_yoy - (-0.36)).abs() < 1e-9);
        assert!((r2009.nrou - 4.84).abs() < 1e-9);

        let r2024 = phillips_row(2024);
        assert!((r2024.unrate - 4.03).abs() < 1e-9);
        assert!((r2024.cpi_yoy - 2.95).abs() < 1e-9);
        assert!((r2024.nrou - 4.38).abs() < 1e-9);
    }
}
