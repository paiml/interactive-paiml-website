//! CLI binary for `site-gates`.

use std::env;
use std::path::Path;
use std::process::ExitCode;

fn run(args: &[String]) -> Result<Vec<site_gates::checks::Finding>, String> {
    match args {
        [site, built] => site_gates::verify(Path::new(site), Path::new(built)),
        [flag, nt_out, site, built] if flag == "--emit-nt" => {
            site_gates::verify_with_nt(Path::new(site), Path::new(built), Some(Path::new(nt_out)))
        }
        _ => Err("usage: site-gates [--emit-nt OUT_NT] SITE_DIR BUILT_DIR".into()),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match run(&args) {
        Ok(findings) if findings.is_empty() => {
            println!("site-gates: conforms");
            ExitCode::SUCCESS
        }
        Ok(findings) => {
            for f in &findings {
                eprintln!("[{}] {}: {}", f.rule, f.path, f.message);
            }
            eprintln!("site-gates: refused ({} findings)", findings.len());
            ExitCode::from(1)
        }
        Err(e) => {
            eprintln!("site-gates: not run: {e}");
            ExitCode::from(2)
        }
    }
}
