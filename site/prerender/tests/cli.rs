use std::path::Path;
use std::process::Command;

#[test]
fn cli_handles_build_queue_and_errors() {
    let site = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let pid = std::process::id();
    let out = std::env::temp_dir().join(format!("ipaiml-cli-pre-{pid}"));
    let qdir = std::env::temp_dir().join(format!("ipaiml-cli-queue-{pid}"));
    let bin = env!("CARGO_BIN_EXE_site-prerender");

    let ok = Command::new(bin).arg(&site).arg(&out).status().expect("ok");
    assert_eq!(ok.code(), Some(0));

    let q_ok = Command::new(bin)
        .args(["--queue"])
        .arg(&site)
        .arg(&qdir)
        .arg("2026-12-06")
        .status()
        .expect("queue ok");
    assert_eq!(q_ok.code(), Some(0));
    assert!(qdir.join("2026-12-06/claude-code.md").exists());

    let p_ok = Command::new(bin)
        .args(["--pick"])
        .arg(&site)
        .arg(&qdir)
        .arg("2026-12-06")
        .status()
        .expect("pick ok");
    assert_eq!(p_ok.code(), Some(0));

    let vdir = std::env::temp_dir().join(format!("ipaiml-cli-vexp-{pid}"));
    let v_ok = Command::new(bin)
        .args(["--export-verify"])
        .arg(&site)
        .arg(&vdir)
        .status()
        .expect("export ok");
    assert_eq!(v_ok.code(), Some(0));
    let _ = std::fs::remove_dir_all(&vdir);

    let bad_args = Command::new(bin).status().expect("bad args");
    assert_eq!(bad_args.code(), Some(1));

    let bad_site = Command::new(bin)
        .arg(out.join("missing"))
        .arg(&out)
        .status()
        .expect("bad site");
    assert_eq!(bad_site.code(), Some(1));

    let _ = std::fs::remove_dir_all(&out);
    let _ = std::fs::remove_dir_all(&qdir);
}
