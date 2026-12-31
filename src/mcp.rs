use std::io::{self, BufRead, Write};
use std::path::Path;

use serde_json::{json, Value};

#[path = "mcp_writes.rs"]
mod writes;

use crate::query;
use crate::remind;
use crate::store;

pub fn serve(root: &Path) -> Result<(), String> {
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    let mut reader = stdin.lock();
    loop {
        let Some(message) = read_message(&mut reader)? else {
            break;
        };
        if let Some(response) = handle(root, &message)? {
            write_message(&mut stdout, &response)?;
        }
    }
    Ok(())
}

fn handle(root: &Path, message: &Value) -> Result<Option<Value>, String> {
    let method = message.get("method").and_then(Value::as_str).unwrap_or("");
    let id = message.get("id").cloned();
    if method.starts_with("notifications/") || id.is_none() {
        return Ok(None);
    }
    let id = id.unwrap();
    let result = match method {
        "initialize" => json!({
            "protocolVersion": match message.pointer("/params/protocolVersion").and_then(Value::as_str) {
                Some(v @ ("2024-11-05" | "2025-03-26" | "2025-06-18" | "2025-11-25")) => v,
                _ => "2025-11-25"
            },
            "instructions": "Before each task use wiki_map, wiki_search and wiki_read for relevant pages. Never copy wiki into persistent memory. Ask the owner before changing pages or syncing Git. Pass confirmed=true only after explicit approval of the action. Never publish without separate push approval.",
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "wiki", "version": "0.1.0" }
        }),
        "ping" => json!({}),
        "tools/list" => json!({ "tools": tool_list() }),
        "tools/call" => call_tool(root, message.get("params").unwrap_or(&json!({})))
            .unwrap_or_else(
                |err| json!({"isError": true, "content": [{"type":"text", "text":err}]}),
            ),
        _ => {
            return Ok(Some(json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32601, "message": format!("Unknown method {method}") }
            })));
        }
    };
    Ok(Some(json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result
    })))
}

fn tool_list() -> Vec<Value> {
    let mut tools = vec![
        tool("wiki_map", "Print the wiki index tree.", json!({})),
        tool(
            "wiki_search",
            "Search wiki pages by words.",
            json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string" },
                    "section": { "type": "string" },
                    "limit": { "type": "integer" }
                },
                "required": ["query"]
            }),
        ),
        tool(
            "wiki_read",
            "Read one wiki page or a line range.",
            json!({
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "with_revision": { "type": "boolean", "description": "Return JSON with revision and content for editing a complete page." },
                    "from": { "type": "integer" },
                    "lines": { "type": "integer" }
                },
                "required": ["name"]
            }),
        ),
        tool(
            "wiki_related",
            "Show pages linked to one page.",
            json!({
                "type": "object",
                "properties": { "name": { "type": "string" } },
                "required": ["name"]
            }),
        ),
        tool(
            "wiki_remind",
            "Read or tick the wiki reopen counter.",
            json!({
                "type": "object",
                "properties": {
                    "tick": { "type": "boolean" },
                    "reset": { "type": "boolean" }
                }
            }),
        ),
    ];
    tools.extend(writes::tools());
    tools
}

fn tool(name: &str, description: &str, schema: Value) -> Value {
    let input_schema = if schema.as_object().map(|obj| obj.is_empty()).unwrap_or(true) {
        json!({ "type": "object", "properties": {} })
    } else {
        schema
    };
    json!({
        "name": name,
        "description": description,
        "inputSchema": input_schema
    })
}

fn call_tool(root: &Path, params: &Value) -> Result<Value, String> {
    let name = params.get("name").and_then(Value::as_str).unwrap_or("");
    let args = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));
    let text = match name {
        "wiki_map" => query::map(root)?,
        "wiki_search" => {
            let query = args.get("query").and_then(Value::as_str).unwrap_or("");
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(10) as usize;
            let section = args.get("section").and_then(Value::as_str);
            let hits = query::search(root, query, limit, section)?;
            if hits.is_empty() {
                "No matches found.".to_string()
            } else {
                hits.iter()
                    .enumerate()
                    .map(|(i, hit)| {
                        let mut line = format!(
                            "{}. {:.3}  {}  [{}]\n   {}",
                            i + 1,
                            hit.score,
                            hit.path,
                            hit.section,
                            hit.snippet
                        );
                        if !hit.related.is_empty() {
                            line.push_str(&format!("\n   related: {}", hit.related.join(", ")));
                        }
                        line
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            }
        }
        "wiki_read" => {
            let page = args.get("name").and_then(Value::as_str).unwrap_or("");
            writes::check_read(page)?;
            let from = args.get("from").and_then(Value::as_u64).map(|n| n as usize);
            let lines = args
                .get("lines")
                .and_then(Value::as_u64)
                .map(|n| n as usize);
            let content = query::read_slice(root, page, from, lines)?;
            if args["with_revision"] == true {
                if from.is_some() || lines.is_some() {
                    return Err("Read the entire page for a revision.".into());
                }
                json!({"revision": writes::revision(&content), "content": content}).to_string()
            } else {
                content
            }
        }
        "wiki_related" => {
            let page = args.get("name").and_then(Value::as_str).unwrap_or("");
            writes::check_read(page)?;
            let related = query::related(root, page)?;
            format!(
                "{}  [{}]\noutgoing: {}\nincoming: {}",
                related.page,
                related.section,
                join_or_dash(&related.outgoing),
                join_or_dash(&related.incoming)
            )
        }
        "wiki_remind" => {
            if args.get("reset").and_then(Value::as_bool).unwrap_or(false) {
                remind::reset(root)?
            } else if args.get("tick").and_then(Value::as_bool).unwrap_or(false) {
                remind::tick(root)?
            } else {
                remind::status(root)?
            }
        }
        op if writes::supports(op) => writes::run(root, op, &args)?,
        other => {
            return Ok(json!({
                "content": [{ "type": "text", "text": format!("Unknown tool {other}") }],
                "isError": true
            }));
        }
    };
    Ok(json!({
        "content": [{ "type": "text", "text": text }]
    }))
}

fn join_or_dash(items: &[String]) -> String {
    if items.is_empty() {
        "-".to_string()
    } else {
        items.join(", ")
    }
}

fn read_message(reader: &mut impl BufRead) -> Result<Option<Value>, String> {
    let mut content_length = None;
    loop {
        let mut line = String::new();
        let read = reader.read_line(&mut line).map_err(|err| err.to_string())?;
        if read == 0 {
            return Ok(None);
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some(value) = trimmed.strip_prefix("Content-Length:") {
            content_length = Some(
                value
                    .trim()
                    .parse::<usize>()
                    .map_err(|err| format!("Bad Content-Length: {err}"))?,
            );
        } else if trimmed.starts_with('{') {
            return serde_json::from_str(trimmed)
                .map(Some)
                .map_err(|err| err.to_string());
        }
    }
    let Some(len) = content_length else {
        return Ok(None);
    };
    let mut buf = vec![0; len];
    reader.read_exact(&mut buf).map_err(|err| err.to_string())?;
    let value = serde_json::from_slice(&buf).map_err(|err| err.to_string())?;
    Ok(Some(value))
}

fn write_message(stdout: &mut impl Write, value: &Value) -> Result<(), String> {
    let body = serde_json::to_vec(value).map_err(|err| err.to_string())?;
    stdout.write_all(&body).map_err(|err| err.to_string())?;
    stdout.write_all(b"\n").map_err(|err| err.to_string())?;
    stdout.flush().map_err(|err| err.to_string())
}

pub fn find_root(explicit: Option<&Path>) -> Result<std::path::PathBuf, String> {
    store::find_root(explicit)
}

#[test]
fn stdio_single_line() {
    let mut buf = Vec::new();
    let msg = json!({"text":"one\ntwo"});
    write_message(&mut buf, &msg).unwrap();
    assert_eq!(buf, format!("{}\n", msg).as_bytes());
}
