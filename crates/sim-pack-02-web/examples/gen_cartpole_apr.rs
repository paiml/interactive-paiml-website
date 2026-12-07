//! Deterministic generator for `site/assets/games-apr/cartpole-policy.apr`.

use std::env;
use std::error::Error;
use std::fs;
use std::path::PathBuf;

use sim_pack_02_web::cart_pole::default_cartpole_policy;

fn main() -> Result<(), Box<dyn Error>> {
    let out_path = env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("site/assets/games-apr/cartpole-policy.apr"));
    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let brain = default_cartpole_policy();
    let blob = brain.encode_apr();
    let sha = brain.file_sha256_hex();
    fs::write(&out_path, &blob)?;
    println!("{sha}  {}", out_path.display());
    Ok(())
}
