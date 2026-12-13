//! Concurrency limits and the run queue (spec 0022).
//!
//! An agent run starts at once when the global limit (`limits.global_running`)
//! and its project's (`limits.running`) allow it, and nothing is waiting
//! ahead of it. Otherwise its row is created `queued` and it waits here, in
//! order; it starts when a slot frees. A run counts against a limit while
//! it is `starting` or `running` (a run waiting for your input holds none).

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use sy_core::agents::{AgentRuns, StartError, StartRun, StoreWrites};
use sy_core::ids::{ProjectId, RunId, WorkspaceId};
use sy_core::model::{Actor, JsonValue, NewRun, RunKind, RunStatus};
use sy_core::ports::{ListQuery, RunFilter};
use sy_core::tasks::{LaunchHooks, Stores};
use tokio::sync::Mutex as AsyncMutex;

use crate::engine::Engine;

struct Entry {
    run: RunId,
    workspace: WorkspaceId,
    project: ProjectId,
    start: StartRun,
}

static QUEUE: LazyLock<Mutex<VecDeque<Entry>>> = LazyLock::new(|| Mutex::new(VecDeque::new()));
/// One pump at a time, so two can't start the same slot twice.
static PUMPING: LazyLock<AsyncMutex<()>> = LazyLock::new(|| AsyncMutex::new(()));

fn queue() -> std::sync::MutexGuard<'static, VecDeque<Entry>> {
    QUEUE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A limit's value: a positive integer, or none.
fn limit(value: Option<&JsonValue>) -> Option<u64> {
    value.and_then(JsonValue::as_u64).filter(|n| *n > 0)
}

/// Running agent runs, in total and per project.
async fn running(stores: &Stores) -> (u64, HashMap<ProjectId, u64>) {
    let Ok(page) = stores
        .store
        .list_runs(
            RunFilter::Status(vec![RunStatus::Starting, RunStatus::Running]),
            ListQuery {
                after: None,
                limit: 500,
            },
        )
        .await
    else {
        return (0, HashMap::new());
    };
    let mut per_project = HashMap::new();
    let mut total = 0;
    for run in page.items.iter().filter(|r| r.kind == RunKind::Agent) {
        total += 1;
        if let Ok(ws) = stores.store.get_workspace(&run.workspace_id).await {
            *per_project.entry(ws.project_id).or_insert(0) += 1;
        }
    }
    (total, per_project)
}

/// Whether one more run of `project` may start now.
async fn has_slot(stores: &Stores, project: &ProjectId) -> bool {
    let global = limit(
        stores
            .store
            .get_setting("limits.global_running")
            .await
            .ok()
            .flatten()
            .as_ref(),
    );
    let per_project = stores
        .store
        .project_settings(project)
        .await
        .ok()
        .and_then(|s| limit(s.values.get("limits.running")));
    if global.is_none() && per_project.is_none() {
        return true;
    }
    let (total, by_project) = running(stores).await;
    global.is_none_or(|g| total < g)
        && per_project.is_none_or(|p| by_project.get(project).copied().unwrap_or(0) < p)
}

/// Start an agent run now, or queue it (spec 0022, AC-1, AC-2).
pub async fn start(
    agents: &Arc<AgentRuns>,
    stores: &Stores,
    mut run: StartRun,
) -> Result<RunId, StartError> {
    let project = run.workspace.project_id.clone();
    // First come, first served: while anything waits, new runs wait behind it.
    let waiting = !queue().is_empty();
    if !waiting && has_slot(stores, &project).await {
        return agents
            .start(Arc::new(StoreWrites(Arc::clone(&stores.store))), run)
            .await;
    }
    let id = RunId::new();
    stores
        .store
        .create_run(
            Actor::User,
            NewRun {
                id: id.clone(),
                workspace_id: run.workspace.id.clone(),
                kind: run.kind,
                input: run.input.clone(),
                resumes_run_id: run.resume.as_ref().map(|(r, _)| r.clone()),
            },
        )
        .await?;
    run.queued = Some(id.clone());
    tracing::info!(run_id = %id, project_id = %project, "run queued at the limit");
    queue().push_back(Entry {
        run: id.clone(),
        workspace: run.workspace.id.clone(),
        project,
        start: run,
    });
    Ok(id)
}

/// Start queued runs while slots allow, in order (spec 0022, AC-3).
pub fn pump(engine: &Arc<Engine>) {
    let engine = Arc::clone(engine);
    tokio::spawn(async move {
        let _turn = PUMPING.lock().await;
        let Some(stores) = engine.stores() else {
            return;
        };
        let mut index = 0;
        loop {
            let next = {
                let q = queue();
                q.get(index).map(|e| (e.run.clone(), e.project.clone()))
            };
            let Some((run, project)) = next else { break };
            // Stopped or gone while waiting: drop it.
            if !matches!(
                stores.store.get_run(&run).await.map(|r| r.status),
                Ok(RunStatus::Queued)
            ) {
                queue().retain(|e| e.run != run);
                continue;
            }
            if !has_slot(&stores, &project).await {
                index += 1;
                continue;
            }
            let entry = {
                let mut q = queue();
                q.iter()
                    .position(|e| e.run == run)
                    .and_then(|i| q.remove(i))
            };
            let Some(entry) = entry else { continue };
            let workspace = entry.workspace.clone();
            match engine
                .agents
                .start(
                    Arc::new(StoreWrites(Arc::clone(&stores.store))),
                    entry.start,
                )
                .await
            {
                Ok(_) => tracing::info!(run_id = %run, "queued run started"),
                Err(err) => {
                    tracing::warn!(run_id = %run, err = %err, "a queued run could not start")
                }
            }
            engine.tasks.notify_workspace(&workspace);
        }
    });
}

/// Rebuild the queue after an engine restart from the runs still `queued`.
pub async fn restore(engine: &Arc<Engine>) {
    let Some(stores) = engine.stores() else {
        return;
    };
    let Ok(page) = stores
        .store
        .list_runs(
            RunFilter::Status(vec![RunStatus::Queued]),
            ListQuery {
                after: None,
                limit: 500,
            },
        )
        .await
    else {
        return;
    };
    for run in page.items.into_iter().filter(|r| r.kind == RunKind::Agent) {
        let Ok((ws, task, _)) = engine.tasks.workspace(&stores, &run.workspace_id).await else {
            continue;
        };
        let resume = match &run.resumes_run_id {
            Some(prev) => stores
                .store
                .get_run(prev)
                .await
                .ok()
                .and_then(|r| r.agent_session_ref.map(|s| (prev.clone(), s))),
            None => None,
        };
        let prompt = run.input.clone().unwrap_or_else(|| task.prompt.clone());
        let mut start = StartRun::new(
            ws.clone(),
            prompt,
            sy_core::tasks::start_size(&engine.agents),
        );
        start.input = run.input.clone();
        start.resume = resume;
        start.queued = Some(run.id.clone());
        if let Err(why) = engine.launch.customize(&stores, &ws, &mut start).await {
            tracing::warn!(run_id = %run.id, %why, "a queued run could not be restored");
            continue;
        }
        queue().push_back(Entry {
            run: run.id,
            workspace: ws.id,
            project: ws.project_id,
            start,
        });
    }
    pump(engine);
}

/// Every queued run in order: (run, workspace).
pub fn list() -> Vec<(RunId, WorkspaceId)> {
    queue()
        .iter()
        .map(|e| (e.run.clone(), e.workspace.clone()))
        .collect()
}

/// Pump every few seconds as a safety net (a limit raised in another way).
pub fn spawn_ticker(engine: &Arc<Engine>) {
    let weak = Arc::downgrade(engine);
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(std::time::Duration::from_secs(5));
        loop {
            tick.tick().await;
            let Some(engine) = weak.upgrade() else { return };
            if !queue().is_empty() {
                pump(&engine);
            }
        }
    });
}
