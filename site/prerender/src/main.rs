//! `site-prerender SITE_DIR OUT_DIR` (needs `SITE_COMMIT` and `SITE_COMMIT_TIME`; refuses without them)
//! `site-prerender --queue|--pick SITE_DIR QUEUE_DIR YYYY-MM-DD`
//! `site-prerender --export-verify SITE_DIR WORK_DIR`

use std::path::Path;
use std::process::ExitCode;

fn run(args: &[String]) -> Result<(), String> {
    match args {
        [site, out] => {
            let stamp = site_prerender::stamp::BuildStamp::from_env()?;
            site_prerender::build(Path::new(site), Path::new(out), &stamp)
        }
        [flag, site, work] if flag == "--export-verify" => {
            site_prerender::export_verify_artifacts(Path::new(site), Path::new(work)).map(|_| ())
        }
        [flag, site, queue, date] if flag == "--queue" => {
            site_prerender::build_marketing_queue(Path::new(site), Path::new(queue), date)
                .map(|_| ())
        }
        [flag, site, queue, date] if flag == "--pick" => {
            let rel =
                site_prerender::build_daily_marketing_pick(Path::new(site), Path::new(queue), date)?;
            println!("{rel}");
            Ok(())
        }
        _ => Err(
            "usage: site-prerender SITE_DIR OUT_DIR | --export-verify SITE_DIR WORK_DIR | --queue|--pick SITE_DIR QUEUE_DIR YYYY-MM-DD"
                .into(),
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
