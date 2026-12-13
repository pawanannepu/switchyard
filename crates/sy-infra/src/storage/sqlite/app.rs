//! `AppStore` on the same database thread (spec 0007 and later features).

use rusqlite::{OptionalExtension, params};
use sy_core::app_store::{
    AppStore, ApprovalRecord, BoardQuery, BoardRow, CheckRow, EnvTargets, EnvVar, Extension,
    PullRequestRow, TaskHit, Template, UsageGroup, UsageRow,
};
use sy_core::ids::{ApprovalId, ProjectId, RunId, WorkspaceId};
use sy_core::ports::StoreError;
use sy_core::review::{CommentState, ReviewComment, Side};

use super::{
    APPROVAL_COLUMNS, APPROVAL_FROM, Db, RUN_COLUMNS, SqliteStore, TASK_COLUMNS, WORKSPACE_COLUMNS,
    approval_row, map_err, parse_id, run_row, workspace_row,
};

/// Failed workspaces stay on the board this long after they closed.
const FAILED_VISIBLE_MS: i64 = 24 * 60 * 60 * 1000;

pub(super) fn prefixed(columns: &str, alias: &str) -> String {
    columns
        .split(", ")
        .map(|c| format!("{alias}.{c}"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn board_sql(filter: &str) -> String {
    format!(
        "SELECT {ws}, {task}, w.error, w.attention_at, w.seen_at,
           (SELECT COUNT(*) FROM workspace s WHERE s.task_id = w.task_id),
           (SELECT r.id FROM run r WHERE r.workspace_id = w.id
              AND r.status IN ('queued', 'starting', 'running', 'waiting_input')
              ORDER BY r.queued_at DESC, r.id DESC LIMIT 1),
           (SELECT CASE WHEN SUM(c.status = 'fail') > 0 THEN 'fail'
                        WHEN SUM(c.status = 'pending') > 0 THEN 'pending'
                        WHEN COUNT(c.id) > 0 THEN 'pass' END
              FROM pull_request pr JOIN ci_check c ON c.pull_request_id = pr.id
             WHERE pr.workspace_id = w.id AND pr.state = 'open'),
           t.created_by_workspace
         FROM workspace w JOIN task t ON t.id = w.task_id
         WHERE {filter}",
        ws = prefixed(WORKSPACE_COLUMNS, "w"),
        task = prefixed(TASK_COLUMNS, "t"),
    )
}

/// Columns [`APPROVAL_COLUMNS`] selects.
const APPROVAL_WIDTH: usize = 12;
const WORKSPACE_WIDTH: usize = 13;
const TASK_WIDTH: usize = 8;

fn board_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<BoardRow> {
    let workspace = workspace_row(r)?;
    let task = task_row_at(r, WORKSPACE_WIDTH)?;
    let base = WORKSPACE_WIDTH + TASK_WIDTH;
    let error: Option<String> = r.get(base)?;
    let attention_at: Option<i64> = r.get(base + 1)?;
    let seen_at: Option<i64> = r.get(base + 2)?;
    let siblings: i64 = r.get(base + 3)?;
    let live: Option<String> = r.get(base + 4)?;
    let ci: Option<String> = r.get(base + 5)?;
    let created_by: Option<String> = r.get(base + 6)?;
    Ok(BoardRow {
        workspace,
        task,
        error,
        latest_agent_run: None,
        live_run_id: live.map(|id| parse_id(id, RunId::parse)).transpose()?,
        siblings: u32::try_from(siblings).unwrap_or(u32::MAX),
        attention_at: attention_at.filter(|at| seen_at.is_none_or(|seen| *at > seen)),
        template_id: None,
        ci,
        created_by: created_by
            .map(|id| parse_id(id, WorkspaceId::parse))
            .transpose()?,
    })
}

/// The task columns of a board row, which start after the workspace's.
fn task_row_at(r: &rusqlite::Row<'_>, at: usize) -> rusqlite::Result<sy_core::model::Task> {
    let parent: Option<String> = r.get(at + 5)?;
    Ok(sy_core::model::Task {
        id: parse_id(r.get(at)?, sy_core::ids::TaskId::parse)?,
        project_id: parse_id(r.get(at + 1)?, sy_core::ids::ProjectId::parse)?,
        title: r.get(at + 2)?,
        prompt: r.get(at + 3)?,
        base_ref: r.get(at + 4)?,
        parent_task_id: parent
            .map(|id| parse_id(id, sy_core::ids::TaskId::parse))
            .transpose()?,
        created_at: r.get(at + 6)?,
        archived_at: r.get(at + 7)?,
    })
}
fn latest_agent_run(db: &Db, ws: &WorkspaceId) -> Result<Option<sy_core::model::Run>, StoreError> {
    db.conn
        .prepare_cached(&format!(
            "SELECT {RUN_COLUMNS} FROM run WHERE workspace_id = ?1 AND kind = 'agent'
             ORDER BY queued_at DESC, id DESC LIMIT 1"
        ))
        .and_then(|mut st| st.query_row(params![ws.as_str()], run_row).optional())
        .map_err(map_err)
}

fn finish(db: &Db, mut row: BoardRow) -> Result<BoardRow, StoreError> {
    row.latest_agent_run = latest_agent_run(db, &row.workspace.id)?;
    Ok(row)
}

const ENV_COLUMNS: &str =
    "id, project_id, name, value, secret_ref, targets, created_at, updated_at";

fn env_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<EnvVar> {
    let targets: String = r.get(5)?;
    Ok(EnvVar {
        id: r.get(0)?,
        project_id: parse_id(r.get(1)?, ProjectId::parse)?,
        name: r.get(2)?,
        value: r.get(3)?,
        secret_ref: r.get(4)?,
        targets: EnvTargets::parse(&targets).unwrap_or(EnvTargets::All),
        created_at: r.get(6)?,
        updated_at: r.get(7)?,
    })
}

fn find_env(db: &Db, project: &ProjectId, name: &str) -> Result<Option<EnvVar>, StoreError> {
    db.conn
        .prepare_cached(&format!(
            "SELECT {ENV_COLUMNS} FROM env_var WHERE project_id = ?1 AND name = ?2"
        ))
        .and_then(|mut st| {
            st.query_row(params![project.as_str(), name], env_row)
                .optional()
        })
        .map_err(map_err)
}

const COMMENT_COLUMNS: &str = "id, workspace_id, path, line_start, line_end, side, commit_ref, body, state, sent_in_run_id, created_at, updated_at";

fn comment_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<ReviewComment> {
    let side: String = r.get(5)?;
    let state: String = r.get(8)?;
    let sent: Option<String> = r.get(9)?;
    Ok(ReviewComment {
        id: r.get(0)?,
        workspace_id: parse_id(r.get(1)?, WorkspaceId::parse)?,
        path: r.get(2)?,
        line_start: r.get(3)?,
        line_end: r.get(4)?,
        side: if side == "old" { Side::Old } else { Side::New },
        commit: r.get(6)?,
        body: r.get(7)?,
        state: CommentState::parse(&state).unwrap_or(CommentState::Draft),
        sent_in_run_id: sent.map(|id| parse_id(id, RunId::parse)).transpose()?,
        created_at: r.get(10)?,
        updated_at: r.get(11)?,
    })
}

fn get_comment(db: &Db, id: &str) -> Result<ReviewComment, StoreError> {
    db.conn
        .prepare_cached(&format!(
            "SELECT {COMMENT_COLUMNS} FROM review_comment WHERE id = ?1"
        ))
        .and_then(|mut st| st.query_row(params![id], comment_row))
        .map_err(map_err)
}

fn opt_u64(v: Option<i64>) -> Option<u64> {
    v.and_then(|n| u64::try_from(n).ok())
}

fn to_i64(v: Option<u64>) -> Option<i64> {
    v.map(|n| i64::try_from(n).unwrap_or(i64::MAX))
}

const PR_COLUMNS: &str =
    "id, workspace_id, remote, number, url, title, body, state, created_at, updated_at";

fn pr_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<PullRequestRow> {
    Ok(PullRequestRow {
        id: r.get(0)?,
        workspace_id: parse_id(r.get(1)?, WorkspaceId::parse)?,
        remote: r.get(2)?,
        number: r.get(3)?,
        url: r.get(4)?,
        title: r.get(5)?,
        body: r.get(6)?,
        state: r.get(7)?,
        created_at: r.get(8)?,
        updated_at: r.get(9)?,
    })
}

fn check_rows(db: &Db, pr: &str) -> Result<Vec<CheckRow>, StoreError> {
    let mut st = db
        .conn
        .prepare_cached("SELECT name, status, conclusion, details_url FROM ci_check WHERE pull_request_id = ?1 ORDER BY name")
        .map_err(map_err)?;
    let rows = st
        .query_map(params![pr], |r| {
            Ok(CheckRow {
                name: r.get(0)?,
                status: r.get(1)?,
                conclusion: r.get(2)?,
                details_url: r.get(3)?,
            })
        })
        .map_err(map_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(map_err)?;
    Ok(rows)
}

fn hit_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<TaskHit> {
    Ok(TaskHit {
        task: task_row_at(r, 0)?,
        snippet: r.get(8)?,
        workspaces: r.get(9)?,
        open_workspaces: r.get(10)?,
        merged_workspaces: r.get(11)?,
        project_name: r.get(12)?,
    })
}

fn template_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Template> {
    let vars: String = r.get(4)?;
    Ok(Template {
        id: r.get(0)?,
        project_id: parse_id(r.get(1)?, ProjectId::parse)?,
        name: r.get(2)?,
        body: r.get(3)?,
        variables: serde_json::from_str(&vars).unwrap_or_default(),
        updated_at: r.get(5)?,
    })
}

const TEMPLATE_COLUMNS: &str = "id, project_id, name, body, variables, updated_at";

const EXT_COLUMNS: &str = "id, project_id, kind, name, config, enabled";

fn ext_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Extension> {
    Ok(Extension {
        id: r.get(0)?,
        project_id: parse_id(r.get(1)?, ProjectId::parse)?,
        kind: r.get(2)?,
        name: r.get(3)?,
        config: r.get(4)?,
        enabled: r.get::<_, i64>(5)? != 0,
    })
}

#[async_trait::async_trait]
impl AppStore for SqliteStore {
    async fn set_task_creator(
        &self,
        task: &sy_core::ids::TaskId,
        workspace: &WorkspaceId,
    ) -> Result<(), StoreError> {
        let (task, workspace) = (task.clone(), workspace.clone());
        self.call("set_task_creator", move |db| {
            db.conn
                .execute(
                    "UPDATE task SET created_by_workspace = ?2 WHERE id = ?1",
                    params![task.as_str(), workspace.as_str()],
                )
                .map_err(map_err)?;
            Ok(())
        })
        .await
    }

    async fn task_creator(
        &self,
        task: &sy_core::ids::TaskId,
    ) -> Result<Option<WorkspaceId>, StoreError> {
        let task = task.clone();
        self.call("task_creator", move |db| {
            let id: Option<String> = db
                .conn
                .query_row(
                    "SELECT created_by_workspace FROM task WHERE id = ?1",
                    params![task.as_str()],
                    |r| r.get(0),
                )
                .optional()
                .map_err(map_err)?
                .flatten();
            id.map(|i| parse_id(i, WorkspaceId::parse).map_err(map_err))
                .transpose()
        })
        .await
    }

    async fn list_extensions(&self, project: &ProjectId) -> Result<Vec<Extension>, StoreError> {
        let project = project.clone();
        self.call("list_extensions", move |db| {
            let mut st = db
                .conn
                .prepare_cached(&format!(
                    "SELECT {EXT_COLUMNS} FROM extension WHERE project_id = ?1 ORDER BY kind, name"
                ))
                .map_err(map_err)?;
            let rows = st
                .query_map(params![project.as_str()], ext_row)
                .map_err(map_err)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(map_err)?;
            Ok(rows)
        })
        .await
    }

    async fn save_extension(&self, ext: Extension) -> Result<Extension, StoreError> {
        self.call("save_extension", move |db| {
            let now = db.clock.now_ms();
            let id = if ext.id.is_empty() { format!("ext_{}", uuid::Uuid::now_v7().simple()) } else { ext.id.clone() };
            let result = db.conn.execute(
                "INSERT INTO extension (id, project_id, kind, name, config, enabled, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)
                 ON CONFLICT (id) DO UPDATE SET name = excluded.name, config = excluded.config,
                   enabled = excluded.enabled, updated_at = excluded.updated_at",
                params![id, ext.project_id.as_str(), ext.kind, ext.name, ext.config, i64::from(ext.enabled), now],
            );
            match result {
                Ok(_) => {}
                Err(rusqlite::Error::SqliteFailure(e, _)) if e.code == rusqlite::ErrorCode::ConstraintViolation => {
                    return Err(StoreError::ProjectExists);
                }
                Err(e) => return Err(map_err(e)),
            }
            db.conn
                .prepare_cached(&format!("SELECT {EXT_COLUMNS} FROM extension WHERE id = ?1"))
                .and_then(|mut st| st.query_row(params![id], ext_row))
                .map_err(map_err)
        })
        .await
    }

    async fn delete_extension(&self, id: &str) -> Result<bool, StoreError> {
        let id = id.to_owned();
        self.call("delete_extension", move |db| {
            Ok(db
                .conn
                .execute("DELETE FROM extension WHERE id = ?1", params![id])
                .map_err(map_err)?
                > 0)
        })
        .await
    }

    async fn list_templates(
        &self,
        project: Option<ProjectId>,
    ) -> Result<Vec<Template>, StoreError> {
        self.call("list_templates", move |db| {
            let mut st = db
                .conn
                .prepare_cached(&format!("SELECT {TEMPLATE_COLUMNS} FROM prompt_template WHERE (?1 IS NULL OR project_id = ?1) ORDER BY name"))
                .map_err(map_err)?;
            let rows = st
                .query_map(params![project.map(|p| p.as_str().to_owned())], template_row)
                .map_err(map_err)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(map_err)?;
            Ok(rows)
        })
        .await
    }

    async fn save_template(
        &self,
        project: &ProjectId,
        id: Option<String>,
        name: &str,
        body: &str,
        variables: &[String],
    ) -> Result<Template, StoreError> {
        let (project, name, body) = (project.clone(), name.to_owned(), body.to_owned());
        let vars = serde_json::to_string(variables).unwrap_or_else(|_| "[]".into());
        self.call("save_template", move |db| {
            let now = db.clock.now_ms();
            let id = id.unwrap_or_else(|| format!("tpl_{}", uuid::Uuid::now_v7().simple()));
            let result = db.conn.execute(
                "INSERT INTO prompt_template (id, project_id, name, body, variables, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)
                 ON CONFLICT (id) DO UPDATE SET name = excluded.name, body = excluded.body,
                   variables = excluded.variables, updated_at = excluded.updated_at",
                params![id, project.as_str(), name, body, vars, now],
            );
            match result {
                Ok(_) => {}
                Err(rusqlite::Error::SqliteFailure(e, _)) if e.code == rusqlite::ErrorCode::ConstraintViolation => {
                    return Err(StoreError::ProjectExists);
                }
                Err(e) => return Err(map_err(e)),
            }
            db.conn
                .prepare_cached(&format!("SELECT {TEMPLATE_COLUMNS} FROM prompt_template WHERE id = ?1"))
                .and_then(|mut st| st.query_row(params![id], template_row))
                .map_err(map_err)
        })
        .await
    }

    async fn delete_template(&self, id: &str) -> Result<bool, StoreError> {
        let id = id.to_owned();
        self.call("delete_template", move |db| {
            Ok(db
                .conn
                .execute("DELETE FROM prompt_template WHERE id = ?1", params![id])
                .map_err(map_err)?
                > 0)
        })
        .await
    }

    async fn set_task_template(
        &self,
        task: &sy_core::ids::TaskId,
        template: &str,
    ) -> Result<(), StoreError> {
        let (task, template) = (task.clone(), template.to_owned());
        self.call("set_task_template", move |db| {
            db.conn
                .execute(
                    "UPDATE task SET template_id = (SELECT id FROM prompt_template WHERE id = ?2) WHERE id = ?1",
                    params![task.as_str(), template],
                )
                .map_err(map_err)?;
            Ok(())
        })
        .await
    }

    async fn search_tasks(
        &self,
        fts_query: Option<String>,
        project: Option<ProjectId>,
        include_archived: bool,
        limit: u32,
    ) -> Result<Vec<TaskHit>, StoreError> {
        self.call("search_tasks", move |db| {
            let limit = limit.clamp(1, 200);
            let task_cols = prefixed(TASK_COLUMNS, "t");
            let counts = "(SELECT COUNT(*) FROM workspace w WHERE w.task_id = t.id),
                (SELECT COUNT(*) FROM workspace w WHERE w.task_id = t.id AND w.state IN ('preparing', 'ready')),
                (SELECT COUNT(*) FROM workspace w WHERE w.task_id = t.id AND w.state = 'merged'),
                p.name";
            let filter = "(?2 IS NULL OR t.project_id = ?2) AND (?3 OR (t.archived_at IS NULL AND p.archived_at IS NULL))";
            let project = project.map(|p| p.as_str().to_owned());
            let rows = match fts_query {
                Some(q) => {
                    let sql = format!(
                        "SELECT {task_cols}, h.snip, {counts}
                         FROM (SELECT task_id, MIN(r) AS best, snip
                                 FROM (SELECT task_id, rank AS r,
                                              snippet(search_index, 0, '[', ']', '…', 14) AS snip
                                         FROM search_index WHERE search_index MATCH ?1
                                         ORDER BY rank LIMIT 1000)
                                GROUP BY task_id) h
                         JOIN task t ON t.id = h.task_id JOIN project p ON p.id = t.project_id
                         WHERE {filter}
                         ORDER BY h.best LIMIT ?4"
                    );
                    let mut st = db.conn.prepare(&sql).map_err(map_err)?;
                    st.query_map(params![q, project, include_archived, limit], hit_row)
                        .map_err(map_err)?
                        .collect::<Result<Vec<_>, _>>()
                        .map_err(map_err)?
                }
                None => {
                    let sql = format!(
                        "SELECT {task_cols}, NULL, {counts}
                         FROM task t JOIN project p ON p.id = t.project_id
                         WHERE ?1 IS NULL AND {filter}
                         ORDER BY t.created_at DESC LIMIT ?4"
                    );
                    let mut st = db.conn.prepare(&sql).map_err(map_err)?;
                    st.query_map(params![Option::<String>::None, project, include_archived, limit], hit_row)
                        .map_err(map_err)?
                        .collect::<Result<Vec<_>, _>>()
                        .map_err(map_err)?
                }
            };
            Ok(rows)
        })
        .await
    }

    async fn unarchive_task(&self, task: &sy_core::ids::TaskId) -> Result<(), StoreError> {
        let task = task.clone();
        self.call("unarchive_task", move |db| {
            let n = db
                .conn
                .execute(
                    "UPDATE task SET archived_at = NULL WHERE id = ?1",
                    params![task.as_str()],
                )
                .map_err(map_err)?;
            if n == 0 {
                Err(StoreError::NotFound)
            } else {
                Ok(())
            }
        })
        .await
    }

    async fn save_pull_request(&self, pr: PullRequestRow) -> Result<PullRequestRow, StoreError> {
        self.call("save_pull_request", move |db| {
            let now = db.clock.now_ms();
            let id = if pr.id.is_empty() { format!("pr_{}", uuid::Uuid::now_v7().simple()) } else { pr.id.clone() };
            db.conn
                .execute(
                    "INSERT INTO pull_request (id, workspace_id, remote, number, url, title, body, state, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9)
                     ON CONFLICT (workspace_id, remote, number) DO UPDATE SET
                       url = excluded.url, title = excluded.title, body = excluded.body,
                       state = excluded.state, updated_at = excluded.updated_at",
                    params![id, pr.workspace_id.as_str(), pr.remote, pr.number, pr.url, pr.title, pr.body, pr.state, now],
                )
                .map_err(map_err)?;
            db.conn
                .prepare_cached(&format!("SELECT {PR_COLUMNS} FROM pull_request WHERE workspace_id = ?1 AND remote = ?2 AND number = ?3"))
                .and_then(|mut st| st.query_row(params![pr.workspace_id.as_str(), pr.remote, pr.number], pr_row))
                .map_err(map_err)
        })
        .await
    }

    async fn pull_request(
        &self,
        workspace: &WorkspaceId,
    ) -> Result<Option<PullRequestRow>, StoreError> {
        let workspace = workspace.clone();
        self.call("pull_request", move |db| {
            db.conn
                .prepare_cached(&format!("SELECT {PR_COLUMNS} FROM pull_request WHERE workspace_id = ?1 ORDER BY created_at DESC LIMIT 1"))
                .and_then(|mut st| st.query_row(params![workspace.as_str()], pr_row).optional())
                .map_err(map_err)
        })
        .await
    }

    async fn open_pull_requests(&self) -> Result<Vec<PullRequestRow>, StoreError> {
        self.call("open_pull_requests", move |db| {
            let mut st = db
                .conn
                .prepare_cached(&format!("SELECT {PR_COLUMNS} FROM pull_request WHERE state = 'open' ORDER BY updated_at DESC LIMIT 200"))
                .map_err(map_err)?;
            let rows = st
                .query_map([], pr_row)
                .map_err(map_err)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(map_err)?;
            Ok(rows)
        })
        .await
    }

    async fn replace_checks(
        &self,
        pull_request: &str,
        checks: Vec<CheckRow>,
    ) -> Result<bool, StoreError> {
        let pr = pull_request.to_owned();
        self.call("replace_checks", move |db| {
            let before = check_rows(db, &pr)?;
            let mut sorted = checks;
            sorted.sort_by(|a, b| a.name.cmp(&b.name));
            sorted.dedup_by(|a, b| a.name == b.name);
            if before == sorted {
                return Ok(false);
            }
            let now = db.clock.now_ms();
            let tx = db.conn.transaction().map_err(map_err)?;
            tx.execute("DELETE FROM ci_check WHERE pull_request_id = ?1", params![pr]).map_err(map_err)?;
            for c in &sorted {
                tx.execute(
                    "INSERT INTO ci_check (id, pull_request_id, name, status, conclusion, details_url, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![format!("chk_{}", uuid::Uuid::now_v7().simple()), pr, c.name, c.status, c.conclusion, c.details_url, now],
                )
                .map_err(map_err)?;
            }
            tx.commit().map_err(map_err)?;
            Ok(true)
        })
        .await
    }

    async fn checks(&self, pull_request: &str) -> Result<Vec<CheckRow>, StoreError> {
        let pr = pull_request.to_owned();
        self.call("checks", move |db| check_rows(db, &pr)).await
    }

    async fn set_usage(
        &self,
        run: &RunId,
        usage: sy_adapter_api::UsageReport,
    ) -> Result<(), StoreError> {
        let run = run.clone();
        self.call("set_usage", move |db| {
            let now = db.clock.now_ms();
            db.conn
                .execute(
                    "INSERT INTO run_usage (run_id, input_tokens, output_tokens, cache_read_tokens, cache_write_tokens, cost_micros, currency, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                     ON CONFLICT (run_id) DO UPDATE SET
                       input_tokens = COALESCE(excluded.input_tokens, input_tokens),
                       output_tokens = COALESCE(excluded.output_tokens, output_tokens),
                       cache_read_tokens = COALESCE(excluded.cache_read_tokens, cache_read_tokens),
                       cache_write_tokens = COALESCE(excluded.cache_write_tokens, cache_write_tokens),
                       cost_micros = COALESCE(excluded.cost_micros, cost_micros),
                       currency = COALESCE(excluded.currency, currency),
                       updated_at = excluded.updated_at",
                    params![
                        run.as_str(),
                        to_i64(usage.input_tokens),
                        to_i64(usage.output_tokens),
                        to_i64(usage.cache_read_tokens),
                        to_i64(usage.cache_write_tokens),
                        to_i64(usage.cost_micros),
                        usage.currency,
                        now
                    ],
                )
                .map_err(map_err)?;
            Ok(())
        })
        .await
    }

    async fn usage(
        &self,
        group: UsageGroup,
        project: Option<ProjectId>,
        workspace: Option<WorkspaceId>,
        since: i64,
    ) -> Result<Vec<UsageRow>, StoreError> {
        self.call("usage", move |db| {
            let now = db.clock.now_ms();
            let (key, label) = match group {
                UsageGroup::Task => ("t.id", "t.title"),
                UsageGroup::Agent => ("w.agent_id", "w.agent_id"),
                UsageGroup::Project => ("p.id", "p.name"),
                UsageGroup::Workspace => ("w.id", "t.title || ' · ' || w.agent_id"),
            };
            let sql = format!(
                "SELECT {key}, MAX({label}), COUNT(r.id), COUNT(u.output_tokens),
                   COALESCE(SUM(CASE WHEN r.started_at IS NULL THEN 0 ELSE COALESCE(r.ended_at, ?4) - r.started_at END), 0),
                   SUM(u.input_tokens), SUM(u.output_tokens), SUM(u.cache_read_tokens), SUM(u.cache_write_tokens),
                   SUM(u.cost_micros), MAX(u.currency), COUNT(u.cost_micros),
                   -- How long it was `running`, from the journal: each change lasts until the next.
                   COALESCE(SUM((
                     SELECT SUM(MAX(0, next - at)) FROM (
                       SELECT e.at, json_extract(e.payload, '$.status') AS status,
                         LEAD(e.at, 1, COALESCE(r.ended_at, ?4)) OVER (ORDER BY e.id) AS next
                       FROM event e WHERE e.run_id = r.id AND e.kind = 'run_status_changed'
                     ) WHERE status = 'running')), 0)
                 FROM run r
                 JOIN workspace w ON w.id = r.workspace_id
                 JOIN task t ON t.id = w.task_id
                 JOIN project p ON p.id = w.project_id
                 LEFT JOIN run_usage u ON u.run_id = r.id
                 WHERE r.kind = 'agent' AND r.queued_at >= ?3
                   AND (?1 IS NULL OR w.project_id = ?1)
                   AND (?2 IS NULL OR w.id = ?2)
                 GROUP BY {key}
                 ORDER BY SUM(u.cost_micros) DESC, 5 DESC
                 LIMIT 500"
            );
            let mut st = db.conn.prepare_cached(&sql).map_err(map_err)?;
            let rows = st
                .query_map(
                    params![
                        project.as_ref().map(|p| p.as_str().to_owned()),
                        workspace.as_ref().map(|w| w.as_str().to_owned()),
                        since,
                        now
                    ],
                    |r| {
                        Ok(UsageRow {
                            key: r.get(0)?,
                            label: r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                            runs: opt_u64(r.get(2)?).unwrap_or(0),
                            reported_runs: opt_u64(r.get(3)?).unwrap_or(0),
                            cost_runs: opt_u64(r.get(11)?).unwrap_or(0),
                            duration_ms: r.get(4)?,
                            working_ms: r.get(12)?,
                            input_tokens: opt_u64(r.get(5)?),
                            output_tokens: opt_u64(r.get(6)?),
                            cache_read_tokens: opt_u64(r.get(7)?),
                            cache_write_tokens: opt_u64(r.get(8)?),
                            cost_micros: opt_u64(r.get(9)?),
                            currency: r.get(10)?,
                        })
                    },
                )
                .map_err(map_err)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(map_err)?;
            Ok(rows)
        })
        .await
    }

    async fn list_comments(
        &self,
        workspace: &WorkspaceId,
    ) -> Result<Vec<ReviewComment>, StoreError> {
        let workspace = workspace.clone();
        self.call("list_comments", move |db| {
            let mut st = db
                .conn
                .prepare_cached(&format!("SELECT {COMMENT_COLUMNS} FROM review_comment WHERE workspace_id = ?1 ORDER BY created_at, id"))
                .map_err(map_err)?;
            let rows = st
                .query_map(params![workspace.as_str()], comment_row)
                .map_err(map_err)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(map_err)?;
            Ok(rows)
        })
        .await
    }

    async fn add_comment(
        &self,
        workspace: &WorkspaceId,
        path: &str,
        lines: (u32, u32),
        side: Side,
        commit: &str,
        body: &str,
    ) -> Result<ReviewComment, StoreError> {
        let (workspace, path, commit, body) = (
            workspace.clone(),
            path.to_owned(),
            commit.to_owned(),
            body.to_owned(),
        );
        self.call("add_comment", move |db| {
            let now = db.clock.now_ms();
            let id = format!("rvc_{}", uuid::Uuid::now_v7().simple());
            db.conn
                .execute(
                    "INSERT INTO review_comment (id, workspace_id, path, line_start, line_end, side, commit_ref, body, state, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'draft', ?9, ?9)",
                    params![
                        id,
                        workspace.as_str(),
                        path,
                        lines.0,
                        lines.1,
                        if side == Side::Old { "old" } else { "new" },
                        commit,
                        body,
                        now
                    ],
                )
                .map_err(map_err)?;
            get_comment(db, &id)
        })
        .await
    }

    async fn update_comment(
        &self,
        id: &str,
        body: Option<String>,
        state: Option<CommentState>,
    ) -> Result<ReviewComment, StoreError> {
        let id = id.to_owned();
        self.call("update_comment", move |db| {
            let now = db.clock.now_ms();
            let current = get_comment(db, &id)?;
            db.conn
                .execute(
                    "UPDATE review_comment SET body = ?2, state = ?3, updated_at = ?4 WHERE id = ?1",
                    params![id, body.unwrap_or(current.body), state.unwrap_or(current.state).as_str(), now],
                )
                .map_err(map_err)?;
            get_comment(db, &id)
        })
        .await
    }

    async fn delete_comment(&self, id: &str) -> Result<bool, StoreError> {
        let id = id.to_owned();
        self.call("delete_comment", move |db| {
            Ok(db
                .conn
                .execute("DELETE FROM review_comment WHERE id = ?1", params![id])
                .map_err(map_err)?
                > 0)
        })
        .await
    }

    async fn mark_comments_sent(&self, ids: &[String], run: &RunId) -> Result<(), StoreError> {
        let (ids, run) = (ids.to_vec(), run.clone());
        self.call("mark_comments_sent", move |db| {
            let now = db.clock.now_ms();
            let tx = db.conn.transaction().map_err(map_err)?;
            for id in &ids {
                tx.execute(
                    "UPDATE review_comment SET state = 'sent', sent_in_run_id = ?2, updated_at = ?3 WHERE id = ?1",
                    params![id, run.as_str(), now],
                )
                .map_err(map_err)?;
            }
            tx.commit().map_err(map_err)?;
            Ok(())
        })
        .await
    }

    async fn list_generic_agents(&self) -> Result<Vec<(String, String)>, StoreError> {
        self.call("list_generic_agents", move |db| {
            let mut st = db
                .conn
                .prepare_cached("SELECT id, config FROM agent WHERE kind = 'generic' AND config IS NOT NULL ORDER BY created_at, id")
                .map_err(map_err)?;
            let rows = st
                .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
                .map_err(map_err)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(map_err)?;
            Ok(rows)
        })
        .await
    }

    async fn save_generic_agent(&self, id: &str, config: &str) -> Result<(), StoreError> {
        let (id, config) = (id.to_owned(), config.to_owned());
        self.call("save_generic_agent", move |db| {
            let now = db.clock.now_ms();
            db.conn
                .execute(
                    "INSERT INTO agent (id, kind, config, created_at) VALUES (?1, 'generic', ?2, ?3)
                     ON CONFLICT (id) DO UPDATE SET config = excluded.config",
                    params![id, config, now],
                )
                .map_err(map_err)?;
            Ok(())
        })
        .await
    }

    async fn delete_generic_agent(&self, id: &str) -> Result<bool, StoreError> {
        let id = id.to_owned();
        self.call("delete_generic_agent", move |db| {
            let n = db
                .conn
                .execute(
                    "DELETE FROM agent WHERE id = ?1 AND kind = 'generic'",
                    params![id],
                )
                .map_err(map_err)?;
            Ok(n > 0)
        })
        .await
    }

    async fn list_env(&self, project: &ProjectId) -> Result<Vec<EnvVar>, StoreError> {
        let project = project.clone();
        self.call("list_env", move |db| {
            let mut st = db
                .conn
                .prepare_cached(&format!(
                    "SELECT {ENV_COLUMNS} FROM env_var WHERE project_id = ?1 ORDER BY name"
                ))
                .map_err(map_err)?;
            let rows = st
                .query_map(params![project.as_str()], env_row)
                .map_err(map_err)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(map_err)?;
            Ok(rows)
        })
        .await
    }

    async fn upsert_env(
        &self,
        project: &ProjectId,
        name: &str,
        value: Option<String>,
        secret_ref: Option<String>,
        targets: EnvTargets,
    ) -> Result<(EnvVar, Option<EnvVar>), StoreError> {
        let (project, name) = (project.clone(), name.to_owned());
        self.call("upsert_env", move |db| {
            let now = db.clock.now_ms();
            let previous = find_env(db, &project, &name)?;
            let id = previous
                .as_ref()
                .map_or_else(|| format!("env_{}", uuid::Uuid::now_v7().simple()), |p| p.id.clone());
            let created = previous.as_ref().map_or(now, |p| p.created_at);
            db.conn
                .execute(
                    "INSERT INTO env_var (id, project_id, name, value, secret_ref, targets, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                     ON CONFLICT (project_id, name) DO UPDATE SET
                       value = excluded.value, secret_ref = excluded.secret_ref,
                       targets = excluded.targets, updated_at = excluded.updated_at",
                    params![id, project.as_str(), name, value, secret_ref, targets.as_str(), created, now],
                )
                .map_err(map_err)?;
            let saved = find_env(db, &project, &name)?.ok_or(StoreError::NotFound)?;
            Ok((saved, previous))
        })
        .await
    }

    async fn delete_env(
        &self,
        project: &ProjectId,
        name: &str,
    ) -> Result<Option<EnvVar>, StoreError> {
        let (project, name) = (project.clone(), name.to_owned());
        self.call("delete_env", move |db| {
            let previous = find_env(db, &project, &name)?;
            db.conn
                .execute(
                    "DELETE FROM env_var WHERE project_id = ?1 AND name = ?2",
                    params![project.as_str(), name],
                )
                .map_err(map_err)?;
            Ok(previous)
        })
        .await
    }

    async fn board(&self, query: BoardQuery) -> Result<Vec<BoardRow>, StoreError> {
        self.call("board", move |db| {
            let now = db.clock.now_ms();
            let limit = if query.limit == 0 {
                500
            } else {
                query.limit.min(500)
            };
            let sql = format!(
                "{} ORDER BY w.created_at DESC, w.id DESC LIMIT ?5",
                board_sql(
                    "(?1 IS NULL OR w.project_id = ?1)
                     AND (?2 IS NULL OR w.task_id = ?2)
                     AND (?3 OR ((w.state IN ('preparing', 'ready')
                                  OR (w.error IS NOT NULL AND w.closed_at > ?4))
                                 AND t.archived_at IS NULL))"
                )
            );
            let rows: Vec<BoardRow> = {
                let mut st = db.conn.prepare_cached(&sql).map_err(map_err)?;
                let mapped = st
                    .query_map(
                        params![
                            query.project_id.as_ref().map(|p| p.as_str().to_owned()),
                            query.task_id.as_ref().map(|t| t.as_str().to_owned()),
                            query.include_closed,
                            now - FAILED_VISIBLE_MS,
                            limit,
                        ],
                        board_row,
                    )
                    .map_err(map_err)?;
                mapped.collect::<Result<_, _>>().map_err(map_err)?
            };
            rows.into_iter().map(|row| finish(db, row)).collect()
        })
        .await
    }

    async fn board_row(&self, workspace: &WorkspaceId) -> Result<BoardRow, StoreError> {
        let workspace = workspace.clone();
        self.call("board_row", move |db| {
            let sql = board_sql("w.id = ?1");
            let row = db
                .conn
                .prepare_cached(&sql)
                .and_then(|mut st| st.query_row(params![workspace.as_str()], board_row))
                .map_err(map_err)?;
            finish(db, row)
        })
        .await
    }

    async fn set_workspace_error(
        &self,
        workspace: &WorkspaceId,
        error: Option<String>,
    ) -> Result<(), StoreError> {
        let workspace = workspace.clone();
        self.call("set_workspace_error", move |db| {
            let error = error.map(|e| sy_log::truncate_marked(&e, 2000).into_owned());
            db.conn
                .execute(
                    "UPDATE workspace SET error = ?2 WHERE id = ?1",
                    params![workspace.as_str(), error],
                )
                .map_err(map_err)?;
            Ok(())
        })
        .await
    }

    async fn set_attention(&self, workspace: &WorkspaceId, at: i64) -> Result<(), StoreError> {
        let workspace = workspace.clone();
        self.call("set_attention", move |db| {
            db.conn
                .execute(
                    "UPDATE workspace SET attention_at = ?2 WHERE id = ?1",
                    params![workspace.as_str(), at],
                )
                .map_err(map_err)?;
            Ok(())
        })
        .await
    }

    async fn clear_attention(&self, workspace: &WorkspaceId) -> Result<(), StoreError> {
        let workspace = workspace.clone();
        self.call("clear_attention", move |db| {
            db.conn
                .execute(
                    "UPDATE workspace SET attention_at = NULL WHERE id = ?1 AND attention_at IS NOT NULL",
                    params![workspace.as_str()],
                )
                .map_err(map_err)?;
            Ok(())
        })
        .await
    }

    async fn decided_approvals(
        &self,
        workspace: Option<&WorkspaceId>,
        before: Option<&ApprovalId>,
        limit: u32,
    ) -> Result<(Vec<ApprovalRecord>, bool), StoreError> {
        let workspace = workspace.map(|w| w.as_str().to_owned());
        let before = before.map(|a| a.as_str().to_owned());
        let limit = sy_core::ports::approval_page_size(limit);
        self.call("decided_approvals", move |db| {
            let sql = format!(
                "SELECT {APPROVAL_COLUMNS}, w.agent_id, t.title, p.id, p.name
                 FROM {APPROVAL_FROM}
                 JOIN workspace w ON w.id = r.workspace_id
                 JOIN task t ON t.id = w.task_id
                 JOIN project p ON p.id = w.project_id
                 WHERE a.decided_at IS NOT NULL AND (?1 IS NULL OR w.id = ?1)
                   AND (?2 IS NULL OR (a.decided_at, a.id) <
                        (SELECT b.decided_at, b.id FROM approval b WHERE b.id = ?2))
                 ORDER BY a.decided_at DESC, a.id DESC LIMIT ?3"
            );
            let mut rows = db
                .conn
                .prepare_cached(&sql)
                .and_then(|mut st| {
                    st.query_map(params![workspace, before, i64::from(limit) + 1], |r| {
                        Ok(ApprovalRecord {
                            approval: approval_row(r)?,
                            agent_id: r.get(APPROVAL_WIDTH)?,
                            title: r.get(APPROVAL_WIDTH + 1)?,
                            project_id: parse_id(r.get(APPROVAL_WIDTH + 2)?, ProjectId::parse)?,
                            project_name: r.get(APPROVAL_WIDTH + 3)?,
                        })
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()
                })
                .map_err(map_err)?;
            let more = rows.len() > limit as usize;
            rows.truncate(limit as usize);
            Ok((rows, more))
        })
        .await
    }

    async fn mark_seen(&self, workspace: &WorkspaceId, at: i64) -> Result<(), StoreError> {
        let workspace = workspace.clone();
        self.call("mark_seen", move |db| {
            db.conn
                .execute(
                    "UPDATE workspace SET seen_at = ?2 WHERE id = ?1",
                    params![workspace.as_str(), at],
                )
                .map_err(map_err)?;
            Ok(())
        })
        .await
    }
}
