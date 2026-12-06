use std::path::Path;
use std::process::Command;

#[test]
fn cli_runs_self_test_and_rejects_bad_flags() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let bin = env!("CARGO_BIN_EXE_game-e2e");

    let ok = Command::new(bin)
        .current_dir(&root)
        .arg("--self-test")
        .status()
        .expect("run self-test");
    assert_eq!(ok.code(), Some(0));

    let bad = Command::new(bin)
        .current_dir(&root)
        .arg("--unknown-flag")
        .status()
        .expect("run unknown");
    assert_eq!(bad.code(), Some(1));
}
