//! A finance data file labelled as recorded must not be straight-line filler.
//!
//! A recorded economic series wanders. A series filled in between a few known years does not: long
//! runs of its points sit exactly on the line through their neighbours. This test measures that for
//! every column and fails when a file that does it isn't labelled approximate.

use std::fs;
use std::path::{Path, PathBuf};

/// The words a file or page must carry when its numbers are filler.
const NOT_PUBLISHED: &str = "not the published series";
/// More than this share of a column on straight lines means filler.
const MAX_LINE_SHARE: f64 = 0.25;

fn finance_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../content/finance")
}

fn read_table(path: &Path) -> toml::Table {
    let text = fs::read_to_string(path).expect("finance TOML reads");
    toml::from_str(&text).expect("finance TOML parses")
}

fn field<'a>(row: &'a toml::Value, key: &str) -> &'a str {
    row[key].as_str().expect("text field")
}

/// Decimal places a value really uses; padded zeros don't count.
fn decimals(cell: &str) -> i32 {
    cell.split_once('.')
        .map_or(0, |(_, frac)| frac.trim_end_matches('0').len() as i32)
}

/// Count the points that sit on the line through both neighbours, out of the interior points.
/// Where a line is nearly flat, rounding alone lines points up, and a slow, smooth estimate (such
/// as the natural rate of unemployment) looks straight too, so a point counts only where the bend
/// is under a tenth of the rise.
fn on_lines(column: &[&str]) -> (usize, usize) {
    let scale = 10f64.powi(column.iter().map(|c| decimals(c)).max().unwrap_or(0));
    let units: Vec<f64> = column
        .iter()
        .map(|c| c.parse::<f64>().expect("numeric cell") * scale)
        .collect();
    let hits = units
        .windows(3)
        .filter(|w| {
            let bend = (w[2] - 2.0 * w[1] + w[0]).abs();
            let run = (w[2] - w[0]).abs();
            bend < 2.5 && run >= 25.0
        })
        .count();
    (hits, units.len().saturating_sub(2))
}

/// Every column of a CSV (after the year) with its straight-line count.
fn column_counts(csv: &str) -> Vec<(String, usize, usize)> {
    let mut lines = csv.lines();
    let head: Vec<&str> = lines.next().expect("header").split(',').collect();
    let rows: Vec<Vec<&str>> = lines.map(|l| l.split(',').collect()).collect();
    (1..head.len())
        .map(|c| {
            // Leading zeros mark years before a series starts.
            let column: Vec<&str> = rows
                .iter()
                .map(|r| r[c])
                .skip_while(|v| v.parse() == Ok(0.0))
                .collect();
            let (hits, of) = on_lines(&column);
            (head[c].to_string(), hits, of)
        })
        .collect()
}

/// The columns that are filler, described for the failure message.
fn filler_columns(csv: &str) -> Vec<String> {
    column_counts(csv)
        .into_iter()
        .filter(|(_, hits, of)| *hits as f64 > MAX_LINE_SHARE * *of as f64)
        .map(|(name, hits, of)| format!("{name} ({hits} of {of})"))
        .collect()
}

/// `Err` when the file is filler and its label doesn't say so.
fn check_label(id: &str, label: &str, csv: &str) -> Result<(), String> {
    let filler = filler_columns(csv);
    if filler.is_empty() || label.contains(NOT_PUBLISHED) {
        return Ok(());
    }
    Err(format!(
        "{id} is labelled as recorded data, but these columns have points on straight lines: {}. Label says: {label}",
        filler.join(", ")
    ))
}

#[test]
fn recorded_finance_files_are_not_straight_line_filler() {
    let dir = finance_dir();
    let lock = read_table(&dir.join("finance-datasets.lock.toml"));
    let pages = read_table(&dir.join("seed-anchors.toml"));
    let mut wrong = Vec::new();
    for d in lock["datasets"].as_array().expect("datasets") {
        let id = field(d, "id");
        let csv = fs::read_to_string(dir.join(field(d, "file"))).expect("CSV reads");
        for (name, hits, of) in column_counts(&csv) {
            println!("{id} {name}: {hits} of {of} points on straight lines");
        }
        wrong.extend(check_label(id, field(d, "title"), &csv).err());
        for p in pages["finance"].as_array().expect("pages") {
            if field(p, "dataset_sha256") == field(d, "sha256") {
                let page = format!("page {} ({id})", field(p, "finance_id"));
                wrong.extend(check_label(&page, field(p, "summary"), &csv).err());
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn the_label_the_shiller_file_used_to_carry_fails() {
    let csv = fs::read_to_string(finance_dir().join("data/shiller_sp_annual.csv")).unwrap();
    let old = "Robert J. Shiller Yale Irrational Exuberance S&P Composite Price, Dividends, Earnings, CPI, GS10 & CAPE-10, 1871-2024";
    let err = check_label("shiller-sp-annual", old, &csv).unwrap_err();
    assert!(err.contains("sp_price"), "{err}");
}

#[test]
fn a_line_is_filler_and_a_wandering_series_is_not() {
    let line = "year,x\n1,10.1\n2,12.2\n3,14.3\n4,16.4\n5,18.5\n";
    assert_eq!(filler_columns(line), ["x (3 of 3)"]);
    let wander = "year,x\n1,10.0\n2,12.0\n3,9.5\n4,16.0\n5,14.1\n";
    assert!(check_label("w", "recorded", wander).is_ok());
    let flat = "year,x\n1,5.1\n2,5.1\n3,5.2\n4,5.2\n5,5.2\n";
    assert!(check_label("f", "recorded", flat).is_ok());
}
