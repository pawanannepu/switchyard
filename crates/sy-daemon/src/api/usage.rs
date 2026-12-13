//! Usage, cost and time (spec 0023).

use std::sync::Arc;

use serde_json::Value;
use sy_adapter_api::UsageReport;
use sy_core::app_store::UsageGroup;
use sy_core::ids::RunId;
use sy_protocol::{RpcError, UsageGroupBy, UsageParams, UsageResult, UsageRowInfo};
use tokio::sync::mpsc;

use super::projects::project_id;
use super::stores;
use super::workspaces::workspace_id;
use crate::dispatch::{ok, params, store_error};
use crate::engine::Engine;

/// Store usage reports as they arrive; a run's latest report wins.
pub fn spawn_recorder(engine: &Arc<Engine>, mut rx: mpsc::UnboundedReceiver<(RunId, UsageReport)>) {
    let weak = Arc::downgrade(engine);
    tokio::spawn(async move {
        while let Some((run, usage)) = rx.recv().await {
            let Some(engine) = weak.upgrade() else { return };
            let Some(stores) = engine.stores() else {
                continue;
            };
            if let Err(err) = stores.app.set_usage(&run, usage).await {
                tracing::debug!(err = %sy_log::chain(&err), "could not store usage");
            }
        }
    });
}

pub async fn summary(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: UsageParams = params(raw)?;
    let stores = stores(engine)?;
    let group = match p.group_by {
        UsageGroupBy::Task => UsageGroup::Task,
        UsageGroupBy::Agent => UsageGroup::Agent,
        UsageGroupBy::Project => UsageGroup::Project,
        UsageGroupBy::Workspace => UsageGroup::Workspace,
    };
    let rows = stores
        .app
        .usage(
            group,
            p.project_id.as_ref().map(project_id).transpose()?,
            p.workspace_id.as_ref().map(workspace_id).transpose()?,
            p.since.unwrap_or(0),
        )
        .await
        .map_err(|e| store_error(&e))?;
    ok(&UsageResult {
        rows: rows
            .into_iter()
            .map(|r| UsageRowInfo {
                key: r.key,
                label: r.label,
                runs: r.runs,
                reported_runs: r.reported_runs,
                cost_runs: r.cost_runs,
                duration_ms: r.duration_ms,
                working_ms: r.working_ms,
                input_tokens: r.input_tokens,
                output_tokens: r.output_tokens,
                cache_read_tokens: r.cache_read_tokens,
                cache_write_tokens: r.cache_write_tokens,
                cost_micros: r.cost_micros,
                currency: r.currency,
            })
            .collect(),
    })
}
