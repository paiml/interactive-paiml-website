use std::{env, fs, io, io::Write};

const BOOT_JS: &str = "import init from \"./nb_pack_22_web.js\";\ninit();\n";

fn main() -> io::Result<()> {
    if let Some(out_path) = env::args().nth(1) {
        fs::write(out_path, BOOT_JS)?;
    } else {
        io::stdout().write_all(BOOT_JS.as_bytes())?;
    }
    Ok(())
}
