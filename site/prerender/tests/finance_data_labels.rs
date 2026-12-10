//! A finance data file labelled as recorded must not be straight-line filler.
//!
//! A recorded economic series wanders. A series filled in between a few known years does not: long
//! runs of its points sit exactly on the line through their neighbours, or all its columns are
//! straight pieces that bend in the same years. This test measures both and fails when a file that
//! does either isn't labelled approximate.

use std::fs;
use std::path::{Path, PathBuf};

/// The words a file or page must carry when its numbers are filler.
const NOT_PUBLISHED: &str = "not the published series";
/// More than this share of a column on straight lines means filler.
const MAX_LINE_SHARE: f64 = 0.25;
/// Columns bending in the same years means filler when the shared pieces average this many rows.
const MIN_ROWS_PER_PIECE: usize = 4;
/// Fewer columns than this could bend together by chance.
const MIN_COLUMNS_IN_STEP: usize = 3;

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

/// A column counted in units of its last decimal place.
fn last_place_units(column: &[&str]) -> Vec<f64> {
    let scale = 10f64.powi(column.iter().map(|c| decimals(c)).max().unwrap_or(0));
    column
        .iter()
        .map(|c| c.parse::<f64>().expect("numeric cell") * scale)
        .collect()
}

/// Whether every point from `a` to `b` is on the line between those two, allowing for rounding:
/// half a unit at the point and half at the ends.
fn straight(units: &[f64], a: usize, b: usize) -> bool {
    let slope = (units[b] - units[a]) / (b - a) as f64;
    (a..=b).all(|i| (units[i] - units[a] - slope * (i - a) as f64).abs() <= 1.001)
}

/// The fewest straight pieces that fit every column at once, all bending in the same years.
fn shared_pieces(columns: &[Vec<f64>]) -> usize {
    let rows = columns[0].len();
    let (mut start, mut pieces) = (0, 0);
    while start + 1 < rows {
        let mut end = start + 1;
        while end + 1 < rows && columns.iter().all(|c| straight(c, start, end + 1)) {
            end += 1;
        }
        start = end;
        pieces += 1;
    }
    pieces
}

/// Pieces and rows for a file with enough columns to compare. Separate series don't all turn in
/// the same few years; columns filled in between the same known years do.
fn pieces_in_step(csv: &str) -> Option<(usize, usize)> {
    let rows: Vec<Vec<&str>> = csv
        .lines()
        .skip(1)
        .map(|l| l.split(',').collect())
        .collect();
    let width = rows[0].len();
    if width <= MIN_COLUMNS_IN_STEP {
        return None;
    }
    let columns: Vec<Vec<f64>> = (1..width)
        .map(|c| last_place_units(&rows.iter().map(|r| r[c]).collect::<Vec<_>>()))
        .collect();
    Some((shared_pieces(&columns), rows.len()))
}

/// Count the points that sit on the line through both neighbours, out of the interior points.
/// Where a line is nearly flat, rounding alone lines points up, and a slow, smooth estimate (such
/// as the natural rate of unemployment) looks straight too, so a point counts only where the bend
/// is under a tenth of the rise.
fn on_lines(column: &[&str]) -> (usize, usize) {
    let units = last_place_units(column);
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
    let in_step = pieces_in_step(csv)
        .filter(|(pieces, rows)| pieces * MIN_ROWS_PER_PIECE <= *rows)
        .map(|(pieces, rows)| {
            format!("every column ({pieces} straight pieces over {rows} rows, bending together)")
        });
    column_counts(csv)
        .into_iter()
        .filter(|(_, hits, of)| *hits as f64 > MAX_LINE_SHARE * *of as f64)
        .map(|(name, hits, of)| format!("{name} ({hits} of {of})"))
        .chain(in_step)
        .collect()
}

/// Whether the page `finance_id` is listed as using this dataset.
fn uses(dataset: &toml::Value, finance_id: &str) -> bool {
    dataset["sim_ids"]
        .as_array()
        .expect("sim_ids")
        .iter()
        .any(|id| id.as_str() == Some(finance_id))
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
        println!("{id}: pieces and rows {:?}", pieces_in_step(&csv));
        wrong.extend(check_label(id, field(d, "title"), &csv).err());
        for p in pages["finance"].as_array().expect("pages") {
            if uses(d, field(p, "finance_id")) {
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
fn the_label_the_wid_file_used_to_carry_fails() {
    let csv = fs::read_to_string(finance_dir().join("data/wid_us_dina_top1.csv")).unwrap();
    let old = "World Inequality Database (WID.world) US Pre-Tax National Income DINA Top 1%, Top 10%, Bottom 50% & Gini, 1967-2023";
    let err = check_label("wid-us-dina-top1", old, &csv).unwrap_err();
    assert!(err.contains("bending together"), "{err}");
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
