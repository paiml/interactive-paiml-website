//! Emits the 2-line `finance_pack_08_boot.js` loader from Rust (zero hand-written JS).

use std::env;
use std::error::Error;
use std::fs;
use std::io::{self, Write};

const BOOT_JS: &str = "import init from \"./finance_pack_08_web.js\";\ninit();\n";

fn main() -> Result<(), Box<dyn Error>> {
    if let Some(out_path) = env::args().nth(1) {
        fs::write(out_path, BOOT_JS)?;
    } else {
        io::stdout().write_all(BOOT_JS.as_bytes())?;
    }
    Ok(())
}
