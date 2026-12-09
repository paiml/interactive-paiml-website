use std::path::Path;
use std::process::{Command, Stdio};

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
const TIME: &str = "2026-12-09T10:11:12-05:00";

#[test]
fn cli_handles_build_queue_and_errors() {
    let site = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let pid = std::process::id();
    let out = std::env::temp_dir().join(format!("ipaiml-cli-pre-{pid}"));
    let qdir = std::env::temp_dir().join(format!("ipaiml-cli-queue-{pid}"));
    let bin = env!("CARGO_BIN_EXE_site-prerender");

    let build = |commit: Option<&str>, time: Option<&str>, site: &Path| {
        let mut cmd = Command::new(bin);
        cmd.arg(site).arg(&out).stderr(Stdio::null());
        cmd.env_remove("SITE_COMMIT").env_remove("SITE_COMMIT_TIME");
        if let Some(c) = commit {
            cmd.env("SITE_COMMIT", c);
        }
        if let Some(t) = time {
            cmd.env("SITE_COMMIT_TIME", t);
        }
        cmd.status().expect("runs").code()
    };

    // The real commit and committer time are inputs: the build never invents them.
    assert_eq!(build(Some(COMMIT), Some(TIME), &site), Some(0));
    let index = std::fs::read_to_string(out.join("api/v1/sim-index.json")).expect("index");
    assert!(index.contains(&format!("\"site_commit\": \"{COMMIT}\"")));
    assert!(index.contains(&format!("\"generated_at\": \"{TIME}\"")));
    let _ = std::fs::remove_dir_all(&out);
    assert_eq!(build(None, None, &site), Some(1), "absent stamp refused");
    assert_eq!(
        build(Some(COMMIT), None, &site),
        Some(1),
        "absent time refused"
    );
    assert_eq!(
        build(None, Some(TIME), &site),
        Some(1),
        "absent commit refused"
    );
    assert_eq!(
        build(Some("abc123"), Some(TIME), &site),
        Some(1),
        "short commit refused"
    );
    assert_eq!(
        build(Some(COMMIT), Some("yesterday"), &site),
        Some(1),
        "bad time refused"
    );
    assert!(
        !out.join("api/v1/sim-index.json").exists(),
        "no index written on refusal"
    );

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

    assert_eq!(
        build(Some(COMMIT), Some(TIME), &out.join("missing")),
        Some(1),
        "missing site refused with a valid stamp"
    );

    let _ = std::fs::remove_dir_all(&out);
    let _ = std::fs::remove_dir_all(&qdir);
}
