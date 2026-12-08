//! Build-time CSV codegen: compiles cited FRED Phillips Curve & NAIRU (F11) and
//! US Federal Debt-to-GDP & Primary Balance (F12) CSVs into compact delta-encoded
//! fixed-point `i32` static tables reconstructed to `f64` at runtime.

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

fn emit_phillips_tables(code: &mut String) {
    let rows = load_csv_rows("fred_phillips_nairu_annual.csv", 4);
    let start_year: i32 = rows[0][0].parse().expect("phillips start year");
    let mut unrate = Vec::with_capacity(rows.len());
    let mut cpi_yoy = Vec::with_capacity(rows.len());
    let mut nrou = Vec::with_capacity(rows.len());
    for (i, r) in rows.iter().enumerate() {
        let yr: i32 = r[0].parse().expect("phillips year");
        assert_eq!(yr, start_year + i as i32, "phillips year gap at {yr}");
        unrate.push(parse_scaled_i32(&r[1], 100.0));
        cpi_yoy.push(parse_scaled_i32(&r[2], 100.0));
        nrou.push(parse_scaled_i32(&r[3], 100.0));
    }
    code.push_str(&format!(
        "pub const PHILLIPS_START_YEAR: i32 = {start_year};\n"
    ));
    code.push_str(&format!(
        "pub const PHILLIPS_LEN: usize = {};\n",
        rows.len()
    ));
    code.push_str(&format_i32_array(
        "PHILLIPS_UNRATE_D100",
        &delta_encode(&unrate),
    ));
    code.push_str(&format_i32_array(
        "PHILLIPS_CPI_YOY_D100",
        &delta_encode(&cpi_yoy),
    ));
    code.push_str(&format_i32_array(
        "PHILLIPS_NROU_D100",
        &delta_encode(&nrou),
    ));
}

fn emit_debt_gdp_tables(code: &mut String) {
    let rows = load_csv_rows("fred_federal_debt_gdp_annual.csv", 5);
    let start_year: i32 = rows[0][0].parse().expect("debt start year");
    let mut debt_gdp = Vec::with_capacity(rows.len());
    let mut primary_bal = Vec::with_capacity(rows.len());
    let mut eff_r = Vec::with_capacity(rows.len());
    let mut nom_g = Vec::with_capacity(rows.len());
    for (i, r) in rows.iter().enumerate() {
        let yr: i32 = r[0].parse().expect("debt year");
        assert_eq!(yr, start_year + i as i32, "debt year gap at {yr}");
        debt_gdp.push(parse_scaled_i32(&r[1], 100.0));
        primary_bal.push(parse_scaled_i32(&r[2], 100.0));
        eff_r.push(parse_scaled_i32(&r[3], 100.0));
        nom_g.push(parse_scaled_i32(&r[4], 100.0));
    }
    code.push_str(&format!("pub const DEBT_START_YEAR: i32 = {start_year};\n"));
    code.push_str(&format!("pub const DEBT_LEN: usize = {};\n", rows.len()));
    code.push_str(&format_i32_array(
        "DEBT_RATIO_D100",
        &delta_encode(&debt_gdp),
    ));
    code.push_str(&format_i32_array(
        "DEBT_PB_D100",
        &delta_encode(&primary_bal),
    ));
    code.push_str(&format_i32_array("DEBT_R_D100", &delta_encode(&eff_r)));
    code.push_str(&format_i32_array("DEBT_G_D100", &delta_encode(&nom_g)));
}

fn main() {
    let mut code =
        String::from("// Auto-generated by build.rs from cited US-Gov-PD CSVs. Do not edit.\n\n");
    emit_phillips_tables(&mut code);
    emit_debt_gdp_tables(&mut code);

    let out_dir = env::var("OUT_DIR").expect("OUT_DIR");
    let dest = Path::new(&out_dir).join("finance_pack_06_data.rs");
    fs::write(&dest, code).expect("write generated data");
}
