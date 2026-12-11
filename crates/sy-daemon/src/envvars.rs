//! Project variables and secrets (spec 0013): the methods, and what each
//! launch gets.

use std::sync::Arc;

use serde_json::Value;
use sy_core::app_store::{EnvTargets, EnvVar};
use sy_core::ids::ProjectId;
use sy_core::secrets::{Secrets, env_account};
use sy_core::tasks::Stores;
use sy_protocol::{
    EnvDeleteParams, EnvListResult, EnvSetParams, EnvVarInfo, ErrorCode, ProjectRef, RpcError,
};

use crate::api::{invalid, project_id, stores};
use crate::dispatch::{ok, params, store_error};
use crate::engine::Engine;
use crate::launch::EnvTarget;

/// Longest variable value, in bytes.
const MAX_VALUE_BYTES: usize = 64 * 1024;

/// Where a launch gets its project variables.
#[async_trait::async_trait]
pub trait EnvSource: Send + Sync {
    /// The variables (secrets resolved) for runs of this target.
    async fn variables(
        &self,
        stores: &Stores,
        project: &ProjectId,
        target: EnvTarget,
    ) -> Result<Vec<(String, String)>, String>;
}

/// Variables from the store, secrets from the OS keychain.
pub struct StoreEnv {
    secrets: Arc<dyn Secrets>,
}

impl StoreEnv {
    /// Read secrets from `secrets`.
    pub fn new(secrets: Arc<dyn Secrets>) -> Arc<Self> {
        Arc::new(Self { secrets })
    }

    /// The secret store.
    pub fn secrets(&self) -> &Arc<dyn Secrets> {
        &self.secrets
    }
}

/// The secret store this engine uses: the OS keychain, or in devtools builds
/// with `SWITCHYARD_SECRETS=file`, a private file in the data dir.
pub fn secret_store(data_dir: &std::path::Path) -> Arc<dyn Secrets> {
    #[cfg(feature = "devtools")]
    if std::env::var("SWITCHYARD_SECRETS").is_ok_and(|v| v == "file") {
        return Arc::new(sy_infra::secrets::FileSecrets::new(
            data_dir.join("secrets.json"),
        ));
    }
    let _ = data_dir;
    Arc::new(sy_infra::secrets::KeychainSecrets)
}

fn reaches(targets: EnvTargets, target: EnvTarget) -> bool {
    matches!(
        (targets, target),
        (EnvTargets::All, _)
            | (EnvTargets::Agents, EnvTarget::Agents)
            | (EnvTargets::Scripts, EnvTarget::Scripts)
    )
}

#[async_trait::async_trait]
impl EnvSource for StoreEnv {
    async fn variables(
        &self,
        stores: &Stores,
        project: &ProjectId,
        target: EnvTarget,
    ) -> Result<Vec<(String, String)>, String> {
        let vars = stores
            .app
            .list_env(project)
            .await
            .map_err(|e| format!("could not read project variables: {e}"))?;
        let mut out = Vec::with_capacity(vars.len());
        for var in vars.into_iter().filter(|v| reaches(v.targets, target)) {
            match (var.value, var.secret_ref) {
                (Some(value), _) => out.push((var.name, value)),
                (None, Some(account)) => {
                    let secrets = Arc::clone(&self.secrets);
                    let got = tokio::task::spawn_blocking(move || secrets.get(&account))
                        .await
                        .map_err(|e| e.to_string())?
                        .map_err(|e| format!("could not read the secret {}: {e}", var.name))?;
                    match got {
                        Some(value) => {
                            sy_log::secrets().register(&value);
                            out.push((var.name, value));
                        }
                        None => {
                            tracing::warn!(name = %var.name, "a secret variable has no keychain item; skipped")
                        }
                    }
                }
                (None, None) => {}
            }
        }
        Ok(out)
    }
}

fn info(var: &EnvVar) -> EnvVarInfo {
    EnvVarInfo {
        name: var.name.clone(),
        value: var.value.clone(),
        secret: var.secret_ref.is_some(),
        targets: match var.targets {
            EnvTargets::Scripts => sy_protocol::EnvTargets::Scripts,
            EnvTargets::Agents => sy_protocol::EnvTargets::Agents,
            EnvTargets::All => sy_protocol::EnvTargets::All,
        },
        updated_at: var.updated_at,
    }
}

async fn list_result(stores: &Stores, project: &ProjectId) -> Result<EnvListResult, RpcError> {
    let vars = stores
        .app
        .list_env(project)
        .await
        .map_err(|e| store_error(&e))?;
    Ok(EnvListResult {
        vars: vars.iter().map(info).collect(),
    })
}

fn valid_name(name: &str) -> bool {
    let mut chars = name.chars();
    name.len() <= 128
        && !name.starts_with("SWITCHYARD_")
        && chars
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

async fn ensure_project(engine: &Engine, stores: &Stores, id: &ProjectId) -> Result<(), RpcError> {
    engine
        .tasks
        .project(stores, id)
        .await
        .map(|_| ())
        .map_err(crate::api::task_error)
}

pub async fn list(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: ProjectRef = params(raw)?;
    let id = project_id(&p.project_id)?;
    let stores = stores(engine)?;
    ensure_project(engine, &stores, &id).await?;
    ok(&list_result(&stores, &id).await?)
}

pub async fn set(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: EnvSetParams = params(raw)?;
    if !valid_name(&p.name) {
        return Err(invalid(
            "a variable name is letters, digits and _, not starting with a digit or SWITCHYARD_",
        ));
    }
    if p.value
        .as_ref()
        .is_some_and(|v| v.len() > MAX_VALUE_BYTES || v.contains('\0'))
    {
        return Err(invalid("a value is at most 64 KiB, with no NUL"));
    }
    let id = project_id(&p.project_id)?;
    let stores = stores(engine)?;
    ensure_project(engine, &stores, &id).await?;
    let targets = match p.targets.unwrap_or(sy_protocol::EnvTargets::All) {
        sy_protocol::EnvTargets::Scripts => EnvTargets::Scripts,
        sy_protocol::EnvTargets::Agents => EnvTargets::Agents,
        sy_protocol::EnvTargets::All => EnvTargets::All,
    };
    let secrets = Arc::clone(engine.env.secrets());
    let account = env_account(id.as_str(), &p.name);
    let existing = stores
        .app
        .list_env(&id)
        .await
        .map_err(|e| store_error(&e))?
        .into_iter()
        .find(|v| v.name == p.name);
    let (value, secret_ref) = if p.secret {
        match p.value {
            Some(value) => {
                sy_log::secrets().register(&value);
                let (s, a) = (Arc::clone(&secrets), account.clone());
                tokio::task::spawn_blocking(move || s.set(&a, &value))
                    .await
                    .map_err(|e| RpcError::new(ErrorCode::InternalError, e.to_string()))?
                    .map_err(|e| RpcError::new(ErrorCode::InternalError, e.to_string()))?;
                (None, Some(account.clone()))
            }
            None if existing.as_ref().is_some_and(|v| v.secret_ref.is_some()) => {
                (None, Some(account.clone()))
            }
            None => return Err(invalid("a new secret needs a value")),
        }
    } else {
        (Some(p.value.unwrap_or_default()), None)
    };
    let (_, previous) = stores
        .app
        .upsert_env(&id, &p.name, value, secret_ref.clone(), targets)
        .await
        .map_err(|e| store_error(&e))?;
    // A secret turned plain leaves no keychain item behind.
    if secret_ref.is_none() && previous.is_some_and(|v| v.secret_ref.is_some()) {
        let a = account.clone();
        let _ = tokio::task::spawn_blocking(move || secrets.delete(&a)).await;
    }
    tracing::info!(project_id = %id, secret = p.secret, "project variable saved");
    ok(&list_result(&stores, &id).await?)
}

pub async fn delete(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: EnvDeleteParams = params(raw)?;
    let id = project_id(&p.project_id)?;
    let stores = stores(engine)?;
    if let Some(var) = stores
        .app
        .delete_env(&id, &p.name)
        .await
        .map_err(|e| store_error(&e))?
        && let Some(account) = var.secret_ref
    {
        let secrets = Arc::clone(engine.env.secrets());
        let _ = tokio::task::spawn_blocking(move || secrets.delete(&account)).await;
    }
    ok(&list_result(&stores, &id).await?)
}
