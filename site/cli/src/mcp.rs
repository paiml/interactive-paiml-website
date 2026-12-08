//! Zero-dependency stdio JSON-RPC 2.0 MCP server (`PROTOCOL_VERSION = "2024-11-05"`).

use interactive_paiml_sdk::{
    audit_offline_dir, build_embed_url, Catalog, CatalogFilter, EmbedOptions,
};
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::Path;

pub const PROTOCOL_VERSION: &str = "2024-11-05";

fn ok_response(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn err_response(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn tool_text(payload: &Value, is_error: bool) -> Value {
    let text = serde_json::to_string_pretty(payload).expect("json serializes");
    json!({
        "content": [{ "type": "text", "text": text }],
        "isError": is_error,
    })
}

fn tools_schema() -> Value {
    json!({
        "tools": [
            {
                "name": "catalog_list",
                "description": "List interactive.paiml.com catalog items with optional kind, pack, embed_only, and query filters.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "kind": { "type": "string" },
                        "pack": { "type": "string" },
                        "embed_only": { "type": "boolean" },
                        "query": { "type": "string" }
                    }
                }
            },
            {
                "name": "catalog_get",
                "description": "Fetch a single catalog item by exact slug.",
                "inputSchema": {
                    "type": "object",
                    "properties": { "slug": { "type": "string" } },
                    "required": ["slug"]
                }
            },
            {
                "name": "embed_url",
                "description": "Build a deterministic embed URL for an embed-capable catalog item.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "slug": { "type": "string" },
                        "preset": { "type": "string" },
                        "seed": { "type": "integer" },
                        "autoplay": { "type": "boolean" }
                    },
                    "required": ["slug"]
                }
            },
            {
                "name": "audit_site",
                "description": "Audit the built site api/v1/catalog.json and api/v1/surfaces.json manifests.",
                "inputSchema": { "type": "object", "properties": {} }
            }
        ]
    })
}

fn call_catalog_list(public_dir: &Path, args: &Value) -> Result<Value, String> {
    let cat = Catalog::load_dir(public_dir)?;
    let filter = CatalogFilter {
        kind: args.get("kind").and_then(Value::as_str),
        pack: args.get("pack").and_then(Value::as_str),
        embed_only: args
            .get("embed_only")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        query: args.get("query").and_then(Value::as_str),
    };
    let items = cat.filter(&filter);
    Ok(json!({ "count": items.len(), "items": items }))
}

fn require_slug(args: &Value) -> Result<&str, String> {
    args.get("slug")
        .and_then(Value::as_str)
        .ok_or_else(|| "missing required argument 'slug'".to_string())
}

fn call_catalog_get(public_dir: &Path, args: &Value) -> Result<Value, String> {
    let slug = require_slug(args)?;
    let cat = Catalog::load_dir(public_dir)?;
    let item = cat
        .get(slug)
        .ok_or_else(|| format!("unknown catalog slug '{slug}'"))?;
    Ok(serde_json::to_value(item).expect("item serializes"))
}

fn call_embed_url(public_dir: &Path, args: &Value) -> Result<Value, String> {
    let slug = require_slug(args)?;
    let cat = Catalog::load_dir(public_dir)?;
    let item = cat
        .get(slug)
        .ok_or_else(|| format!("unknown catalog slug '{slug}'"))?;
    let seed = args
        .get("seed")
        .map(|v| {
            v.as_u64()
                .ok_or("argument 'seed' must be an unsigned integer")
        })
        .transpose()?;
    let opts = EmbedOptions {
        embed: true,
        preset: args
            .get("preset")
            .and_then(Value::as_str)
            .map(str::to_string),
        seed,
        autoplay: args
            .get("autoplay")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    };
    let url = build_embed_url(item, &opts)?;
    Ok(json!({ "slug": slug, "url": url }))
}

fn call_audit_site(public_dir: &Path) -> Result<Value, String> {
    let report = audit_offline_dir(public_dir)?;
    Ok(serde_json::to_value(report).expect("report serializes"))
}

fn invoke_tool(public_dir: &Path, name: &str, args: &Value) -> Result<Value, String> {
    match name {
        "catalog_list" => call_catalog_list(public_dir, args),
        "catalog_get" => call_catalog_get(public_dir, args),
        "embed_url" => call_embed_url(public_dir, args),
        "audit_site" => call_audit_site(public_dir),
        _ => Err(format!("unknown tool '{name}'")),
    }
}

fn dispatch_tool(public_dir: &Path, params: &Value) -> Value {
    let name = params.get("name").and_then(Value::as_str).unwrap_or("");
    let empty = json!({});
    let args = params.get("arguments").unwrap_or(&empty);
    match invoke_tool(public_dir, name, args) {
        Ok(val) => tool_text(&val, false),
        Err(msg) => tool_text(&json!({ "error": msg }), true),
    }
}

fn init_result() -> Value {
    json!({
        "protocolVersion": PROTOCOL_VERSION,
        "capabilities": { "tools": {} },
        "serverInfo": {
            "name": "interactive-paiml",
            "version": env!("CARGO_PKG_VERSION"),
        }
    })
}

fn dispatch_method(public_dir: &Path, id: Value, method: &str, req: &Value) -> Value {
    match method {
        "initialize" => ok_response(id, init_result()),
        "ping" => ok_response(id, json!({})),
        "tools/list" => ok_response(id, tools_schema()),
        "tools/call" => {
            let empty = json!({});
            let params = req.get("params").unwrap_or(&empty);
            ok_response(id, dispatch_tool(public_dir, params))
        }
        _ => err_response(id, -32601, &format!("method not found: {method}")),
    }
}

/// Handle a single JSON-RPC 2.0 request line; returns `None` for notifications.
pub fn handle_line(public_dir: &Path, line: &str) -> Option<Value> {
    let req: Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(e) => {
            return Some(err_response(
                Value::Null,
                -32700,
                &format!("parse error: {e}"),
            ))
        }
    };
    let method = req.get("method").and_then(Value::as_str).unwrap_or("");
    let id = req.get("id").cloned()?;
    Some(dispatch_method(public_dir, id, method, &req))
}

fn mcp_io_err(e: std::io::Error) -> String {
    format!("mcp io error: {e}")
}

/// Run the stdio JSON-RPC 2.0 MCP loop until EOF.
pub fn run_stdio(
    public_dir: &Path,
    reader: &mut dyn BufRead,
    writer: &mut dyn Write,
) -> Result<(), String> {
    for line_res in reader.lines() {
        let line = line_res.map_err(mcp_io_err)?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(resp) = handle_line(public_dir, trimmed) {
            let encoded = serde_json::to_string(&resp).expect("response serializes");
            writeln!(writer, "{encoded}").map_err(mcp_io_err)?;
            writer.flush().map_err(mcp_io_err)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn mcp_handles_initialize_tools_and_errors() {
        let dir = std::env::temp_dir().join(format!("ipaiml-mcp-test-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("api/v1")).unwrap();
        let sha = "b".repeat(64);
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
        std::fs::write(dir.join("api/v1/catalog.json"), cat.to_string()).unwrap();
        std::fs::write(dir.join("api/v1/surfaces.json"), surf.to_string()).unwrap();

        let input = [
            "",
            "{bad-json",
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
            r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#,
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/list"}"#,
            r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"catalog_list","arguments":{"kind":"map"}}}"#,
            r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"catalog_get","arguments":{"slug":"us-economic-atlas"}}}"#,
            r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"embed_url","arguments":{"slug":"us-economic-atlas","seed":7,"autoplay":true}}}"#,
            r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"audit_site","arguments":{}}}"#,
            r#"{"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"catalog_get","arguments":{}}}"#,
            r#"{"jsonrpc":"2.0","id":80,"method":"tools/call","params":{"name":"catalog_get","arguments":{"slug":"nope"}}}"#,
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"embed_url","arguments":{"slug":"nope"}}}"#,
            r#"{"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"nope","arguments":{}}}"#,
            r#"{"jsonrpc":"2.0","id":11,"method":"unknown/method"}"#,
            r#"{"jsonrpc":"2.0","id":12,"method":"tools/call","params":{"name":"embed_url","arguments":{"slug":"us-economic-atlas","seed":"7"}}}"#,
        ]
        .join("\n");

        let mut out = Vec::new();
        let mut cursor = Cursor::new(input);
        run_stdio(&dir, &mut cursor, &mut out).unwrap();
        let text = String::from_utf8(out).unwrap();
        let lines: Vec<Value> = text
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(lines.len(), 14);
        assert_eq!(lines[13]["result"]["isError"], true);
        assert_eq!(lines[0]["error"]["code"], -32700);
        assert_eq!(lines[1]["result"]["protocolVersion"], PROTOCOL_VERSION);
        assert_eq!(lines[3]["result"]["tools"].as_array().unwrap().len(), 4);
        assert_eq!(lines[4]["result"]["isError"], false);
        assert_eq!(lines[5]["result"]["isError"], false);
        assert_eq!(lines[6]["result"]["isError"], false);
        assert_eq!(lines[7]["result"]["isError"], false);
        assert_eq!(lines[8]["result"]["isError"], true);
        assert_eq!(lines[9]["result"]["isError"], true);
        assert_eq!(lines[10]["result"]["isError"], true);
        assert_eq!(lines[11]["result"]["isError"], true);
        assert_eq!(lines[12]["error"]["code"], -32601);
        assert!(mcp_io_err(std::io::Error::other("io")).contains("io"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
