use std::path::Path;
use std::process::Command;

#[test]
fn cli_covers_exit_0_1_and_2() {
    let site = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let out = std::env::temp_dir().join(format!("ipaiml-cli-gate-{}", std::process::id()));
    let stamp = site_prerender::stamp::BuildStamp::from_git(&site).expect("git stamp");
    site_prerender::build(&site, &out, &stamp).expect("build");
    let bin = env!("CARGO_BIN_EXE_site-gates");

    let ok = Command::new(bin).arg(&site).arg(&out).status().expect("ok");
    assert_eq!(ok.code(), Some(0));

    let bad_args = Command::new(bin).status().expect("bad args");
    assert_eq!(bad_args.code(), Some(2));

    let nt = out.join("site.nt");
    let emit = Command::new(bin)
        .arg("--emit-nt")
        .arg(&nt)
        .arg(&site)
        .arg(&out)
        .status()
        .expect("emit nt");
    assert!(emit.success());
    assert!(nt.is_file());

    std::fs::write(out.join("sitemap.xml"), "<urlset/>").unwrap();
    let refused = Command::new(bin)
        .arg(&site)
        .arg(&out)
        .status()
        .expect("refused");
    assert_eq!(refused.code(), Some(1));

    let _ = std::fs::remove_dir_all(&out);
}
