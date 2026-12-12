//! Vendored Rust+WASM bundles (`site/vendor/<name>/bundle.tar.gz` + `MANIFEST.toml`).
//! Every shipped file is verified against its SHA-256 in `MANIFEST.toml`, then content-hashed.

use crate::content::Content;
use flate2::read::GzDecoder;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::path::Path;

const ARCHIVE: &str = "bundle.tar.gz";

/// Specification of one vendored WASM bundle.
pub struct Spec<'a> {
    pub dir: &'a str,
    pub out_dir: &'a str,
    pub prefix: &'a str,
}

/// Convert a pack directory/slug (e.g. `arcade-pack-01`) into its wasm-bindgen file prefix (`arcade_pack_01`).
pub fn pack_prefix(pack: &str) -> String {
    pack.replace('-', "_")
}

/// Derive the exact sorted set of active WASM packs referenced by live content items.
pub fn active_packs(c: &Content, apr_hashes: &BTreeMap<String, String>) -> BTreeSet<String> {
    let mut packs: BTreeSet<String> = c
        .simulations
        .iter()
        .map(|s| s.bundle.clone())
        .chain(c.math.iter().map(|m| m.bundle.clone()))
        .chain(c.games.iter().map(|g| g.bundle.clone()))
        .chain(c.finance.iter().map(|f| f.bundle.clone()))
        .chain(c.notebooks.iter().map(|n| n.bundle.clone()))
        .collect();
    if c.models.iter().any(|m| apr_hashes.contains_key(&m.slug)) {
        packs.insert("apr_rt".into());
    }
    if c.solutions
        .iter()
        .any(|sol| sol.slug == "bashrs-strict-ci-gate")
    {
        packs.insert("bashrs".into());
    }
    if !c.game_studio.slug.is_empty() {
        packs.insert("gamestudio".into());
    }
    if !c.terminals.is_empty() {
        packs.insert("termsim".into());
    }
    if !c.maps_atlas.atlas_route.is_empty() {
        packs.insert("maps".into());
    }
    packs.insert("mp4-export".into());
    packs
}

/// Render the deterministic `.active-bundles` manifest (one sorted pack name per line).
pub fn render_active_bundles(active: &BTreeSet<String>) -> String {
    let mut out = String::new();
    for pack in active {
        out.push_str(pack);
        out.push('\n');
    }
    out
}

/// Reject empty active pack sets, missing active pack directories, and orphan directories under `site/vendor/`.
pub fn check_vendor_packs(site_dir: &Path, active: &BTreeSet<String>) -> Result<(), String> {
    if active.is_empty() {
        return Err("active pack registry is empty".into());
    }
    let vendor_dir = site_dir.join("vendor");
    let entries = fs::read_dir(&vendor_dir).map_err(io_err(&vendor_dir))?;
    let mut on_disk = BTreeSet::new();
    for entry in entries {
        let entry = entry.map_err(io_err(&vendor_dir))?;
        let name = entry.file_name().to_string_lossy().to_string();
        if !active.contains(&name) {
            return Err(format!(
                "orphan vendor pack '{name}' under site/vendor/ is not referenced by any live content item"
            ));
        }
        on_disk.insert(name);
    }
    for pack in active {
        let pdir = vendor_dir.join(pack);
        if !on_disk.contains(pack) || !pdir.is_dir() {
            return Err(format!(
                "missing active vendor pack '{pack}' in site/vendor/"
            ));
        }
        let manifest_ok = fs::metadata(pdir.join("MANIFEST.toml")).is_ok_and(|m| m.len() > 0);
        let archive_ok = fs::metadata(pdir.join(ARCHIVE)).is_ok_and(|m| m.len() > 0);
        if !manifest_ok || !archive_ok {
            return Err(format!(
                "empty or incomplete active vendor pack '{pack}' in site/vendor/"
            ));
        }
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    aprender_rev: String,
    sha256: BTreeMap<String, String>,
}

/// Verified, content-hashed output files for a vendored WASM bundle.
pub struct Bundle {
    pub files: BTreeMap<String, Vec<u8>>,
    pub boot: String,
    pub web: String,
    pub wasm_file: String,
    pub wasm_sha256: String,
    pub repo_commit: String,
}

fn io_err(path: &Path) -> impl Fn(std::io::Error) -> String + '_ {
    move |e| format!("{}: {e}", path.display())
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn hashed_name(stem: &str, ext: &str, bytes: &[u8]) -> String {
    format!("{stem}.{}.{ext}", &sha256_hex(bytes)[..16])
}

fn take(files: &mut BTreeMap<String, Vec<u8>>, name: &str) -> Result<Vec<u8>, String> {
    files
        .remove(name)
        .ok_or_else(|| format!("vendor bundle missing {name}"))
}

fn rename_once(bytes: &[u8], from: &str, to: &str, file: &str) -> Result<Vec<u8>, String> {
    let text = std::str::from_utf8(bytes).map_err(|e| format!("{file}: {e}"))?;
    let count = text.matches(from).count();
    if count != 1 {
        return Err(format!("{file} mentions {from} {count} times, expected 1"));
    }
    Ok(text.replace(from, to).into_bytes())
}

fn unpack(path: &Path) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let err = io_err(path);
    let file = fs::File::open(path).map_err(&err)?;
    let mut archive = tar::Archive::new(GzDecoder::new(file));
    let mut files = BTreeMap::new();
    for entry in archive.entries().map_err(&err)? {
        let mut entry = entry.map_err(&err)?;
        let name = entry.path().map_err(&err)?.display().to_string();
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).map_err(&err)?;
        files.insert(name, bytes);
    }
    Ok(files)
}

fn verify_manifest(manifest: &Manifest, files: &BTreeMap<String, Vec<u8>>) -> Result<(), String> {
    let rev = &manifest.aprender_rev;
    if rev.len() != 40 || !rev.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("MANIFEST.toml: aprender_rev must be a 40-hex commit hash".into());
    }
    if files.len() != manifest.sha256.len() {
        return Err("vendor bundle file count does not match MANIFEST.toml".into());
    }
    for (name, expected) in &manifest.sha256 {
        let Some(bytes) = files.get(name) else {
            return Err(format!("MANIFEST.toml lists missing file {name}"));
        };
        let actual = sha256_hex(bytes);
        if &actual != expected {
            return Err(format!("{name}: sha256 mismatch (got {actual})"));
        }
    }
    Ok(())
}

/// Load, SHA-256 verify, and content-hash a vendored WASM bundle.
pub fn load(site_dir: &Path, spec: &Spec<'_>) -> Result<Bundle, String> {
    let dir = site_dir.join("vendor").join(spec.dir);
    let manifest_path = dir.join("MANIFEST.toml");
    let raw = fs::read_to_string(&manifest_path).map_err(io_err(&manifest_path))?;
    let manifest: Manifest =
        toml::from_str(&raw).map_err(|e| format!("{}: {e}", manifest_path.display()))?;
    let mut files = unpack(&dir.join(ARCHIVE))?;
    verify_manifest(&manifest, &files)?;

    let p = spec.prefix;
    let (wasm_src, web_src, boot_src) = (
        format!("{p}_web_bg.wasm"),
        format!("{p}_web.js"),
        format!("{p}_boot.js"),
    );

    let wasm = take(&mut files, &wasm_src)?;
    let wasm_sha256 = sha256_hex(&wasm);
    let wasm_out = hashed_name(&format!("{p}_web_bg"), "wasm", &wasm);
    let web_raw = take(&mut files, &web_src)?;
    let web = rename_once(&web_raw, &wasm_src, &wasm_out, &web_src)?;
    let web_out = hashed_name(&format!("{p}_web"), "js", &web);
    let boot_raw = take(&mut files, &boot_src)?;
    let boot = rename_once(&boot_raw, &web_src, &web_out, &boot_src)?;
    let boot_out = hashed_name(&format!("{p}_boot"), "js", &boot);
    if wasm.is_empty() || web.is_empty() || boot.is_empty() {
        return Err(format!("{}: empty bundle asset", spec.dir));
    }

    let mut out = BTreeMap::new();
    out.insert(format!("{}/{wasm_out}", spec.out_dir), wasm);
    out.insert(format!("{}/{web_out}", spec.out_dir), web);
    out.insert(format!("{}/{boot_out}", spec.out_dir), boot);
    Ok(Bundle {
        files: out,
        boot: format!("{}/{boot_out}", spec.out_dir),
        web: format!("{}/{web_out}", spec.out_dir),
        wasm_file: format!("{}/{wasm_out}", spec.out_dir),
        wasm_sha256,
        repo_commit: manifest.aprender_rev,
    })
}

/// Load, SHA-256 verify, and content-hash an active pack by pack name.
pub fn load_pack(site_dir: &Path, pack: &str) -> Result<Bundle, String> {
    let prefix = pack_prefix(pack);
    let spec = Spec {
        dir: pack,
        out_dir: pack,
        prefix: &prefix,
    };
    load(site_dir, &spec)
}

/// Verified static `.apr` binary assets and their per-slug SHA-256 digests.
pub struct AprAssets {
    pub files: BTreeMap<String, Vec<u8>>,
    pub hashes: BTreeMap<String, String>,
}

fn load_apr_dir(dir: &Path, out_prefix: &str) -> Result<AprAssets, String> {
    let sums_path = dir.join("SHA256SUMS");
    let raw = fs::read_to_string(&sums_path).map_err(io_err(&sums_path))?;
    let mut files = BTreeMap::new();
    let mut hashes = BTreeMap::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.split_ascii_whitespace();
        let (Some(expected), Some(fname), None) = (parts.next(), parts.next(), parts.next()) else {
            return Err(format!("SHA256SUMS: malformed line '{trimmed}'"));
        };
        let Some(slug) = fname.strip_suffix(".apr") else {
            return Err(format!("SHA256SUMS: expected .apr filename, got '{fname}'"));
        };
        let blob_path = dir.join(fname);
        let bytes = fs::read(&blob_path).map_err(io_err(&blob_path))?;
        let actual = sha256_hex(&bytes);
        if actual != expected {
            return Err(format!("{fname}: sha256 mismatch (got {actual})"));
        }
        files.insert(format!("{out_prefix}/{fname}"), bytes);
        hashes.insert(slug.to_string(), actual);
    }
    if hashes.is_empty() {
        return Err("SHA256SUMS: no .apr entries listed".into());
    }
    files.insert(format!("{out_prefix}/SHA256SUMS"), raw.into_bytes());
    Ok(AprAssets { files, hashes })
}

/// Load and SHA-256-verify `site/assets/apr/SHA256SUMS` and all listed `.apr` binaries.
pub fn load_apr_assets(site_dir: &Path) -> Result<AprAssets, String> {
    load_apr_dir(&site_dir.join("assets/apr"), "apr")
}

/// Load and SHA-256-verify `site/assets/games-apr/SHA256SUMS` and all listed game policy `.apr` binaries.
pub fn load_game_apr_assets(site_dir: &Path) -> Result<AprAssets, String> {
    load_apr_dir(&site_dir.join("assets/games-apr"), "games-apr")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Names of the directories under `vendor` that hold a `MANIFEST.toml`.
    fn manifest_packs(vendor: &Path) -> BTreeSet<String> {
        fs::read_dir(vendor)
            .expect("vendor dir readable")
            .filter_map(|e| {
                let e = e.ok()?;
                e.path()
                    .join("MANIFEST.toml")
                    .is_file()
                    .then(|| e.file_name().to_string_lossy().into_owned())
            })
            .collect()
    }

    #[test]
    fn active_set_mismatch_is_detected() {
        let tmp = std::env::temp_dir().join(format!("ipaiml-manifest-set-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let vendor = tmp.join("vendor");
        for dir in ["sim", "orphan"] {
            fs::create_dir_all(vendor.join(dir)).unwrap();
            fs::write(vendor.join(dir).join("MANIFEST.toml"), "x").unwrap();
        }
        let mut active: BTreeSet<String> = ["sim".to_string()].into();
        // Planted case 1: a vendor dir with a manifest is missing from the active set.
        assert_ne!(active, manifest_packs(&vendor));
        // Planted case 2: the active set names a pack with no directory.
        active.insert("missing-pack".to_string());
        active.insert("orphan".to_string());
        assert_ne!(active, manifest_packs(&vendor));
        // Matching sets compare equal.
        let matching: BTreeSet<String> = manifest_packs(&vendor);
        assert_eq!(matching, ["orphan".to_string(), "sim".to_string()].into());
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn loads_active_packs_from_real_catalog() {
        let site = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let c = crate::content::load(&site.join("content")).expect("content loads");
        let apr = load_apr_assets(&site).expect("apr assets load");
        assert!(apr.hashes.len() >= 55);
        assert!(apr.hashes.contains_key("ols-regression"));
        assert!(apr.hashes.contains_key("kmeans-lloyd"));
        assert!(apr.hashes.contains_key("mlp-classifier"));
        assert!(apr.hashes.contains_key("ngram-language-model"));

        let active = active_packs(&c, &apr.hashes);
        // Active set == dirs under site/vendor/ holding MANIFEST.toml. No pack is excluded on purpose.
        assert_eq!(
            active,
            manifest_packs(&site.join("vendor")),
            "active packs must equal site/vendor/ dirs with MANIFEST.toml"
        );

        let mut c_min = c.clone();
        c_min
            .solutions
            .retain(|sol| sol.slug != "bashrs-strict-ci-gate");
        c_min.game_studio.slug.clear();
        c_min.terminals.clear();
        c_min.maps_atlas.atlas_route.clear();
        let min_packs = active_packs(&c_min, &BTreeMap::new());
        assert!(!min_packs.contains("apr_rt"));
        assert!(!min_packs.contains("bashrs"));
        assert!(!min_packs.contains("gamestudio"));
        assert!(!min_packs.contains("termsim"));
        assert!(!min_packs.contains("maps"));
        assert_eq!(pack_prefix("arcade-pack-01"), "arcade_pack_01");
        let manifest = render_active_bundles(&active);
        assert!(manifest.lines().count() == active.len());
        check_vendor_packs(&site, &active).expect("no orphan or missing packs");

        for pack in &active {
            let b = load_pack(&site, pack).expect("active pack loads");
            let prefix = pack_prefix(pack);
            assert_eq!(b.files.len(), 3);
            assert!(
                b.boot.starts_with(&format!("{pack}/{prefix}_boot.")) && b.boot.ends_with(".js")
            );
        }
    }

    #[test]
    fn rejects_empty_missing_and_orphan_vendor_packs() {
        let empty = BTreeSet::new();
        assert!(check_vendor_packs(Path::new("/nonexistent"), &empty).is_err());

        let tmp = std::env::temp_dir().join(format!("ipaiml-pack-chk-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("vendor/sim")).unwrap();
        fs::create_dir_all(tmp.join("vendor/orphan")).unwrap();

        let mut active = BTreeSet::new();
        active.insert("sim".to_string());
        assert!(check_vendor_packs(Path::new("/nonexistent"), &active).is_err());
        assert!(check_vendor_packs(&tmp, &active).is_err());

        fs::remove_dir_all(tmp.join("vendor/orphan")).unwrap();
        // Empty active pack directory (no MANIFEST.toml / bundle.tar.gz) fails
        assert!(check_vendor_packs(&tmp, &active).is_err());

        active.insert("missing-pack".to_string());
        assert!(check_vendor_packs(&tmp, &active).is_err());

        // Empty wasm file in tar.gz must fail loudly
        let vdir = tmp.join("vendor/sim");
        let tgz_path = vdir.join("bundle.tar.gz");
        let gz = flate2::write::GzEncoder::new(
            fs::File::create(&tgz_path).unwrap(),
            flate2::Compression::default(),
        );
        let mut ar = tar::Builder::new(gz);
        let mut append_bytes = |name: &str, data: &[u8]| {
            let mut h = tar::Header::new_gnu();
            h.set_size(data.len() as u64);
            h.set_mode(0o644);
            h.set_cksum();
            ar.append_data(&mut h, name, data).unwrap();
        };
        append_bytes("sim_web_bg.wasm", b"");
        append_bytes("sim_web.js", b"sim_web_bg.wasm");
        append_bytes("sim_boot.js", b"sim_web.js");
        ar.into_inner().unwrap().finish().unwrap();
        let rev = "145c97a3340632e8d98782e8d7fc9ea3e8b3220a";
        let sha_wasm = sha256_hex(b"");
        let sha_web = sha256_hex(b"sim_web_bg.wasm");
        let sha_boot = sha256_hex(b"sim_web.js");
        fs::write(
            vdir.join("MANIFEST.toml"),
            format!(
                "aprender_rev = \"{rev}\"\n[sha256]\n\"sim_web_bg.wasm\" = \"{sha_wasm}\"\n\"sim_web.js\" = \"{sha_web}\"\n\"sim_boot.js\" = \"{sha_boot}\"\n"
            ),
        )
        .unwrap();
        assert!(load_pack(&tmp, "sim").is_err());
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn rejects_invalid_apr_assets() {
        let tmp = std::env::temp_dir().join(format!("ipaiml-apr-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let adir = tmp.join("assets/apr");
        fs::create_dir_all(&adir).unwrap();

        assert!(load_apr_assets(&tmp).is_err());
        fs::write(adir.join("SHA256SUMS"), "\n").unwrap();
        assert!(load_apr_assets(&tmp).is_err());
        fs::write(adir.join("SHA256SUMS"), "malformed_line\n").unwrap();
        assert!(load_apr_assets(&tmp).is_err());
        fs::write(
            adir.join("SHA256SUMS"),
            format!("{} foo.bin\n", "0".repeat(64)),
        )
        .unwrap();
        assert!(load_apr_assets(&tmp).is_err());
        fs::write(
            adir.join("SHA256SUMS"),
            format!("{} foo.apr\n", "0".repeat(64)),
        )
        .unwrap();
        assert!(load_apr_assets(&tmp).is_err());
        fs::write(adir.join("foo.apr"), b"tampered").unwrap();
        assert!(load_apr_assets(&tmp).is_err());
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn rejects_bad_manifest_archive_and_rename_errors() {
        assert!(rename_once(b"zzz", "a", "b", "f").is_err());
        assert!(rename_once(&[0xff], "a", "b", "f").is_err());
        assert!(take(&mut BTreeMap::new(), "missing").is_err());

        let tmp = std::env::temp_dir().join(format!("ipaiml-vendor-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let vdir = tmp.join("vendor/sim");
        fs::create_dir_all(&vdir).unwrap();

        let sim_spec = Spec {
            dir: "sim",
            out_dir: "sim",
            prefix: "sim",
        };
        // Missing MANIFEST.toml
        assert!(load(&tmp, &sim_spec).is_err());

        // Malformed MANIFEST.toml
        fs::write(vdir.join("MANIFEST.toml"), "not valid toml ===").unwrap();
        assert!(load(&tmp, &sim_spec).is_err());

        let rev = "145c97a3340632e8d98782e8d7fc9ea3e8b3220a";
        let non_hex = "g".repeat(40);
        // Corrupt bundle.tar.gz
        fs::write(
            vdir.join("MANIFEST.toml"),
            format!("aprender_rev = \"{rev}\"\n[sha256]\n"),
        )
        .unwrap();
        fs::write(vdir.join("bundle.tar.gz"), b"not a gzip archive").unwrap();
        assert!(load(&tmp, &sim_spec).is_err());

        // Copy real archive for manifest verification error tests
        let real_tgz = Path::new(env!("CARGO_MANIFEST_DIR")).join("../vendor/sim/bundle.tar.gz");
        fs::copy(&real_tgz, vdir.join("bundle.tar.gz")).unwrap();

        // 40-char non-hex revision
        fs::write(
            vdir.join("MANIFEST.toml"),
            format!("aprender_rev = \"{non_hex}\"\n[sha256]\n"),
        )
        .unwrap();
        assert!(load(&tmp, &sim_spec).is_err());

        // File count mismatch
        fs::write(
            vdir.join("MANIFEST.toml"),
            format!("aprender_rev = \"{rev}\"\n[sha256]\n\"a\" = \"0\"\n"),
        )
        .unwrap();
        assert!(load(&tmp, &sim_spec).is_err());

        // SHA-256 mismatch
        fs::write(
            vdir.join("MANIFEST.toml"),
            format!(
                "aprender_rev = \"{rev}\"\n[sha256]\n\"sim_boot.js\" = \"0\"\n\"sim_web.js\" = \"0\"\n\"sim_web_bg.wasm\" = \"0\"\n"
            ),
        )
        .unwrap();
        assert!(load(&tmp, &sim_spec).is_err());

        // Missing listed file name
        fs::write(
            vdir.join("MANIFEST.toml"),
            format!(
                "aprender_rev = \"{rev}\"\n[sha256]\n\"x\" = \"0\"\n\"y\" = \"0\"\n\"z\" = \"0\"\n"
            ),
        )
        .unwrap();
        assert!(load(&tmp, &sim_spec).is_err());
        let _ = fs::remove_dir_all(&tmp);
    }
}

#[cfg(test)]
mod aprender_rev_len_tests {
    use super::*;

    fn manifest_with_rev(rev: String) -> Manifest {
        Manifest {
            aprender_rev: rev,
            sha256: BTreeMap::new(),
        }
    }

    #[test]
    fn aprender_rev_length_straddles_40() {
        let empty = BTreeMap::new();
        assert!(verify_manifest(&manifest_with_rev("a".repeat(39)), &empty).is_err());
        assert!(verify_manifest(&manifest_with_rev("a".repeat(40)), &empty).is_ok());
        assert!(verify_manifest(&manifest_with_rev("a".repeat(41)), &empty).is_err());
    }
}
