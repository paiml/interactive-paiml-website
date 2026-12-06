use std::fs;
use std::process::Command;

#[test]
fn gen_apr_cli_generates_55_verified_blobs_and_handles_errors() {
    let bin = env!("CARGO_BIN_EXE_gen_apr");
    let pid = std::process::id();
    let out = std::env::temp_dir().join(format!("ipaiml-gen-apr-{pid}"));
    let _ = fs::remove_dir_all(&out);

    let ok = Command::new(bin).arg(&out).status().expect("run gen_apr");
    assert_eq!(ok.code(), Some(0));
    let sums = fs::read_to_string(out.join("SHA256SUMS")).expect("SHA256SUMS");
    assert_eq!(sums.lines().count(), 55);
    assert!(out.join("ols-regression.apr").exists());
    assert!(out.join("ngram-language-model.apr").exists());

    // Passing a regular file as output directory must return exit 1 cleanly.
    let bad_file = out.join("SHA256SUMS");
    let fail = Command::new(bin)
        .arg(&bad_file)
        .status()
        .expect("run bad gen_apr");
    assert_eq!(fail.code(), Some(1));

    // Default relative path (no args) works in a fresh temp working dir.
    let _ = fs::remove_dir_all(&out);
    fs::create_dir_all(&out).expect("mkdir");
    let default_ok = Command::new(bin)
        .current_dir(&out)
        .status()
        .expect("run default gen_apr");
    assert_eq!(default_ok.code(), Some(0));
    assert!(out.join("site/assets/apr/SHA256SUMS").exists());

    // Writing over an existing directory returns exit 1 cleanly.
    let err_out = std::env::temp_dir().join(format!("ipaiml-gen-apr-err-{pid}"));
    let _ = fs::remove_dir_all(&err_out);
    fs::create_dir_all(err_out.join("ols-regression.apr")).expect("dir block");
    let fail_write = Command::new(bin)
        .arg(&err_out)
        .status()
        .expect("run blocked gen_apr");
    assert_eq!(fail_write.code(), Some(1));

    let _ = fs::remove_dir_all(&out);
    let _ = fs::remove_dir_all(&err_out);
}
