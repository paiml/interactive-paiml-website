//! Writes the generated boot module: `cargo run --bin emit-boot > ../pkg/boot.js`.
fn main() {
    print!("{}", replay_picker_web::BOOT_JS);
}
