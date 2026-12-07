//! Hermetic build script: compiles locked BLS CPI-U NSA (`CUUR0000SA0`, 1913-2024)
//! into a compact static table so WASM carries zero CSV parsing overhead.

use std::env;
use std::fs;
use std::path::Path;

fn main() {
    let csv_path = Path::new("data/bls_cpi_u_annual.csv");
    println!("cargo:rerun-if-changed={}", csv_path.display());
    println!("cargo:rerun-if-changed=build.rs");

    let raw = fs::read_to_string(csv_path).expect("read data/bls_cpi_u_annual.csv");
    let mut rows = Vec::new();
    for (idx, line) in raw.lines().enumerate() {
        let trimmed = line.trim();
        if idx == 0 || trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.split(',');
        let year: u16 = parts
            .next()
            .expect("year")
            .trim()
            .parse()
            .expect("parse year");
        let cpi_f: f64 = parts
            .next()
            .expect("cpi")
            .trim()
            .parse()
            .expect("parse cpi");
        let cpi_tenths = (cpi_f * 10.0).round() as u16;
        rows.push((year, cpi_tenths));
    }
    assert!(rows.len() >= 100, "anti-vacuity: expected >= 100 CPI rows");

    let mut out = String::from(
        "/// Locked BLS CPI-U NSA (CUUR0000SA0, 1982-84=100) as `(year, cpi_tenths)`.\n",
    );
    out.push_str(&format!(
        "pub const BLS_CPI_U: [(u16, u16); {}] = [\n",
        rows.len()
    ));
    for (y, c) in rows {
        out.push_str(&format!("    ({y}, {c}),\n"));
    }
    out.push_str("];\n");

    let out_dir = env::var("OUT_DIR").expect("OUT_DIR");
    fs::write(Path::new(&out_dir).join("bls_cpi_data.rs"), out).expect("write bls_cpi_data.rs");
}
