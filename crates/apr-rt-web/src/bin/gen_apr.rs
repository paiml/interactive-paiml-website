//! Deterministic generator for the 3 Model Zoo `.apr` (`APR1`) binary blobs + `SHA256SUMS`.

use std::env;
use std::error::Error;
use std::fs;
use std::path::PathBuf;

use apr_rt_web::format::ModelKind;
use apr_rt_web::models::{train, AprModel};
use apr_rt_web::sha256::{hex_encode, sha256};

fn main() -> Result<(), Box<dyn Error>> {
    let out_dir = env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("site/assets/apr"));

    fs::create_dir_all(&out_dir)?;

    let blobs = train::generate_all_blobs();
    let mut sums = String::new();

    for (name, bytes) in blobs {
        let hash = hex_encode(&sha256(&bytes));
        let slug = name.trim_end_matches(".apr");
        let kind = ModelKind::from_slug(slug)?;
        let _verified = AprModel::from_bytes(&bytes, Some(&hash), Some(kind))?;

        let path = out_dir.join(name);
        fs::write(&path, &bytes)?;
        sums.push_str(&format!("{hash}  {name}\n"));
        println!("{name}: {} bytes, sha256={hash}", bytes.len());
    }

    fs::write(out_dir.join("SHA256SUMS"), &sums)?;
    Ok(())
}
