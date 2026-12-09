//! Deterministic generator for `site/assets/games-apr/tron-lookahead.apr`.

use std::env;
use std::error::Error;
use std::fs;
use std::path::PathBuf;

use arcade_pack_04_web::tron_cycles::default_tron_policy;

fn main() -> Result<(), Box<dyn Error>> {
    let out_path = env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("site/assets/games-apr/tron-lookahead.apr"));
    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let brain = default_tron_policy();
    let blob = brain.encode_apr();
    let sha = brain.file_sha256_hex();
    fs::write(&out_path, &blob)?;
    println!("{sha}  {}", out_path.display());
    Ok(())
}
