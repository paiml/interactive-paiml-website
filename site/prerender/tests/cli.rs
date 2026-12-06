use std::path::Path;
use std::process::Command;

#[test]
fn cli_handles_exit_0_1_and_2() {
    let site = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let out = std::env::temp_dir().join(format!("ipaiml-cli-pre-{}", std::process::id()));
    let bin = env!("CARGO_BIN_EXE_site-prerender");

    let ok = Command::new(bin).arg(&site).arg(&out).status().expect("ok");
    assert_eq!(ok.code(), Some(0));

    let bad_args = Command::new(bin).status().expect("bad args");
    assert_eq!(bad_args.code(), Some(2));

    let bad_site = Command::new(bin)
        .arg(out.join("missing"))
        .arg(&out)
        .status()
        .expect("bad site");
    assert_eq!(bad_site.code(), Some(1));

    let _ = std::fs::remove_dir_all(&out);
}
