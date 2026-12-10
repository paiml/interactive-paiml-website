//! Reconstructs delta-encoded fixed-point `i32` empirical tables into `f64` series at runtime.

include!(concat!(env!("OUT_DIR"), "/finance_pack_01_data.rs"));

pub const CENSUS_END_YEAR: i32 = CENSUS_START_YEAR + CENSUS_LEN as i32 - 1;
pub const WID_END_YEAR: i32 = WID_START_YEAR + WID_LEN as i32 - 1;
pub const CPI_END_YEAR: i32 = CPI_START_YEAR + CPI_LEN as i32 - 1;

/// Reconstruct index `idx` of a delta-encoded fixed-point `i32` table into `f64`.
pub fn decode_at_f64(deltas: &[i32], idx: usize, scale: f64) -> f64 {
    let clamped = idx.min(deltas.len().saturating_sub(1));
    let mut acc = 0i64;
    for &d in &deltas[..=clamped] {
        acc += i64::from(d);
    }
    (acc as f64) / scale
}

/// Reconstruct an entire delta-encoded fixed-point `i32` table into `Vec<f64>`.
pub fn decode_series_f64(deltas: &[i32], scale: f64) -> Vec<f64> {
    let mut out = Vec::with_capacity(deltas.len());
    let mut acc = 0i64;
    for &d in deltas {
        acc += i64::from(d);
        out.push((acc as f64) / scale);
    }
    out
}

/// US Census Bureau H-2 & H-4 household money income row (`1967..=2023`, `US-Gov-PD`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CensusRow {
    pub year: i32,
    pub shares: [f64; 5],
    pub top5_share: f64,
    pub official_gini: f64,
}

/// Look up Census H-2/H-4 row for `year` (clamped to `1967..=2023`).
pub fn census_row(year: i32) -> CensusRow {
    let y = year.clamp(CENSUS_START_YEAR, CENSUS_END_YEAR);
    let idx = (y - CENSUS_START_YEAR) as usize;
    CensusRow {
        year: y,
        shares: [
            decode_at_f64(&CENSUS_Q1_D10, idx, 1000.0),
            decode_at_f64(&CENSUS_Q2_D10, idx, 1000.0),
            decode_at_f64(&CENSUS_Q3_D10, idx, 1000.0),
            decode_at_f64(&CENSUS_Q4_D10, idx, 1000.0),
            decode_at_f64(&CENSUS_Q5_D10, idx, 1000.0),
        ],
        top5_share: decode_at_f64(&CENSUS_TOP5_D10, idx, 1000.0),
        official_gini: decode_at_f64(&CENSUS_GINI_D1000, idx, 1000.0),
    }
}

/// Approximate US income-share row (`1967..=2023`), not the published series.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WidRow {
    pub year: i32,
    pub top1_share: f64,
    pub top10_share: f64,
    pub bottom50_share: f64,
    pub dina_gini: f64,
}

/// Look up the approximate income-share row for `year` (clamped to `1967..=2023`).
pub fn wid_row(year: i32) -> WidRow {
    let y = year.clamp(WID_START_YEAR, WID_END_YEAR);
    let idx = (y - WID_START_YEAR) as usize;
    WidRow {
        year: y,
        top1_share: decode_at_f64(&WID_TOP1_D10, idx, 1000.0),
        top10_share: decode_at_f64(&WID_TOP10_D10, idx, 1000.0),
        bottom50_share: decode_at_f64(&WID_BOT50_D10, idx, 1000.0),
        dina_gini: decode_at_f64(&WID_GINI_D1000, idx, 1000.0),
    }
}

/// Look up BLS CPI-U Annual Average (`1913..=2024`, `1982-84 = 100`, `US-Gov-PD`).
pub fn bls_cpi_u(year: i32) -> f64 {
    let y = year.clamp(CPI_START_YEAR, CPI_END_YEAR);
    let idx = (y - CPI_START_YEAR) as usize;
    decode_at_f64(&BLS_CPI_U_D10, idx, 10.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delta_tables_reconstruct_to_exact_f64_values() {
        assert_eq!(CENSUS_START_YEAR, 1967);
        assert_eq!(CENSUS_END_YEAR, 2023);
        let r67 = census_row(1967);
        assert!((r67.shares.iter().sum::<f64>() - 1.0).abs() < 1e-9);
        assert!((r67.official_gini - 0.397).abs() < 1e-9);
        let r23 = census_row(2023);
        assert!((r23.shares.iter().sum::<f64>() - 1.0).abs() < 1e-9);
        assert!((r23.official_gini - 0.485).abs() < 1e-9);

        let w67 = wid_row(1967);
        assert!((w67.top1_share - 0.107).abs() < 1e-9);
        let w23 = wid_row(2023);
        assert!((w23.top1_share - 0.204).abs() < 1e-9);
        assert!((w23.dina_gini - 0.585).abs() < 1e-9);

        assert!((bls_cpi_u(1913) - 9.9).abs() < 1e-9);
        assert!((bls_cpi_u(2024) - 313.7).abs() < 1e-9);

        let all_cpi = decode_series_f64(&BLS_CPI_U_D10, 10.0);
        assert_eq!(all_cpi.len(), CPI_LEN);
        assert!((all_cpi[0] - 9.9).abs() < 1e-9);
        assert!((all_cpi[CPI_LEN - 1] - 313.7).abs() < 1e-9);
    }
}
