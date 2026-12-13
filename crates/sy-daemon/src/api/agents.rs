//! Generic CLI agents (spec 0015): add, update, remove, read a config.

use std::sync::Arc;

use serde_json::Value;
use sy_adapter_generic::{GenericAdapter, GenericConfig};
use sy_protocol::{
    AgentAddParams, AgentConfigResult, AgentModel, AgentModelsParams, AgentModelsResult, AgentRef,
    AgentUpdateParams, Empty, ErrorCode, RpcError,
};

use super::{invalid, project_id, stores};
use crate::dispatch::{ok, params, store_error};
use crate::engine::Engine;
use crate::envvars::EnvSource;
use crate::launch::EnvTarget;

fn not_found(id: &str) -> RpcError {
    RpcError::new(ErrorCode::AgentNotFound, format!("no generic agent {id}"))
}

fn generic_id(id: &str) -> Result<(), RpcError> {
    if id.starts_with("gen_")
        && id.len() <= 64
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        Ok(())
    } else {
        Err(not_found(id))
    }
}

fn register(engine: &Engine, id: String, config: GenericConfig) {
    engine
        .agents
        .adapters()
        .upsert(Arc::new(GenericAdapter::new(id, config)));
    engine.detector.spawn();
}

/// Register every stored generic agent (at engine start).
pub async fn load(engine: &Arc<Engine>) {
    let Some(stores) = engine.stores() else {
        return;
    };
    match stores.app.list_generic_agents().await {
        Ok(rows) => {
            for (id, text) in rows {
                match serde_json::from_str::<Value>(&text)
                    .map_err(|e| e.to_string())
                    .and_then(|v| GenericConfig::parse(&v))
                {
                    Ok(config) => engine
                        .agents
                        .adapters()
                        .upsert(Arc::new(GenericAdapter::new(id, config))),
                    Err(err) => {
                        tracing::warn!(agent_id = %id, %err, "a stored generic agent config is invalid; skipped")
                    }
                }
            }
        }
        Err(err) => tracing::warn!(err = %sy_log::chain(&err), "could not load generic agents"),
    }
}

pub async fn add(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: AgentAddParams = params(raw)?;
    let config = GenericConfig::parse(&p.config).map_err(invalid)?;
    let stores = stores(engine)?;
    let id = format!("gen_{}", uuid_hex());
    let text = serde_json::to_string(&config).map_err(|e| invalid(e.to_string()))?;
    stores
        .app
        .save_generic_agent(&id, &text)
        .await
        .map_err(|e| store_error(&e))?;
    register(engine, id.clone(), config.clone());
    tracing::info!(agent_id = %id, "generic agent added");
    ok(&AgentConfigResult {
        agent_id: id,
        config: serde_json::to_value(&config).unwrap_or(Value::Null),
    })
}

pub async fn update(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: AgentUpdateParams = params(raw)?;
    generic_id(&p.agent_id)?;
    if engine.agents.adapters().get(&p.agent_id).is_none() {
        return Err(not_found(&p.agent_id));
    }
    let config = GenericConfig::parse(&p.config).map_err(invalid)?;
    let stores = stores(engine)?;
    let text = serde_json::to_string(&config).map_err(|e| invalid(e.to_string()))?;
    stores
        .app
        .save_generic_agent(&p.agent_id, &text)
        .await
        .map_err(|e| store_error(&e))?;
    register(engine, p.agent_id.clone(), config.clone());
    ok(&AgentConfigResult {
        agent_id: p.agent_id,
        config: serde_json::to_value(&config).unwrap_or(Value::Null),
    })
}

pub async fn remove(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: AgentRef = params(raw)?;
    generic_id(&p.agent_id)?;
    let stores = stores(engine)?;
    let existed = stores
        .app
        .delete_generic_agent(&p.agent_id)
        .await
        .map_err(|e| store_error(&e))?;
    let unregistered = engine.agents.adapters().unregister(&p.agent_id);
    if !existed && !unregistered {
        return Err(not_found(&p.agent_id));
    }
    engine.detector.spawn();
    ok(&Empty {})
}

pub async fn config(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: AgentRef = params(raw)?;
    generic_id(&p.agent_id)?;
    let stores = stores(engine)?;
    let rows = stores
        .app
        .list_generic_agents()
        .await
        .map_err(|e| store_error(&e))?;
    let (_, text) = rows
        .into_iter()
        .find(|(id, _)| *id == p.agent_id)
        .ok_or_else(|| not_found(&p.agent_id))?;
    ok(&AgentConfigResult {
        agent_id: p.agent_id,
        config: serde_json::from_str(&text).unwrap_or(Value::Null),
    })
}

/// `agent.models`: the agent's own CLI answers, with the project's variables
/// set as its runs have them.
pub async fn models(
    engine: &Arc<Engine>,
    p: AgentModelsParams,
) -> Result<AgentModelsResult, RpcError> {
    let env = match &p.project_id {
        None => Vec::new(),
        Some(id) => {
            let (id, stores) = (project_id(id)?, stores(engine)?);
            engine
                .env
                .variables(&stores, &id, EnvTarget::Agents)
                .await
                .map_err(|e| RpcError::new(ErrorCode::InternalError, e))?
        }
    };
    let list = engine
        .detector
        .models(&p.agent_id, env)
        .await
        .ok_or_else(|| {
            RpcError::new(
                ErrorCode::AgentNotFound,
                format!("no agent adapter {}", p.agent_id),
            )
        })?;
    Ok(AgentModelsResult {
        models: list
            .models
            .into_iter()
            .map(|m| AgentModel {
                id: m.id,
                name: m.name,
                description: m.description,
            })
            .collect(),
        problem: list.problem,
        takes_model: list.takes_model,
    })
}

fn uuid_hex() -> String {
    let mut bytes = [0_u8; 16];
    if getrandom::fill(&mut bytes).is_err() {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        bytes = now.to_le_bytes();
    }
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
