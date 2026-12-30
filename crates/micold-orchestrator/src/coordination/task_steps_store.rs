//! Which steps of each task's flow ran, and what became of the reports of its pull requests (#3061,
//! migration 0050). A row counts only for the flow that the task has now.

use std::sync::Arc;

use micold_core::coordination::task_steps::StepsView;
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::StoreError;
use sqlx::{AnyConnection, Row};

use crate::platform::store::StoreHandle;

/// When a worker's journal was made, Unix milliseconds, and how often it changed.
pub type Told = (i64, i64);

/// The stored steps of a task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredSteps {
    /// What they were read from.
    pub told: Told,
    /// They.
    pub view: StepsView,
    /// When they were told, Unix seconds.
    pub told_at: i64,
}

/// The steps of the tasks of one tenant.
pub struct SqlTaskStepsStore {
    db: Arc<StoreHandle>,
    tenant: TenantId,
}

impl SqlTaskStepsStore {
    /// The steps of the tasks of `tenant` in `db`.
    pub fn new(db: Arc<StoreHandle>, tenant: TenantId) -> Self {
        Self { db, tenant }
    }

    /// The steps of `task`; `None` when none of its present start are known.
    pub fn get(&self, task: &str) -> Result<Option<StoredSteps>, StoreError> {
        self.db.run(async {
            let row = sqlx::query(
                "SELECT s.began, s.changes, s.view, s.told_at FROM task_steps s \
                 JOIN task_flows f ON f.tenant_id = s.tenant_id AND f.task_id = s.task_id \
                 AND f.digest = s.digest WHERE s.tenant_id = $1 AND s.task_id = $2",
            )
            .bind(self.tenant.as_str().to_owned())
            .bind(task.to_owned())
            .fetch_optional(self.db.pool())
            .await?;
            let Some(row) = row else {
                return Ok(None);
            };
            let view = serde_json::from_str(&row.try_get::<String, _>("view")?)
                .map_err(|e| sqlx::Error::Decode(e.into()))?;
            Ok(Some(StoredSteps {
                told: (row.try_get("began")?, row.try_get("changes")?),
                view,
                told_at: row.try_get("told_at")?,
            }))
        })
    }

    /// The digest of the present flow of `task`, and what its stored steps were read from: all that says
    /// whether a report is news, without reading the flow.
    pub(super) fn latest(&self, task: &str) -> Result<Option<(String, Option<Told>)>, StoreError> {
        self.db.run(async {
            let row = sqlx::query(
                "SELECT f.digest, s.began, s.changes FROM task_flows f \
                 LEFT JOIN task_steps s ON s.tenant_id = f.tenant_id AND s.task_id = f.task_id \
                 AND s.digest = f.digest WHERE f.tenant_id = $1 AND f.task_id = $2",
            )
            .bind(self.tenant.as_str().to_owned())
            .bind(task.to_owned())
            .fetch_optional(self.db.pool())
            .await?;
            let Some(row) = row else {
                return Ok(None);
            };
            let began: Option<i64> = row.try_get("began")?;
            let changes: Option<i64> = row.try_get("changes")?;
            Ok(Some((row.try_get("digest")?, began.zip(changes))))
        })
    }

    /// Stores `view` as that of `task` in the start that `digest` names, unless the task has another flow
    /// by now or later steps are stored. Whether it was stored.
    pub(super) fn put(
        &self,
        task: &str,
        digest: &str,
        (began, changes): Told,
        view: &StepsView,
        now: i64,
    ) -> Result<bool, StoreError> {
        self.db.run(async {
            let text = |value: serde_json::Result<String>| {
                value.map_err(|e| sqlx::Error::Encode(e.into()))
            };
            let short = text(serde_json::to_string(&view.short()))?;
            let view = text(serde_json::to_string(view))?;
            let wrote = sqlx::query(
                "INSERT INTO task_steps \
                 (tenant_id, task_id, digest, began, changes, view, short, told_at) \
                 SELECT tenant_id, task_id, digest, $4, $5, $6, $7, $8 FROM task_flows \
                 WHERE tenant_id = $1 AND task_id = $2 AND digest = $3 \
                 ON CONFLICT (tenant_id, task_id) DO UPDATE SET digest = excluded.digest, \
                 began = excluded.began, changes = excluded.changes, view = excluded.view, \
                 short = excluded.short, told_at = excluded.told_at \
                 WHERE task_steps.digest <> excluded.digest OR task_steps.began < excluded.began \
                 OR (task_steps.began = excluded.began AND task_steps.changes < excluded.changes)",
            )
            .bind(self.tenant.as_str().to_owned())
            .bind(task.to_owned())
            .bind(digest.to_owned())
            .bind(began)
            .bind(changes)
            .bind(view)
            .bind(short)
            .bind(now)
            .execute(self.db.pool())
            .await?;
            Ok(wrote.rows_affected() == 1)
        })
    }
}

/// Forgets what an earlier start of `task` did and reported, in the caller's transaction.
pub(super) async fn forget_in(
    conn: &mut AnyConnection,
    tenant: &str,
    task: &str,
) -> Result<(), sqlx::Error> {
    for sql in [
        "DELETE FROM task_steps WHERE tenant_id = $1 AND task_id = $2",
        "DELETE FROM step_reports WHERE tenant_id = $1 AND task_id = $2",
    ] {
        sqlx::query(sql)
            .bind(tenant.to_owned())
            .bind(task.to_owned())
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}
