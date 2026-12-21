//! A coordinator's task queue over the SQL store (#2778 M5, FR-060..FR-069, migration 0024): the
//! `queue_tasks` rows and the per-tenant `capacity_versions` counter. Every state or cause change
//! bumps the row's `version` in the same statement; `start_task`'s claim is a conditional update,
//! so a task starts at most once (data-model.md, `queue_tasks`).

use std::sync::Arc;

use micold_core::orchestrator::queue::{
    enqueue_check, BlockedCause, Enqueue, EnqueueRefusal, Task, TaskState,
};
use micold_core::orchestrator::{StoreError, TenantId};
use sqlx::any::AnyRow;
use sqlx::Row;

use super::StoreHandle;

const COLUMNS: &str = "id, coordinator_id, project, title, brief, position, after_task, state, \
     cause, version, unit_id, created_at, updated_at, started_at";

/// One stored task: the rules' view and what only the store keeps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredTask {
    /// What the rules read.
    pub task: Task,
    /// The worker's first prompt.
    pub brief: String,
    /// The unit the start created.
    pub unit: Option<String>,
    /// Unix seconds.
    pub created_at: i64,
    /// Unix seconds of the claim.
    pub started_at: Option<i64>,
}

/// The queues of one tenant.
pub struct SqlQueueStore {
    db: Arc<StoreHandle>,
    tenant: TenantId,
}

impl SqlQueueStore {
    /// The queues of `tenant` in `db`.
    pub fn new(db: Arc<StoreHandle>, tenant: TenantId) -> Self {
        Self { db, tenant }
    }

    fn tenant(&self) -> String {
        self.tenant.as_str().to_owned()
    }

    fn decode(row: &AnyRow) -> Result<Option<StoredTask>, sqlx::Error> {
        let state: String = row.try_get("state")?;
        let Some(state) = TaskState::parse(&state) else {
            return Ok(None);
        };
        let cause: Option<String> = row.try_get("cause")?;
        let cause = match cause {
            Some(text) => match BlockedCause::parse(&text) {
                Some(c) => Some(c),
                None => return Ok(None),
            },
            None => None,
        };
        let position: i64 = row.try_get("position")?;
        let version: i64 = row.try_get("version")?;
        Ok(Some(StoredTask {
            task: Task {
                id: row.try_get("id")?,
                coordinator: row.try_get("coordinator_id")?,
                project: row.try_get("project")?,
                title: row.try_get("title")?,
                state,
                cause,
                after: row.try_get("after_task")?,
                position: u32::try_from(position).unwrap_or(u32::MAX),
                version: u64::try_from(version).unwrap_or(0),
            },
            brief: row.try_get("brief")?,
            unit: row.try_get("unit_id")?,
            created_at: row.try_get("created_at")?,
            started_at: row.try_get("started_at")?,
        }))
    }

    fn rows(&self, rows: &[AnyRow]) -> Result<Vec<StoredTask>, StoreError> {
        rows.iter()
            .map(|r| {
                Self::decode(r)
                    .map_err(|e| self.db.corrupt(format!("a queue task row: {e}")))?
                    .ok_or_else(|| self.db.corrupt("a queue task row has an unknown value"))
            })
            .collect()
    }

    /// The tasks of `coordinator` (every queue with `None`), in queue order.
    pub fn list(&self, coordinator: Option<&str>) -> Result<Vec<StoredTask>, StoreError> {
        let filter = if coordinator.is_some() {
            " AND coordinator_id = $2"
        } else {
            ""
        };
        let sql = format!(
            "SELECT {COLUMNS} FROM queue_tasks WHERE tenant_id = $1{filter} \
             ORDER BY coordinator_id, position, created_at, id"
        );
        let rows = self.db.run(async {
            let mut query = sqlx::query(&sql).bind(self.tenant());
            if let Some(c) = coordinator {
                query = query.bind(c.to_owned());
            }
            query.fetch_all(self.db.pool()).await
        })?;
        self.rows(&rows)
    }

    /// One task.
    pub fn get(&self, id: &str) -> Result<Option<StoredTask>, StoreError> {
        let sql = format!("SELECT {COLUMNS} FROM queue_tasks WHERE tenant_id = $1 AND id = $2");
        let row = self.db.run(async {
            sqlx::query(&sql)
                .bind(self.tenant())
                .bind(id.to_owned())
                .fetch_optional(self.db.pool())
                .await
        })?;
        Ok(self.rows(row.as_slice())?.pop())
    }

    /// Enqueue `new` last in `coordinator`'s queue, after the rules pass against the queue as the
    /// transaction reads it (the 200-task cap, FR-060, FR-067).
    pub fn enqueue(
        &self,
        coordinator: &str,
        new: Enqueue<'_>,
        selection: &[String],
        now: i64,
    ) -> Result<Result<StoredTask, EnqueueRefusal>, StoreError> {
        let id = uuid::Uuid::new_v4().to_string();
        let sql = format!(
            "SELECT {COLUMNS} FROM queue_tasks WHERE tenant_id = $1 AND coordinator_id = $2"
        );
        let outcome = self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            let rows = sqlx::query(&sql)
                .bind(self.tenant())
                .bind(coordinator.to_owned())
                .fetch_all(&mut *tx)
                .await?;
            let mut tasks = Vec::with_capacity(rows.len());
            for row in &rows {
                match Self::decode(row)? {
                    Some(t) => tasks.push(t.task),
                    None => return Ok(Err(None)),
                }
            }
            if let Err(refused) = enqueue_check(new, &tasks, selection) {
                return Ok(Err(Some(refused)));
            }
            // Last: after every task, finished ones too, whose places a reorder leaves alone.
            let position = tasks
                .iter()
                .map(|t| t.position as usize + 1)
                .max()
                .unwrap_or(0);
            sqlx::query(
                "INSERT INTO queue_tasks (tenant_id, id, coordinator_id, project, title, brief, \
                 position, after_task, state, cause, version, unit_id, created_at, updated_at, \
                 started_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'queued', NULL, 1, NULL, $9, \
                 $9, NULL)",
            )
            .bind(self.tenant())
            .bind(id.clone())
            .bind(coordinator.to_owned())
            .bind(new.project.to_owned())
            .bind(new.title.to_owned())
            .bind(new.brief.to_owned())
            .bind(i64::try_from(position).unwrap_or(i64::MAX))
            .bind(new.after.map(str::to_owned))
            .bind(now)
            .execute(&mut *tx)
            .await?;
            tx.commit().await?;
            Ok(Ok(position))
        })?;
        match outcome {
            Ok(_) => Ok(Ok(self
                .get(&id)?
                .ok_or_else(|| self.db.corrupt("an enqueued task is gone"))?)),
            Err(Some(refused)) => Ok(Err(refused)),
            Err(None) => Err(self.db.corrupt("a queue task row has an unknown value")),
        }
    }

    fn update(&self, sql: &str, binds: Vec<Option<String>>, id: &str) -> Result<bool, StoreError> {
        let changed = self.db.run(async {
            let mut query = sqlx::query(sql).bind(self.tenant()).bind(id.to_owned());
            for b in binds {
                query = query.bind(b);
            }
            query
                .execute(self.db.pool())
                .await
                .map(|r| r.rows_affected())
        })?;
        Ok(changed == 1)
    }

    /// `start_task`'s claim: `queued` to `running`, only from `queued` (FR-062). Whether it won.
    pub fn claim(&self, id: &str, now: i64) -> Result<bool, StoreError> {
        self.update(
            "UPDATE queue_tasks SET state = 'running', cause = NULL, version = version + 1, \
             started_at = CAST($3 AS BIGINT), updated_at = CAST($3 AS BIGINT) \
             WHERE tenant_id = $1 AND id = $2 AND state = 'queued'",
            vec![Some(now.to_string())],
            id,
        )
    }

    /// A start that failed before its unit existed: `running` back to `queued`.
    pub fn unclaim(&self, id: &str) -> Result<bool, StoreError> {
        self.update(
            "UPDATE queue_tasks SET state = 'queued', version = version + 1, started_at = NULL \
             WHERE tenant_id = $1 AND id = $2 AND state = 'running' AND unit_id IS NULL",
            vec![],
            id,
        )
    }

    /// Link the unit a start created.
    pub fn link_unit(&self, id: &str, unit: &str) -> Result<bool, StoreError> {
        self.update(
            "UPDATE queue_tasks SET unit_id = $3 \
             WHERE tenant_id = $1 AND id = $2 AND state = 'running'",
            vec![Some(unit.to_owned())],
            id,
        )
    }

    /// Move the task to `state` with `cause` when it is still in `from`; bumps `version`.
    pub fn transition(
        &self,
        id: &str,
        from: TaskState,
        state: TaskState,
        cause: Option<BlockedCause>,
        now: i64,
    ) -> Result<bool, StoreError> {
        self.update(
            "UPDATE queue_tasks SET state = $4, cause = $5, version = version + 1, \
             updated_at = CAST($6 AS BIGINT) WHERE tenant_id = $1 AND id = $2 AND state = $3",
            vec![
                Some(from.as_str().to_owned()),
                Some(state.as_str().to_owned()),
                cause.map(|c| c.as_str().to_owned()),
                Some(now.to_string()),
            ],
            id,
        )
    }

    /// Set or clear the `after` edge (the caller has run the edge rules).
    pub fn set_after(&self, id: &str, after: Option<&str>) -> Result<bool, StoreError> {
        self.update(
            "UPDATE queue_tasks SET after_task = $3 WHERE tenant_id = $1 AND id = $2",
            vec![after.map(str::to_owned)],
            id,
        )
    }

    /// Write the positions a reorder computed, in one transaction (FR-065).
    pub fn set_positions(&self, positions: &[(String, u32)]) -> Result<(), StoreError> {
        if positions.is_empty() {
            return Ok(());
        }
        self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            for (id, position) in positions {
                sqlx::query(
                    "UPDATE queue_tasks SET position = $3 WHERE tenant_id = $1 AND id = $2",
                )
                .bind(self.tenant())
                .bind(id.clone())
                .bind(i64::from(*position))
                .execute(&mut *tx)
                .await?;
            }
            tx.commit().await
        })
    }

    /// The tenant's capacity version (0 before the first transition).
    pub fn capacity_version(&self) -> Result<i64, StoreError> {
        let row: Option<(i64,)> = self.db.run(async {
            sqlx::query_as("SELECT version FROM capacity_versions WHERE tenant_id = $1")
                .bind(self.tenant())
                .fetch_optional(self.db.pool())
                .await
        })?;
        Ok(row.map_or(0, |r| r.0))
    }

    /// One capacity transition (FR-062): +1 on the tenant's counter; the new version.
    pub fn bump_capacity(&self) -> Result<i64, StoreError> {
        self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            let changed = sqlx::query(
                "UPDATE capacity_versions SET version = version + 1 WHERE tenant_id = $1",
            )
            .bind(self.tenant())
            .execute(&mut *tx)
            .await?
            .rows_affected();
            if changed == 0 {
                sqlx::query("INSERT INTO capacity_versions (tenant_id, version) VALUES ($1, 1)")
                    .bind(self.tenant())
                    .execute(&mut *tx)
                    .await?;
            }
            let (version,): (i64,) =
                sqlx::query_as("SELECT version FROM capacity_versions WHERE tenant_id = $1")
                    .bind(self.tenant())
                    .fetch_one(&mut *tx)
                    .await?;
            tx.commit().await?;
            Ok(version)
        })
    }
}
