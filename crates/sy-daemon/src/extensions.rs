//! MCP servers and agent plugins (spec 0027): validation, the methods, and
//! turning a project's enabled extensions into agent options at launch.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::{Map, Value, json};
use sy_core::app_store::Extension;
use sy_core::model::Project;
use sy_core::ports::StoreError;
use sy_core::tasks::Stores;
use sy_protocol::{
    Empty, ExtensionInfo, ExtensionListResult, ExtensionRef, ExtensionSaveParams, ProjectRef,
    RpcError,
};

use crate::api::{invalid, project_id, stores};
use crate::dispatch::{ok, params, store_error};
use crate::engine::Engine;

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// A map of strings or `{ "secret": "<name>" }` references.
fn check_values(value: Option<&Value>, what: &str) -> Result<(), String> {
    let Some(value) = value else { return Ok(()) };
    let Some(map) = value.as_object() else {
        return Err(format!("{what} must be an object"));
    };
    for (key, v) in map {
        let ok = v.is_string()
            || v.get("secret")
                .and_then(Value::as_str)
                .is_some_and(|s| !s.is_empty());
        if key.is_empty() || !ok {
            return Err(format!(
                "{what}.{key} must be text or {{ \"secret\": \"NAME\" }}"
            ));
        }
    }
    Ok(())
}

/// Check an extension's config (spec 0027, AC-2).
pub fn validate(kind: &str, config: &Value) -> Result<(), String> {
    match kind {
        "mcp_server" => match config
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("stdio")
        {
            "stdio" => {
                let command = config
                    .get("command")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                if command.trim().is_empty() {
                    return Err("a stdio MCP server needs a command".into());
                }
                if let Some(args) = config.get("args")
                    && !args
                        .as_array()
                        .is_some_and(|a| a.iter().all(Value::is_string))
                {
                    return Err("args must be a list of text".into());
                }
                check_values(config.get("env"), "env")
            }
            "http" | "sse" => {
                let url = config
                    .get("url")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                if !(url.starts_with("https://")
                    || url.starts_with("http://localhost")
                    || url.starts_with("http://127.0.0.1"))
                {
                    return Err("an http MCP server needs an https URL (or a localhost one)".into());
                }
                check_values(config.get("headers"), "headers")
            }
            other => Err(format!(
                "unknown MCP server type {other}; use stdio or http"
            )),
        },
        "plugin" => {
            let plugin = config
                .get("plugin")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if plugin.is_empty() || plugin.len() > 200 || plugin.chars().any(char::is_whitespace) {
                return Err("a plugin needs \"plugin\": \"name@marketplace\"".into());
            }
            Ok(())
        }
        other => Err(format!("unknown extension kind {other}")),
    }
}

fn resolve(
    values: Option<&Value>,
    vars: &BTreeMap<String, String>,
    server: &str,
) -> Result<Map<String, Value>, String> {
    let mut out = Map::new();
    if let Some(map) = values.and_then(Value::as_object) {
        for (key, v) in map {
            let text = match v {
                Value::String(s) => s.clone(),
                other => {
                    let name = other
                        .get("secret")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    vars.get(name)
                        .cloned()
                        .ok_or_else(|| format!("the MCP server {server} needs the project variable {name}; add it under Environment"))?
                }
            };
            out.insert(key.clone(), Value::String(text));
        }
    }
    Ok(out)
}

/// Add a project's enabled extensions to an agent's options (AC-4).
pub async fn apply(
    stores: &Stores,
    project: &Project,
    vars: &[(String, String)],
    options: &mut Value,
) -> Result<(), String> {
    let list = stores
        .app
        .list_extensions(&project.id)
        .await
        .map_err(|e| format!("could not read extensions: {e}"))?;
    if list.iter().all(|e| !e.enabled) {
        return Ok(());
    }
    let vars: BTreeMap<String, String> = vars.iter().cloned().collect();
    let mut servers = Map::new();
    let mut plugins = Vec::new();
    for ext in list.iter().filter(|e| e.enabled) {
        let config: Value = serde_json::from_str(&ext.config).unwrap_or(Value::Null);
        match ext.kind.as_str() {
            "mcp_server" => {
                let entry = match config
                    .get("type")
                    .and_then(Value::as_str)
                    .unwrap_or("stdio")
                {
                    "stdio" => json!({
                        "type": "stdio",
                        "command": config.get("command").cloned().unwrap_or(Value::Null),
                        "args": config.get("args").cloned().unwrap_or_else(|| json!([])),
                        "env": Value::Object(resolve(config.get("env"), &vars, &ext.name)?),
                    }),
                    kind => json!({
                        "type": kind,
                        "url": config.get("url").cloned().unwrap_or(Value::Null),
                        "headers": Value::Object(resolve(config.get("headers"), &vars, &ext.name)?),
                    }),
                };
                servers.insert(ext.name.clone(), entry);
            }
            "plugin" => {
                if let Some(p) = config.get("plugin").and_then(Value::as_str) {
                    plugins.push(Value::String(p.to_owned()));
                }
            }
            _ => {}
        }
    }
    if let Some(map) = options.as_object_mut() {
        if !servers.is_empty() {
            map.insert("mcp_servers".into(), Value::Object(servers));
        }
        if !plugins.is_empty() {
            map.insert("plugins".into(), Value::Array(plugins));
        }
    }
    Ok(())
}

fn dto(e: &Extension) -> ExtensionInfo {
    ExtensionInfo {
        id: e.id.clone(),
        project_id: sy_protocol::ProjectId(e.project_id.to_string()),
        kind: e.kind.clone(),
        name: e.name.clone(),
        config: serde_json::from_str(&e.config).unwrap_or(Value::Null),
        enabled: e.enabled,
    }
}

pub async fn list(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: ProjectRef = params(raw)?;
    let id = project_id(&p.project_id)?;
    let stores = stores(engine)?;
    let list = stores
        .app
        .list_extensions(&id)
        .await
        .map_err(|e| store_error(&e))?;
    ok(&ExtensionListResult {
        extensions: list.iter().map(dto).collect(),
    })
}

pub async fn save(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: ExtensionSaveParams = params(raw)?;
    if !valid_name(&p.name) {
        return Err(invalid("a name is letters, digits, _ and -, at most 64"));
    }
    validate(&p.kind, &p.config).map_err(invalid)?;
    if p.config.to_string().len() > 64 * 1024 {
        return Err(invalid("a config is at most 64 KiB"));
    }
    let project = project_id(&p.project_id)?;
    let stores = stores(engine)?;
    let saved = stores
        .app
        .save_extension(Extension {
            id: p
                .extension_id
                .filter(|id| id.starts_with("ext_"))
                .unwrap_or_default(),
            project_id: project,
            kind: p.kind,
            name: p.name.clone(),
            config: p.config.to_string(),
            enabled: p.enabled,
        })
        .await
        .map_err(|e| match e {
            StoreError::ProjectExists => invalid(format!(
                "this project already has an extension named {}",
                p.name
            )),
            other => store_error(&other),
        })?;
    ok(&dto(&saved))
}

pub async fn delete(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: ExtensionRef = params(raw)?;
    let stores = stores(engine)?;
    stores
        .app
        .delete_extension(&p.extension_id)
        .await
        .map_err(|e| store_error(&e))?;
    ok(&Empty {})
}
