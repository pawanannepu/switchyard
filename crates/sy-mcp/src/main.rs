//! `sy-mcp`: switchyard's MCP server (spec 0028).
//!
//! An agent's CLI starts it over stdio. It reads `SWITCHYARD_SIGNAL_SOCKET`
//! and `SWITCHYARD_SIGNAL_TOKEN` from the environment the agent passes on,
//! says hello to the engine as an `agent` client, and turns each MCP tool
//! call into one `agentctl.*` call carrying the token. It never logs: its
//! environment holds the token.

#![allow(
    clippy::disallowed_macros,
    reason = "stdout is this binary's protocol channel (spec 0005)"
)]

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use sy_client::{CallError, Connection};
use sy_protocol::{ClientKind, methods};

const PROTOCOL_VERSION: &str = "2025-06-18";

fn tools() -> Value {
    let id = json!({ "type": "string", "description": "A workspace id (wsp_…) from create_workspace or list_workspaces" });
    json!([
        {
            "name": "create_workspace",
            "description": "Start a new switchyard workspace: a fresh git worktree and branch of this project with an agent working on the prompt. Use it to hand a separate, well defined piece of work to another agent.",
            "inputSchema": { "type": "object", "properties": {
                "prompt": { "type": "string", "description": "What the new agent should do" },
                "title": { "type": "string", "description": "A short title" },
                "agent": { "type": "string", "description": "Agent id (claude, codex, gemini, opencode); yours when omitted" },
                "base_ref": { "type": "string", "description": "Branch or commit to start from; the project's base branch when omitted" }
            }, "required": ["prompt"] }
        },
        {
            "name": "list_workspaces",
            "description": "List the workspaces you created, with their status.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "workspace_status",
            "description": "One workspace's status, files changed and its agent's last message.",
            "inputSchema": { "type": "object", "properties": { "workspace_id": id }, "required": ["workspace_id"] }
        },
        {
            "name": "follow_up",
            "description": "Send a message to the agent of a workspace you created.",
            "inputSchema": { "type": "object", "properties": { "workspace_id": id, "text": { "type": "string" } }, "required": ["workspace_id", "text"] }
        },
        {
            "name": "close_workspace",
            "description": "Discard a workspace you created: stop its agent and remove its worktree and branch. Merging is left to the person.",
            "inputSchema": { "type": "object", "properties": { "workspace_id": id }, "required": ["workspace_id"] }
        }
    ])
}

fn text_result(text: String, is_error: bool) -> Value {
    json!({ "content": [{ "type": "text", "text": text }], "isError": is_error })
}

async fn engine(socket: &Path) -> Result<Connection, String> {
    let (conn, _notifications) = Connection::connect(socket)
        .await
        .map_err(|e| format!("switchyard isn't reachable: {e}"))?;
    conn.hello(ClientKind::Agent, env!("CARGO_PKG_VERSION"))
        .await
        .map_err(|e| format!("switchyard refused the connection: {e}"))?;
    Ok(conn)
}

async fn call_tool(conn: &Connection, token: &str, name: &str, args: &Value) -> Value {
    let arg = |k: &str| args.get(k).cloned().unwrap_or(Value::Null);
    let (method, params) = match name {
        "create_workspace" => (
            methods::AGENTCTL_CREATE,
            json!({ "token": token, "prompt": arg("prompt"), "title": arg("title"), "agent_id": arg("agent"), "base_ref": arg("base_ref") }),
        ),
        "list_workspaces" => (methods::AGENTCTL_LIST, json!({ "token": token })),
        "workspace_status" => (
            methods::AGENTCTL_STATUS,
            json!({ "token": token, "workspace_id": arg("workspace_id") }),
        ),
        "follow_up" => (
            methods::AGENTCTL_FOLLOW_UP,
            json!({ "token": token, "workspace_id": arg("workspace_id"), "text": arg("text") }),
        ),
        "close_workspace" => (
            methods::AGENTCTL_CLOSE,
            json!({ "token": token, "workspace_id": arg("workspace_id") }),
        ),
        other => return text_result(format!("unknown tool {other}"), true),
    };
    // Absent optional fields go as absent, not null.
    let params = match params {
        Value::Object(map) => {
            Value::Object(map.into_iter().filter(|(_, v)| !v.is_null()).collect())
        }
        other => other,
    };
    match conn.call_value(method, params).await {
        Ok(value) => text_result(
            serde_json::to_string_pretty(&value).unwrap_or_default(),
            false,
        ),
        Err(CallError::Rpc(err)) => text_result(err.message, true),
        Err(err) => text_result(format!("switchyard: {err}"), true),
    }
}

fn reply(out: &mut impl Write, id: &Value, result: Result<Value, (i64, String)>) {
    let message = match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err((code, message)) => {
            json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
        }
    };
    let _ = writeln!(out, "{message}");
    let _ = out.flush();
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let socket = std::env::var_os("SWITCHYARD_SIGNAL_SOCKET").map(PathBuf::from);
    let token = std::env::var("SWITCHYARD_SIGNAL_TOKEN").ok();
    let mut conn: Option<Connection> = None;
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let Ok(msg) = serde_json::from_str::<Value>(&line) else {
            reply(
                &mut stdout,
                &Value::Null,
                Err((-32700, "parse error".into())),
            );
            continue;
        };
        let Some(id) = msg.get("id").cloned() else {
            continue; // a notification, such as notifications/initialized
        };
        let method = msg
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let params = msg.get("params").cloned().unwrap_or(Value::Null);
        match method {
            "initialize" => {
                let version = params
                    .get("protocolVersion")
                    .and_then(Value::as_str)
                    .unwrap_or(PROTOCOL_VERSION);
                reply(
                    &mut stdout,
                    &id,
                    Ok(json!({
                        "protocolVersion": version,
                        "capabilities": { "tools": {} },
                        "serverInfo": { "name": "switchyard", "version": env!("CARGO_PKG_VERSION") },
                        "instructions": "Manage switchyard workspaces: hand separate tasks to other agents in their own worktrees, check on them, and close them."
                    })),
                );
            }
            "ping" => reply(&mut stdout, &id, Ok(json!({}))),
            "tools/list" => reply(&mut stdout, &id, Ok(json!({ "tools": tools() }))),
            "tools/call" => {
                let (Some(socket), Some(token)) = (&socket, &token) else {
                    reply(&mut stdout, &id, Ok(text_result("switchyard's environment is missing; this server only works inside a switchyard workspace".into(), true)));
                    continue;
                };
                if conn.as_ref().is_none_or(Connection::is_closed) {
                    match engine(socket).await {
                        Ok(c) => conn = Some(c),
                        Err(e) => {
                            reply(&mut stdout, &id, Ok(text_result(e, true)));
                            continue;
                        }
                    }
                }
                let name = params
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned();
                let args = params
                    .get("arguments")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                let result = match &conn {
                    Some(c) => call_tool(c, token, &name, &args).await,
                    None => text_result("switchyard isn't reachable".into(), true),
                };
                reply(&mut stdout, &id, Ok(result));
            }
            other => reply(
                &mut stdout,
                &id,
                Err((-32601, format!("no method {other}"))),
            ),
        }
    }
}
