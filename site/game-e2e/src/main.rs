//! `game-e2e` CLI entrypoint.
//!
//! Exit 0 on 100% GAME PLAYED conformance (or `--self-test` pass), 1 on failure.

use std::process::ExitCode;

fn run(args: &[String]) -> Result<String, String> {
    game_e2e::run_cli(args)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(report) => {
            println!("{report}");
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("game-e2e: FAILED: {err}");
            ExitCode::from(1)
        }
    }
}
