//! Deterministic generator for `site/assets/games-apr/heat-runner.apr`.

use std::env;
use std::error::Error;
use std::fs;
use std::path::PathBuf;

use arcade_pack_04_web::heat_runner::default_policy;

fn main() -> Result<(), Box<dyn Error>> {
    let out_path = env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("site/assets/games-apr/heat-runner.apr"));
    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let brain = default_policy();
    fs::write(&out_path, brain.encode_apr())?;
    println!("{}  {}", brain.file_sha256_hex(), out_path.display());
    Ok(())
}
