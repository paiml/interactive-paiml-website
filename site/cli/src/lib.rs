//! Unified CLI library for `interactive-paiml` (catalog, embed-url, audit, serve, mcp).

pub mod mcp;
pub mod server;

use interactive_paiml_sdk::{
    audit_live_url, audit_offline_dir, build_embed_url, Catalog, CatalogFilter, EmbedOptions,
};
use std::io::{self, BufRead, Write};
use std::path::PathBuf;

fn usage() -> String {
    "usage: interactive-paiml <catalog list|catalog get|embed-url|audit offline|audit live|serve|mcp> [flags]"
        .into()
}

fn flag_value(args: &[String], name: &str) -> Result<Option<String>, String> {
    let mut i = 0;
    while i < args.len() {
        if args[i] == name {
            let val = args
                .get(i + 1)
                .ok_or_else(|| format!("missing value for {name}"))?;
            return Ok(Some(val.clone()));
        }
        i += 1;
    }
    Ok(None)
}

fn has_flag(args: &[String], name: &str) -> bool {
    args.iter().any(|a| a == name)
}

fn dir_from_flags(args: &[String]) -> Result<PathBuf, String> {
    Ok(PathBuf::from(
        flag_value(args, "--dir")?.unwrap_or_else(|| "site/public".into()),
    ))
}

fn write_line(out: &mut dyn Write, text: &str) -> Result<(), String> {
    writeln!(out, "{text}").map_err(|e| format!("write error: {e}"))
}

fn cmd_catalog_list(args: &[String], out: &mut dyn Write) -> Result<(), String> {
    let dir = dir_from_flags(args)?;
    let cat = Catalog::load_dir(&dir)?;
    let kind = flag_value(args, "--kind")?;
    let pack = flag_value(args, "--pack")?;
    let query = flag_value(args, "--query")?;
    let filter = CatalogFilter {
        kind: kind.as_deref(),
        pack: pack.as_deref(),
        embed_only: has_flag(args, "--embed-only"),
        query: query.as_deref(),
    };
    let items = cat.filter(&filter);
    let json = serde_json::to_string_pretty(&items).expect("items serialize");
    write_line(out, &json)
}

fn cmd_catalog_get(args: &[String], out: &mut dyn Write) -> Result<(), String> {
    let Some(slug) = args.first() else {
        return Err("usage: interactive-paiml catalog get <slug> [--dir DIR]".into());
    };
    let dir = dir_from_flags(&args[1..])?;
    let cat = Catalog::load_dir(&dir)?;
    let item = cat
        .get(slug)
        .ok_or_else(|| format!("unknown catalog slug '{slug}'"))?;
    let json = serde_json::to_string_pretty(item).expect("item serializes");
    write_line(out, &json)
}

fn cmd_embed_url(args: &[String], out: &mut dyn Write) -> Result<(), String> {
    let Some(slug) = args.first() else {
        return Err(
            "usage: interactive-paiml embed-url <slug> [--dir DIR] [--preset P] [--seed N] [--autoplay]"
                .into(),
        );
    };
    let rest = &args[1..];
    let dir = dir_from_flags(rest)?;
    let cat = Catalog::load_dir(&dir)?;
    let item = cat
        .get(slug)
        .ok_or_else(|| format!("unknown catalog slug '{slug}'"))?;
    let seed = flag_value(rest, "--seed")?
        .map(|s| {
            s.parse::<u64>()
                .map_err(|_| format!("invalid --seed value '{s}'"))
        })
        .transpose()?;
    let opts = EmbedOptions {
        embed: !has_flag(rest, "--no-embed"),
        preset: flag_value(rest, "--preset")?,
        seed,
        autoplay: has_flag(rest, "--autoplay"),
    };
    let url = build_embed_url(item, &opts)?;
    write_line(out, &url)
}

fn cmd_audit(args: &[String], out: &mut dyn Write) -> Result<(), String> {
    let report = match args.first().map(String::as_str) {
        Some("offline") => {
            let dir = dir_from_flags(&args[1..])?;
            audit_offline_dir(&dir)?
        }
        Some("live") => {
            let Some(url) = args.get(1) else {
                return Err("usage: interactive-paiml audit live <http://host:port>".into());
            };
            audit_live_url(url)?
        }
        _ => return Err("usage: interactive-paiml audit <offline [--dir DIR] | live URL>".into()),
    };
    let json = serde_json::to_string_pretty(&report).expect("report serializes");
    write_line(out, &json)?;
    if report.ok {
        Ok(())
    } else {
        Err(format!("audit failed ({} findings)", report.findings.len()))
    }
}

fn cmd_serve(args: &[String], writer: &mut dyn Write) -> Result<(), String> {
    let dir = dir_from_flags(args)?;
    let bind = flag_value(args, "--bind")?.unwrap_or_else(|| "127.0.0.1:8080".into());
    let max_requests = flag_value(args, "--max-requests")?
        .map(|s| {
            s.parse::<usize>()
                .map_err(|_| format!("invalid --max-requests '{s}'"))
        })
        .transpose()?;
    server::serve_dir_with_writer(&dir, &bind, max_requests, writer)
}

fn cmd_catalog(args: &[String], writer: &mut dyn Write) -> Result<(), String> {
    match args.first().map(String::as_str) {
        Some("list") => cmd_catalog_list(&args[1..], writer),
        Some("get") => cmd_catalog_get(&args[1..], writer),
        _ => Err("usage: interactive-paiml catalog <list|get> [flags]".into()),
    }
}

fn cmd_transport(
    cmd: &str,
    rest: &[String],
    reader: &mut dyn BufRead,
    writer: &mut dyn Write,
) -> Result<(), String> {
    match cmd {
        "serve" => cmd_serve(rest, writer),
        "mcp" => mcp::run_stdio(&dir_from_flags(rest)?, reader, writer),
        _ => Err(usage()),
    }
}

/// Dispatch CLI arguments with injectable stdio streams.
pub fn run_with_io(
    args: &[String],
    reader: &mut dyn BufRead,
    writer: &mut dyn Write,
) -> Result<(), String> {
    let Some((cmd, rest)) = args.split_first() else {
        return Err(usage());
    };
    match cmd.as_str() {
        "catalog" => cmd_catalog(rest, writer),
        "embed-url" => cmd_embed_url(rest, writer),
        "audit" => cmd_audit(rest, writer),
        other => cmd_transport(other, rest, reader, writer),
    }
}

/// Dispatch CLI arguments against process stdin/stdout.
pub fn run(args: &[String]) -> Result<(), String> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = stdin.lock();
    let mut writer = stdout.lock();
    run_with_io(args, &mut reader, &mut writer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;
    use std::io::Cursor;
    use std::path::Path;
    use std::sync::mpsc;
    use std::thread;

    fn sv(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_string()).collect()
    }

    fn make_site(dir: &Path) {
        fs::create_dir_all(dir.join("api/v1")).unwrap();
        let sha = "d".repeat(64);
        let cat = json!({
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
        let surf = json!({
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
        fs::write(dir.join("api/v1/catalog.json"), cat.to_string()).unwrap();
        fs::write(dir.join("api/v1/surfaces.json"), surf.to_string()).unwrap();
    }

    #[test]
    fn cli_dispatches_all_commands_and_error_paths() {
        let dir = std::env::temp_dir().join(format!("ipaiml-cli-lib-{}", std::process::id()));
        make_site(&dir);
        let d = dir.to_string_lossy().to_string();

        let run_cap = |args: &[&str], input: &str| -> Result<String, String> {
            let mut r = Cursor::new(input);
            let mut w = Vec::new();
            run_with_io(&sv(args), &mut r, &mut w)?;
            Ok(String::from_utf8(w).unwrap())
        };

        let listed = run_cap(
            &[
                "catalog",
                "list",
                "--dir",
                &d,
                "--kind",
                "map",
                "--embed-only",
            ],
            "",
        )
        .unwrap();
        assert!(listed.contains("us-economic-atlas"));

        let got = run_cap(&["catalog", "get", "us-economic-atlas", "--dir", &d], "").unwrap();
        assert!(got.contains("APR-MAP-001"));

        let embedded = run_cap(
            &[
                "embed-url",
                "us-economic-atlas",
                "--dir",
                &d,
                "--preset",
                "0",
                "--seed",
                "42",
                "--autoplay",
            ],
            "",
        )
        .unwrap();
        assert!(embedded.contains("embed=1&preset=0&seed=42&autoplay=1"));
        let embedded_plain = run_cap(&["embed-url", "us-economic-atlas", "--dir", &d], "").unwrap();
        assert!(embedded_plain.contains("embed=1"));

        let audited = run_cap(&["audit", "offline", "--dir", &d], "").unwrap();
        assert!(audited.contains("\"ok\": true"));

        let mcp_out = run_cap(
            &["mcp", "--dir", &d],
            r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#,
        )
        .unwrap();
        assert!(mcp_out.contains("\"id\":1"));

        // Serve + live audit via CLI dispatcher (synchronized on bound address, zero sleep).
        struct ReadyWriter(mpsc::Sender<String>);
        impl Write for ReadyWriter {
            fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
                let _ = self.0.send(String::from_utf8_lossy(buf).into_owned());
                Ok(buf.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let (tx, rx) = mpsc::channel();
        let d_bg = d.clone();
        let handle = thread::spawn(move || {
            let mut r = Cursor::new("");
            let mut w = ReadyWriter(tx);
            run_with_io(
                &sv(&[
                    "serve",
                    "--dir",
                    &d_bg,
                    "--bind",
                    "127.0.0.1:0",
                    "--max-requests",
                    "2",
                ]),
                &mut r,
                &mut w,
            )
            .unwrap();
        });
        let banner = rx.recv().unwrap();
        let url = banner
            .trim()
            .strip_prefix("listening on ")
            .unwrap()
            .to_string();
        let live_out = run_cap(&["audit", "live", &url], "").unwrap();
        assert!(live_out.contains("\"ok\": true"));
        handle.join().unwrap();

        struct FailWrite;
        impl Write for FailWrite {
            fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
                Err(io::Error::other("io"))
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        assert!(write_line(&mut FailWrite, "x").is_err());
        assert!(
            server::serve_dir_with_writer(&dir, "127.0.0.1:0", Some(1), &mut FailWrite).is_err()
        );
        let _ = FailWrite.flush();
        assert_eq!(dir_from_flags(&[]).unwrap(), PathBuf::from("site/public"));

        // Error branches.
        assert!(run_cap(&[], "").is_err());
        assert!(run_cap(&["unknown-cmd"], "").is_err());
        assert!(run_cap(&["catalog"], "").is_err());
        assert!(run_cap(&["catalog", "get"], "").is_err());
        assert!(run_cap(&["catalog", "get", "nope", "--dir", &d], "").is_err());
        assert!(run_cap(&["catalog", "list", "--dir"], "").is_err());
        assert!(run_cap(&["embed-url"], "").is_err());
        assert!(run_cap(&["embed-url", "nope", "--dir", &d], "").is_err());
        assert!(run_cap(
            &[
                "embed-url",
                "us-economic-atlas",
                "--dir",
                &d,
                "--seed",
                "bad"
            ],
            ""
        )
        .is_err());
        assert!(run_cap(&["audit"], "").is_err());
        assert!(run_cap(&["audit", "live"], "").is_err());
        assert!(run_cap(&["serve", "--dir", &d, "--max-requests", "bad"], "").is_err());

        // Failing offline audit branch.
        fs::write(dir.join("api/v1/surfaces.json"), "{bad").unwrap();
        assert!(run_cap(&["audit", "offline", "--dir", &d], "").is_err());

        let _ = fs::remove_dir_all(&dir);
    }
}
