//! `site-prerender SITE_DIR OUT_DIR`
//! `site-prerender --queue SITE_DIR QUEUE_DIR YYYY-MM-DD`

use std::path::Path;
use std::process::ExitCode;

fn run(args: &[String]) -> Result<(), String> {
    match args {
        [site, out] => site_prerender::build(Path::new(site), Path::new(out)),
        [flag, site, queue, date] if flag == "--queue" => {
            site_prerender::build_marketing_queue(Path::new(site), Path::new(queue), date)
                .map(|_| ())
        }
        _ => Err(
            "usage: site-prerender SITE_DIR OUT_DIR | --queue SITE_DIR QUEUE_DIR YYYY-MM-DD".into(),
        ),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("site-prerender: {e}");
            ExitCode::FAILURE
        }
    }
}
