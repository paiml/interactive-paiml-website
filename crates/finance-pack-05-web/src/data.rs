//! Reconstructs delta-encoded fixed-point `i32` BLS Wage & Productivity (F10) tables into `f64`.

include!(concat!(env!("OUT_DIR"), "/finance_pack_05_data.rs"));

pub const WAGE_END_YEAR: i32 = WAGE_START_YEAR + WAGE_LEN as i32 - 1;

/// Reconstruct index `idx` of a delta-encoded fixed-point `i32` table into `f64`.
pub fn decode_at_f64(deltas: &[i32], idx: usize, scale: f64) -> f64 {
    let clamped = idx.min(deltas.len().saturating_sub(1));
    let mut acc = 0i64;
    for &d in &deltas[..=clamped] {
        acc += i64::from(d);
    }
    (acc as f64) / scale
}

/// Annual US BLS `OPHNFB`, `COMPNFB`, BLS `CPI-U`, and BEA `PCEPI` row (`1947..=2024`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WageProdRow {
    pub year: i32,
    pub ophnfb: f64,
    pub compnfb: f64,
    pub cpi_u: f64,
    pub pce_pi: f64,
}

/// Look up BLS Wage & Productivity row for `year` (clamped to `1947..=2024`).
pub fn wage_row(year: i32) -> WageProdRow {
    let y = year.clamp(WAGE_START_YEAR, WAGE_END_YEAR);
    let idx = (y - WAGE_START_YEAR) as usize;
    WageProdRow {
        year: y,
        ophnfb: decode_at_f64(&WAGE_OPHNFB_D100, idx, 100.0),
        compnfb: decode_at_f64(&WAGE_COMPNFB_D100, idx, 100.0),
        cpi_u: decode_at_f64(&WAGE_CPI_D10, idx, 10.0),
        pce_pi: decode_at_f64(&WAGE_PCE_D100, idx, 100.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wage_prod_delta_tables_reconstruct_accurately() {
        assert_eq!(WAGE_START_YEAR, 1947);
        assert_eq!(WAGE_END_YEAR, 2024);
        assert_eq!(WAGE_LEN, 78);

        let r1947 = wage_row(1947);
        assert!((r1947.ophnfb - 23.80).abs() < 1e-9);
        assert!((r1947.compnfb - 3.72).abs() < 1e-9);
        assert!((r1947.cpi_u - 22.3).abs() < 1e-9);
        assert!((r1947.pce_pi - 12.85).abs() < 1e-9);

        let r1973 = wage_row(1973);
        assert!((r1973.ophnfb - 48.90).abs() < 1e-9);
        assert!((r1973.compnfb - 14.45).abs() < 1e-9);
        assert!((r1973.cpi_u - 44.4).abs() < 1e-9);
        assert!((r1973.pce_pi - 24.49).abs() < 1e-9);

        let r2024 = wage_row(2024);
        assert!((r2024.ophnfb - 119.50).abs() < 1e-9);
        assert!((r2024.compnfb - 151.10).abs() < 1e-9);
        assert!((r2024.cpi_u - 313.7).abs() < 1e-9);
        assert!((r2024.pce_pi - 134.72).abs() < 1e-9);

        assert_eq!(wage_row(1900), r1947);
        assert_eq!(wage_row(2099), r2024);
    }
}
