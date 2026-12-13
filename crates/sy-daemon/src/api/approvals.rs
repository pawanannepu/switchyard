//! `approval.history` (spec 0032, AC-15).

use std::sync::Arc;

use serde_json::Value;
use sy_core::ids::ApprovalId;
use sy_protocol::{ApprovalHistoryParams, ApprovalHistoryResult, RpcError};

use super::workspaces::workspace_id;
use super::{invalid, stores};
use crate::dispatch::{ok, params, store_error};
use crate::engine::Engine;
use crate::wire;

pub async fn history(engine: &Arc<Engine>, raw: Value) -> Result<Value, RpcError> {
    let p: ApprovalHistoryParams = params(raw)?;
    let workspace = p.workspace_id.as_ref().map(workspace_id).transpose()?;
    let before = p
        .before
        .map(|id| ApprovalId::parse(&id.0).map_err(|_| invalid("before is not an approval id")))
        .transpose()?;
    let (records, has_more) = stores(engine)?
        .app
        .decided_approvals(workspace.as_ref(), before.as_ref(), p.limit.unwrap_or(0))
        .await
        .map_err(|e| store_error(&e))?;
    ok(&ApprovalHistoryResult {
        approvals: records
            .into_iter()
            .map(|r| sy_protocol::ApprovalRecord {
                approval: wire::approval(&r.approval),
                agent_id: r.agent_id,
                title: r.title,
                project_id: sy_protocol::ProjectId(r.project_id.to_string()),
                project_name: r.project_name,
            })
            .collect(),
        has_more,
    })
}
