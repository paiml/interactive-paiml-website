//! Reconstructs delta-encoded fixed-point `i32` Shiller S&P tables into `f64` series at runtime.

include!(concat!(env!("OUT_DIR"), "/finance_pack_02_data.rs"));

pub const SHILLER_END_YEAR: i32 = SHILLER_START_YEAR + SHILLER_LEN as i32 - 1;
pub const CAPE_START_YEAR: i32 = 1881;
pub const FWD_10Y_MAX_YEAR: i32 = 2014;

/// Reconstruct index `idx` of a delta-encoded fixed-point `i32` table into `f64`.
pub fn decode_at_f64(deltas: &[i32], idx: usize, scale: f64) -> f64 {
    let clamped = idx.min(deltas.len().saturating_sub(1));
    let mut acc = 0i64;
    for &d in &deltas[..=clamped] {
        acc += i64::from(d);
    }
    (acc as f64) / scale
}

/// Annual Shiller S&P Composite row (`1871..=2024`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShillerRow {
    pub year: i32,
    pub price: f64,
    pub dividend: f64,
    pub earnings: f64,
    pub cpi: f64,
    pub gs10_pct: f64,
    pub cape10_csv: f64,
}

/// Look up Shiller S&P Composite row for `year` (clamped to `1871..=2024`).
pub fn shiller_row(year: i32) -> ShillerRow {
    let y = year.clamp(SHILLER_START_YEAR, SHILLER_END_YEAR);
    let idx = (y - SHILLER_START_YEAR) as usize;
    ShillerRow {
        year: y,
        price: decode_at_f64(&SHILLER_PRICE_D100, idx, 100.0),
        dividend: decode_at_f64(&SHILLER_DIV_D100, idx, 100.0),
        earnings: decode_at_f64(&SHILLER_EARN_D100, idx, 100.0),
        cpi: decode_at_f64(&SHILLER_CPI_D100, idx, 100.0),
        gs10_pct: decode_at_f64(&SHILLER_GS10_D100, idx, 100.0),
        cape10_csv: decode_at_f64(&SHILLER_CAPE_D100, idx, 100.0),
    }
}

/// Compute exact `f64` CAPE-10 = `P_real / mean(E_real, trailing 10y)` for `year >= 1881`.
pub fn exact_cape10(year: i32) -> f64 {
    let y = year.clamp(CAPE_START_YEAR, SHILLER_END_YEAR);
    let cpi_ref = shiller_row(SHILLER_END_YEAR).cpi;
    let cur = shiller_row(y);
    let p_real = cur.price * (cpi_ref / cur.cpi);
    let mut sum_e_real = 0.0_f64;
    for k in (y - 10)..y {
        let r = shiller_row(k);
        sum_e_real += r.earnings * (cpi_ref / r.cpi);
    }
    let avg_e10 = sum_e_real / 10.0;
    p_real / avg_e10
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shiller_delta_tables_reconstruct_accurately() {
        assert_eq!(SHILLER_START_YEAR, 1871);
        assert_eq!(SHILLER_END_YEAR, 2024);
        let r1871 = shiller_row(1871);
        assert!((r1871.price - 4.44).abs() < 1e-9);
        assert!((r1871.cape10_csv - 0.0).abs() < 1e-9);

        let r2024 = shiller_row(2024);
        assert!((r2024.price - 4815.61).abs() < 1e-9);
        assert!((r2024.gs10_pct - 4.06).abs() < 1e-9);

        let cape24 = exact_cape10(2024);
        assert!((cape24 - r2024.cape10_csv).abs() < 0.02);
        assert!(exact_cape10(1881) > 10.0);
    }
}
