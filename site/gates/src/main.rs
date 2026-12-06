//! `site-gates SITE_DIR BUILT_DIR`
//!
//! Exit 0 conforms, 1 refused, 2 the gate did not run.

use std::path::Path;
use std::process::ExitCode;

fn run(args: &[String]) -> Result<Vec<site_gates::checks::Finding>, String> {
    let [site, built] = args else {
        return Err("usage: site-gates SITE_DIR BUILT_DIR".into());
    };
    site_gates::verify(Path::new(site), Path::new(built))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(findings) if findings.is_empty() => {
            println!("site-gates: conforms");
            ExitCode::SUCCESS
        }
        Ok(findings) => {
            for f in &findings {
                eprintln!("site-gates: [{}] {}: {}", f.rule, f.path, f.message);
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
