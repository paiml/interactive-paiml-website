//! Emits `cloud_boot.js`, the loader of the wasm-bindgen module.

fn main() {
    print!("{}", cloud_web::BOOT_JS);
}
