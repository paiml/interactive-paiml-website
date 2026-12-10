use site_prerender::stamp::BuildStamp;
use std::fs;
use std::path::Path;
use std::process::Command;

/// A planted redirect table reaches `site_gates::verify` (the public path) and is enforced.
#[test]
fn planted_redirect_table_is_enforced_through_verify() {
    let site = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let root = site
        .join("target")
        .join(format!("redirect-wiring-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let (fixture, out) = (root.join("site"), root.join("public"));
    fs::create_dir_all(&fixture).unwrap();
    for d in ["content", "vendor", "assets", "gates"] {
        assert!(Command::new("cp")
            .arg("-r")
            .arg(site.join(d))
            .arg(&fixture)
            .status()
            .unwrap()
            .success());
    }
    let table = fixture.join("content/redirects.toml");
    let stamp = BuildStamp::from_git(&fixture).expect("git stamp");
    let row = |to: &str| format!("[[redirect]]\nfrom = \"/old-asteroids/\"\nto = \"{to}\"\n");

    fs::write(&table, row("/games/asteroids/")).unwrap();
    site_prerender::build(&fixture, &out, &stamp).expect("build");
    assert!(site_gates::verify(&fixture, &out)
        .expect("verify")
        .is_empty());

    fs::write(&table, row("/games/nope/")).unwrap();
    let refused = site_gates::verify(&fixture, &out).map_or_else(
        |e| e.contains("redirects.toml"),
        |f| f.iter().any(|x| x.rule == "redirects"),
    );
    assert!(refused);
    let _ = fs::remove_dir_all(&root);
}
