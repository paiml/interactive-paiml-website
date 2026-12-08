//! Emits `mp4_export_boot.js` — a tiny lazy ES module (~300 B gz) that attaches one
//! delegated click listener on `[data-mp4-export-trigger]` and dynamically imports
//! `mp4_export_web.js` ONLY on first click (0 bytes WASM on initial page load).

use mp4_export_web::{boot_js, DEFAULT_LOADER_FILENAME};

fn main() {
    let loader = std::env::args()
        .nth(1)
        .unwrap_or_else(|| DEFAULT_LOADER_FILENAME.to_string());
    match boot_js(&loader) {
        Ok(js) => print!("{js}"),
        Err(err) => {
            eprintln!("error: {err}");
            std::process::exit(1);
        }
    }
}
