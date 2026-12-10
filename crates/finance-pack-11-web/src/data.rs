//! Annual series already held in `site/content/finance/data/`. Only unemployment matches its
//! published series; the primary balance and the output gap are approximate.

use crate::common::parse_f64_decimal;

const DEBT_CSV: &str =
    include_str!("../../../site/content/finance/data/fred_federal_debt_gdp_annual.csv");
const PHILLIPS_CSV: &str =
    include_str!("../../../site/content/finance/data/fred_phillips_nairu_annual.csv");
const TAYLOR_CSV: &str =
    include_str!("../../../site/content/finance/data/fred_taylor_rule_annual.csv");

/// `(year, value)` pairs.
pub type Series = Vec<(f64, f64)>;

fn column(csv: &str, col: usize) -> Series {
    csv.lines()
        .filter_map(|line| {
            let mut cells = line.split(',').map(parse_f64_decimal);
            let year = cells.next()??;
            Some((year, cells.nth(col - 1)??))
        })
        .collect()
}

/// Approximate federal primary balance, percent of GDP; not the published series.
pub fn primary_balance() -> Series {
    column(DEBT_CSV, 2)
}

/// Recorded civilian unemployment rate (UNRATE), percent.
pub fn unemployment() -> Series {
    column(PHILLIPS_CSV, 1)
}

/// Approximate output gap, percent of potential GDP; not the published series.
pub fn output_gap() -> Series {
    column(TAYLOR_CSV, 3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn series_match_the_csv_files() {
        let pb = primary_balance();
        assert_eq!((pb.len(), pb[0]), (59, (1966.0, 0.65)));
        assert_eq!(pb[58], (2024.0, -3.10));
        let (u, gap) = (unemployment(), output_gap());
        assert_eq!((u.len(), u[0]), (65, (1960.0, 5.54)));
        assert_eq!((gap.len(), gap[64]), (65, (2024.0, 1.65)));
        assert!(u.iter().zip(&gap).all(|(a, b)| a.0 == b.0));
        assert!(column("year,x\n1990,oops\n", 1).is_empty());
    }
}
