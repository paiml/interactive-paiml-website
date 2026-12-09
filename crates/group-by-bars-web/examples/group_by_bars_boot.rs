//! Emits `group_by_bars_boot.js` for the wasm-bindgen loader named by the first CLI argument.

use group_by_bars_web::{boot::boot_js, DEFAULT_LOADER_FILENAME};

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
