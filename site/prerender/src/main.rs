//! `site-prerender SITE_DIR OUT_DIR`

use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [site, out] = args.as_slice() else {
        eprintln!("usage: site-prerender SITE_DIR OUT_DIR");
        return ExitCode::from(2);
    };
    match site_prerender::build(Path::new(site), Path::new(out)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("site-prerender: {e}");
            ExitCode::FAILURE
        }
    }
}
