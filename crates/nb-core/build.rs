//! Hermetic build script: compiles locked BLS CPI-U NSA (`CUUR0000SA0`, 1913-2024)
//! and curated Bioconductor `airway` (`GSE52778`) DESeq2 GLM top-40 table into compact static slices.

use std::env;
use std::fs;
use std::path::Path;

fn gen_bls_cpi(out_dir: &Path) {
    let csv_path = Path::new("data/bls_cpi_u_annual.csv");
    println!("cargo:rerun-if-changed={}", csv_path.display());
    let raw = fs::read_to_string(csv_path).expect("read data/bls_cpi_u_annual.csv");
    let mut rows = Vec::new();
    for (idx, line) in raw.lines().enumerate() {
        let trimmed = line.trim();
        if idx == 0 || trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.split(',');
        let year: u16 = parts.next().expect("year").trim().parse().expect("year");
        let cpi_f: f64 = parts.next().expect("cpi").trim().parse().expect("cpi");
        rows.push((year, (cpi_f * 10.0).round() as u16));
    }
    assert!(rows.len() >= 100, "anti-vacuity: expected >= 100 CPI rows");
    let mut out = format!("pub const BLS_CPI_U: [(u16, u16); {}] = [\n", rows.len());
    for (y, c) in rows {
        out.push_str(&format!("    ({y}, {c}),\n"));
    }
    out.push_str("];\n");
    fs::write(out_dir.join("bls_cpi_data.rs"), out).expect("write bls_cpi_data.rs");
}

fn gen_airway(out_dir: &Path) {
    let csv_path = Path::new("data/airway_deseq2_top40.csv");
    println!("cargo:rerun-if-changed={}", csv_path.display());
    let raw = fs::read_to_string(csv_path).expect("read data/airway_deseq2_top40.csv");
    let mut rows = Vec::new();
    for (idx, line) in raw.lines().enumerate() {
        let trimmed = line.trim();
        if idx == 0 || trimmed.is_empty() {
            continue;
        }
        let parts: Vec<&str> = trimmed.split(',').collect();
        assert_eq!(parts.len(), 5, "expected 5 columns in airway CSV");
        let bm: f64 = parts[2].trim().parse().expect("base_mean");
        let lfc: f64 = parts[3].trim().parse().expect("log2_fc");
        let pval: f64 = parts[4].trim().parse().expect("p_value");
        rows.push((parts[0].trim(), parts[1].trim(), bm, lfc, pval));
    }
    assert!(rows.len() >= 30, "anti-vacuity: expected >= 30 airway rows");
    let mut out = format!(
        "pub const AIRWAY_GENES: [(&str, &str, f64, f64, f64); {}] = [\n",
        rows.len()
    );
    for (sym, ens, bm, lfc, pv) in rows {
        out.push_str(&format!(
            "    (\"{sym}\", \"{ens}\", {bm:?}, {lfc:?}, {pv:?}),\n"
        ));
    }
    out.push_str("];\n");
    fs::write(out_dir.join("airway_data.rs"), out).expect("write airway_data.rs");
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let out_dir = env::var("OUT_DIR").expect("OUT_DIR");
    let out_path = Path::new(&out_dir);
    gen_bls_cpi(out_path);
    gen_airway(out_path);
}
