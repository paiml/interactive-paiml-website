//! Deterministic generator for `site/assets/games-apr/*.apr` + `SHA256SUMS`.

use std::env;
use std::error::Error;
use std::fs;
use std::path::PathBuf;

use gamestudio_web::apr_brain::{preset_brain, sha256, GAME_BRAIN_SLUGS};
use gamestudio_web::engine::train_evolution_strategies;
use gamestudio_web::fmt_util::hex_encode;
use gamestudio_web::spec::{GameSpec, TemplateId};

fn main() -> Result<(), Box<dyn Error>> {
    let out_dir = env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("site/assets/games-apr"));
    fs::create_dir_all(&out_dir)?;

    let mut sums = String::new();
    for &slug in &GAME_BRAIN_SLUGS {
        let mut brain = preset_brain(slug);
        if slug == "game-hunter" {
            // Polish the flagship hunter policy across 2 deterministic ES steps.
            let s3d = GameSpec::from_template(TemplateId::PillarBoss3d);
            let _ = train_evolution_strategies(&mut brain, &s3d, 202_691);
            let _ = train_evolution_strategies(&mut brain, &s3d, 202_692);
        }
        let blob = brain.encode_apr();
        let hash = hex_encode(&sha256(&blob));
        let fname = format!("{slug}.apr");
        fs::write(out_dir.join(&fname), &blob)?;
        sums.push_str(&format!("{hash}  {fname}\n"));
    }
    fs::write(out_dir.join("SHA256SUMS"), sums.as_bytes())?;
    println!(
        "generated {} .apr brains in {}",
        GAME_BRAIN_SLUGS.len(),
        out_dir.display()
    );
    Ok(())
}
