use std::process::Command;

#[test]
fn cli_binary_runs_and_reports_usage_errors() {
    let bin = env!("CARGO_BIN_EXE_interactive-paiml");
    let bad = Command::new(bin).output().expect("runs");
    assert!(!bad.status.success());

    let dir = std::env::temp_dir().join(format!("ipaiml-cli-bin-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("api/v1")).unwrap();
    let sha = "e".repeat(64);
    let cat = serde_json::json!({
        "schema_version": "1.0",
        "api_version": "v1",
        "origin": "https://interactive.paiml.com/",
        "generated_by": "site-prerender",
        "item_count": 1,
        "embed_capable_count": 1,
        "kinds": { "map": 1 },
        "items": [{
            "kind": "map",
            "id": "APR-MAP-001",
            "slug": "us-economic-atlas",
            "title": "U.S. Economic Atlas",
            "summary": "Atlas",
            "url": "https://interactive.paiml.com/maps/us-economic-atlas/",
            "poster_url": "https://interactive.paiml.com/posters/maps/us-economic-atlas.svg",
            "contract": "AlbersUsa",
            "receipt_sha256": sha,
            "embed_capable": true,
            "pack": "maps",
            "share_x_url": "https://x.com/",
            "share_linkedin_url": "https://linkedin.com/",
            "cta_links": {
                "aprender": "https://github.com/paiml/aprender",
                "newsletter": "https://noahgift.com/#newsletter",
                "courses": "https://noahgift.com/courses/",
                "noahgift": "https://noahgift.com/",
                "interactive": "https://interactive.paiml.com/",
                "paiml": "https://paiml.com/"
            }
        }]
    });
    let surf = serde_json::json!({
        "schema_version": "1.0",
        "api_version": "v1",
        "origin": "https://interactive.paiml.com/",
        "generated_by": "site-prerender",
        "surfaces": [
            {"id": "a", "transport": "t", "protocol": "p"},
            {"id": "b", "transport": "t", "protocol": "p"},
            {"id": "c", "transport": "t", "protocol": "p"},
            {"id": "d", "transport": "t", "protocol": "p"}
        ]
    });
    std::fs::write(dir.join("api/v1/catalog.json"), cat.to_string()).unwrap();
    std::fs::write(dir.join("api/v1/surfaces.json"), surf.to_string()).unwrap();

    let ok = Command::new(bin)
        .args(["audit", "offline", "--dir", &dir.to_string_lossy()])
        .output()
        .expect("runs");
    assert!(ok.status.success());
    let _ = std::fs::remove_dir_all(&dir);
}
