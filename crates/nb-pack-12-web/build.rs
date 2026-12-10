//! Build script: injects build-time `NB_PACK_GIT_SHA` (short git commit or crate version)
//! so `.apr-nb.json` exports never hardcode placeholder git SHAs.

use std::env;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-env-changed=NB_PACK_GIT_SHA");
    let sha = env::var("NB_PACK_GIT_SHA")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            Command::new("git")
                .args(["rev-parse", "--short=7", "HEAD"])
                .output()
                .ok()
                .filter(|o| o.status.success())
                .and_then(|o| String::from_utf8(o.stdout).ok())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string());
    println!("cargo:rustc-env=NB_PACK_GIT_SHA={sha}");
}
