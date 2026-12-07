//! Dynamic discovery of deployed games under `site/content/games/` and `.wasm` assets under `site/public/`.

use crate::ctx_err;
use serde::Deserialize;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// A single deployed game route discovered dynamically from `site/content/games/*.toml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameTarget {
    pub slug: String,
    pub game_id: String,
    pub title: String,
    pub bundle: String,
    pub preset: String,
    pub seed: u64,
    pub route: String,
    pub is_studio: bool,
}

#[derive(Deserialize)]
struct GameListFile {
    #[serde(default)]
    game: Vec<RawGameEntry>,
}

#[derive(Deserialize)]
struct RawGameEntry {
    slug: String,
    game_id: String,
    title: String,
    bundle: String,
    preset: String,
    seed: u64,
}

#[derive(Deserialize)]
struct RawStudioEntry {
    studio_id: String,
    slug: String,
    title: String,
    seed: u64,
}

fn parse_games_toml(path: &Path, raw: &str, out: &mut Vec<GameTarget>) -> Result<(), String> {
    let ctx = path.display().to_string();
    let doc: toml::Value = ctx_err(&ctx, toml::from_str(raw))?;
    if doc.get("studio_id").is_some() {
        let studio: RawStudioEntry = ctx_err(&ctx, toml::from_str(raw))?;
        out.push(GameTarget {
            route: format!("/games/{}/", studio.slug),
            slug: studio.slug,
            game_id: studio.studio_id,
            title: studio.title,
            bundle: "gamestudio".to_string(),
            preset: "pillar_boss_3d".to_string(),
            seed: studio.seed,
            is_studio: true,
        });
        return Ok(());
    }
    let list: GameListFile = ctx_err(&ctx, toml::from_str(raw))?;
    if list.game.is_empty() {
        return Err(format!("{ctx}: no [[game]] entries found"));
    }
    for g in list.game {
        out.push(GameTarget {
            route: format!("/games/{}/", g.slug),
            slug: g.slug,
            game_id: g.game_id,
            title: g.title,
            bundle: g.bundle,
            preset: g.preset,
            seed: g.seed,
            is_studio: false,
        });
    }
    Ok(())
}

/// Discover every deployed game declared across `site/content/games/*.toml`.
pub fn discover_games(site_dir: &Path) -> Result<Vec<GameTarget>, String> {
    let games_dir = site_dir.join("content").join("games");
    let entries = ctx_err(&games_dir.display().to_string(), fs::read_dir(&games_dir))?;
    let mut toml_paths: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|x| x.to_str()) == Some("toml"))
        .collect();
    toml_paths.sort();

    let mut games = Vec::new();
    for path in toml_paths {
        let raw = ctx_err(&path.display().to_string(), fs::read_to_string(&path))?;
        parse_games_toml(&path, &raw, &mut games)?;
    }
    if games.is_empty() {
        return Err(format!("no games discovered in {}", games_dir.display()));
    }
    let mut seen = BTreeSet::new();
    for g in &games {
        if !seen.insert(g.slug.clone()) {
            return Err(format!("duplicate game slug: {}", g.slug));
        }
    }
    Ok(games)
}

fn walk_wasm_dir(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = ctx_err(&dir.display().to_string(), fs::read_dir(dir))?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            walk_wasm_dir(&p, out)?;
        } else if p.extension().and_then(|e| e.to_str()) == Some("wasm") {
            out.push(p);
        }
    }
    Ok(())
}

/// Discover every `.wasm` binary under `public_dir` in deterministic sorted order.
pub fn discover_wasm_files(public_dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    walk_wasm_dir(public_dir, &mut files)?;
    files.sort();
    if files.is_empty() {
        return Err(format!(
            "no .wasm binaries found under {}",
            public_dir.display()
        ));
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ipaiml-cat-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        dir
    }

    #[test]
    fn discovers_real_site_games_and_studio_and_rejects_invalid_inputs() {
        let site_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let games = discover_games(&site_dir).expect("real games");
        assert!(games.len() >= 10);
        assert!(games.iter().any(|g| g.slug == "pong"));
        assert!(games.iter().any(|g| g.slug == "battlezone-3d"));

        let tmp = temp_dir("studio");
        let games_dir = tmp.join("content/games");
        fs::create_dir_all(&games_dir).unwrap();
        assert!(discover_games(&tmp).is_err());

        fs::write(
            games_dir.join("studio.toml"),
            "studio_id = \"GSTUDIO-001\"\nslug = \"studio\"\ntitle = \"Studio\"\nseed = 7\n",
        )
        .unwrap();
        let one = discover_games(&tmp).expect("studio game");
        assert_eq!(one.len(), 1);
        assert!(one[0].is_studio);
        assert_eq!(one[0].route, "/games/studio/");

        fs::write(
            games_dir.join("dup.toml"),
            "[[game]]\nslug = \"studio\"\ngame_id = \"G1\"\ntitle = \"Dup\"\nbundle = \"b\"\npreset = \"p\"\nseed = 1\n",
        )
        .unwrap();
        assert!(discover_games(&tmp).is_err());

        let bad_tmp = temp_dir("badtoml");
        fs::create_dir_all(bad_tmp.join("content/games")).unwrap();
        fs::write(bad_tmp.join("content/games/bad.toml"), "not = [toml").unwrap();
        assert!(discover_games(&bad_tmp).is_err());
        fs::write(bad_tmp.join("content/games/bad.toml"), "empty = 1").unwrap();
        assert!(discover_games(&bad_tmp).is_err());
        fs::write(bad_tmp.join("content/games/bad.toml"), "game = []\n").unwrap();
        assert!(discover_games(&bad_tmp).is_err());
        fs::write(
            bad_tmp.join("content/games/bad.toml"),
            "studio_id = \"bad-type\"\n",
        )
        .unwrap();
        assert!(discover_games(&bad_tmp).is_err());

        let pub_dir = tmp.join("public");
        fs::create_dir_all(pub_dir.join("sub")).unwrap();
        assert!(discover_wasm_files(&pub_dir).is_err());
        fs::write(pub_dir.join("sub/ignore.txt"), b"x").unwrap();
        fs::write(pub_dir.join("sub/a.wasm"), b"x").unwrap();
        let wasms = discover_wasm_files(&pub_dir).expect("wasm list");
        assert_eq!(wasms.len(), 1);
        assert!(discover_wasm_files(&tmp.join("missing")).is_err());

        let _ = fs::remove_dir_all(&tmp);
        let _ = fs::remove_dir_all(&bad_tmp);
    }
}
