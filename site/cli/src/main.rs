//! CLI binary for `interactive-paiml`.

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match interactive_paiml::run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("interactive-paiml: {e}");
            ExitCode::FAILURE
        }
    }
}
