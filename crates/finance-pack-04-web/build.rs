//! Build-time CSV codegen: compiles cited FRED Taylor Rule (F07) and FHFA HPI Affordability (F08)
//! CSVs into compact delta-encoded fixed-point `i32` static tables reconstructed to `f64` at runtime.

use std::env;
use std::fs;
use std::path::Path;

fn parse_scaled_i32(raw: &str, scale: f64) -> i32 {
    let v: f64 = raw
        .trim()
        .parse()
        .unwrap_or_else(|e| panic!("invalid float {raw:?}: {e}"));
    (v * scale).round() as i32
}

fn delta_encode(values: &[i32]) -> Vec<i32> {
    let mut out = Vec::with_capacity(values.len());
    let mut prev = 0i32;
    for &v in values {
        out.push(v - prev);
        prev = v;
    }
    out
}

fn format_i32_array(name: &str, vals: &[i32]) -> String {
    let mut s = format!("pub const {name}: [i32; {}] = [", vals.len());
    for (i, v) in vals.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push_str(&v.to_string());
    }
    s.push_str("];\n");
    s
}

fn verify_site_csv(filename: &str, local_path: &Path) {
    let site_path = Path::new("../../site/content/finance/data").join(filename);
    if site_path.exists() {
        let local_bytes = fs::read(local_path).expect("read local csv");
        let site_bytes = fs::read(&site_path).expect("read site csv");
        assert_eq!(
            local_bytes, site_bytes,
            "data/{filename} drifted from site/content/finance/data/{filename}"
        );
        println!("cargo:rerun-if-changed={}", site_path.display());
    }
}

fn load_csv_rows(filename: &str, expected_cols: usize) -> Vec<Vec<String>> {
    let local_path = Path::new("data").join(filename);
    println!("cargo:rerun-if-changed={}", local_path.display());
    verify_site_csv(filename, &local_path);
    let content = fs::read_to_string(&local_path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", local_path.display()));
    let mut rows = Vec::new();
    for (idx, line) in content.lines().enumerate() {
        let trimmed = line.trim();
        if idx == 0 || trimmed.is_empty() {
            continue;
        }
        let cols: Vec<String> = trimmed.split(',').map(|c| c.trim().to_string()).collect();
        assert_eq!(
            cols.len(),
            expected_cols,
            "{filename} line {} expected {expected_cols} cols",
            idx + 1
        );
        rows.push(cols);
    }
    assert!(!rows.is_empty(), "{filename} has zero data rows");
    rows
}

fn emit_taylor_tables(code: &mut String) {
    let rows = load_csv_rows("fred_taylor_rule_annual.csv", 4);
    let start_year: i32 = rows[0][0].parse().expect("taylor start year");
    let mut fedfunds = Vec::with_capacity(rows.len());
    let mut core_pce = Vec::with_capacity(rows.len());
    let mut output_gap = Vec::with_capacity(rows.len());
    for (i, r) in rows.iter().enumerate() {
        let yr: i32 = r[0].parse().expect("taylor year");
        assert_eq!(yr, start_year + i as i32, "taylor year gap at {yr}");
        fedfunds.push(parse_scaled_i32(&r[1], 100.0));
        core_pce.push(parse_scaled_i32(&r[2], 100.0));
        output_gap.push(parse_scaled_i32(&r[3], 100.0));
    }
    code.push_str(&format!(
        "pub const TAYLOR_START_YEAR: i32 = {start_year};\n"
    ));
    code.push_str(&format!("pub const TAYLOR_LEN: usize = {};\n", rows.len()));
    code.push_str(&format_i32_array(
        "TAYLOR_FEDFUNDS_D100",
        &delta_encode(&fedfunds),
    ));
    code.push_str(&format_i32_array(
        "TAYLOR_CORE_PCE_D100",
        &delta_encode(&core_pce),
    ));
    code.push_str(&format_i32_array(
        "TAYLOR_OUTPUT_GAP_D100",
        &delta_encode(&output_gap),
    ));
}

fn emit_hpi_tables(code: &mut String) {
    let rows = load_csv_rows("fhfa_hpi_affordability_annual.csv", 5);
    let start_year: i32 = rows[0][0].parse().expect("hpi start year");
    let mut hpi_nom = Vec::with_capacity(rows.len());
    let mut cpi_u = Vec::with_capacity(rows.len());
    let mut income = Vec::with_capacity(rows.len());
    let mut mortgage = Vec::with_capacity(rows.len());
    for (i, r) in rows.iter().enumerate() {
        let yr: i32 = r[0].parse().expect("hpi year");
        assert_eq!(yr, start_year + i as i32, "hpi year gap at {yr}");
        hpi_nom.push(parse_scaled_i32(&r[1], 100.0));
        cpi_u.push(parse_scaled_i32(&r[2], 10.0));
        income.push(parse_scaled_i32(&r[3], 1.0));
        mortgage.push(parse_scaled_i32(&r[4], 100.0));
    }
    code.push_str(&format!(
        "\npub const HPI_START_YEAR: i32 = {start_year};\n"
    ));
    code.push_str(&format!("pub const HPI_LEN: usize = {};\n", rows.len()));
    code.push_str(&format_i32_array("HPI_NOM_D100", &delta_encode(&hpi_nom)));
    code.push_str(&format_i32_array("HPI_CPI_D10", &delta_encode(&cpi_u)));
    code.push_str(&format_i32_array("HPI_INCOME_D1", &delta_encode(&income)));
    code.push_str(&format_i32_array(
        "HPI_MORTGAGE_D100",
        &delta_encode(&mortgage),
    ));
}

fn main() {
    let mut code =
        String::from("// Auto-generated by build.rs from cited US-Gov-PD CSVs. Do not edit.\n\n");
    emit_taylor_tables(&mut code);
    emit_hpi_tables(&mut code);

    let out_dir = env::var("OUT_DIR").expect("OUT_DIR");
    let dest = Path::new(&out_dir).join("finance_pack_04_data.rs");
    fs::write(&dest, code).expect("write generated data");
}
