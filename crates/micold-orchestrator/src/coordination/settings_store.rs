//! The settings of coordinators and tasks and the links of tasks to pull requests (#3247, migration
//! 0054). A value is one row; a link is only ever added.

use crate::platform::store::{Keyed, Reading};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::StoreError;
use sqlx::AnyConnection;
use sqlx::Row as _;

use crate::platform::store::StoreHandle;

/// Whose value a row is.
#[derive(Debug, Clone, Copy)]
pub enum Of<'a> {
    /// A coordinator's, by id.
    Coordinator(&'a str),
    /// A task's override, by id.
    Task(&'a str),
}

/// The settings rows of one tenant.
pub struct SqlSettingsStore {
    db: Arc<StoreHandle>,
    tenant: TenantId,
}

impl SqlSettingsStore {
    /// The settings of `tenant` in `db`.
    pub fn new(db: Arc<StoreHandle>, tenant: TenantId) -> Self {
        Self { db, tenant }
    }

    /// The stored `(setting, value)` rows of `of`, by setting.
    pub fn rows(&self, of: Of<'_>) -> Result<Vec<(String, String)>, StoreError> {
        let (sql, id) = match of {
            Of::Coordinator(id) => (
                "SELECT setting, value FROM coordinator_settings \
                 WHERE tenant_id = $1 AND coordinator = $2 ORDER BY setting",
                id,
            ),
            Of::Task(id) => (
                "SELECT setting, value FROM task_settings \
                 WHERE tenant_id = $1 AND task = $2 ORDER BY setting",
                id,
            ),
        };
        self.db.run(async {
            sqlx::query_as(sql)
                .bind(self.tenant.as_str())
                .bind(id)
                .fetch_all(self.db.pool())
                .await
        })
    }

    /// Stores `value` of `setting` for `of`; `None` removes the row.
    pub fn set(&self, of: Of<'_>, setting: &str, value: Option<&str>) -> Result<(), StoreError> {
        self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            set_in(&mut tx, self.tenant.as_str(), of, setting, value).await?;
            tx.commit().await
        })
    }

    /// The pull requests, `<repository>#<number>`, ever linked to `task` (R4). What its worker
    /// reported since its last start is in `Follow::reported` too.
    pub fn pull_requests(&self, task: &str) -> Result<BTreeSet<String>, StoreError> {
        let prs: Vec<(String,)> = self.db.run(async {
            sqlx::query_as("SELECT pr FROM task_prs WHERE tenant_id = $1 AND task = $2")
                .bind(self.tenant.as_str())
                .bind(task)
                .fetch_all(self.db.pool())
                .await
        })?;
        Ok(prs.into_iter().map(|(pr,)| pr).collect())
    }
}

/// [`SqlSettingsStore::set`] in the caller's transaction.
pub(crate) async fn set_in(
    conn: &mut AnyConnection,
    tenant: &str,
    of: Of<'_>,
    setting: &str,
    value: Option<&str>,
) -> Result<(), sqlx::Error> {
    let (upsert, delete, id) = match of {
        Of::Coordinator(id) => (
            "INSERT INTO coordinator_settings (tenant_id, coordinator, setting, value) \
             VALUES ($1, $2, $3, $4) ON CONFLICT (tenant_id, coordinator, setting) \
             DO UPDATE SET value = excluded.value",
            "DELETE FROM coordinator_settings \
             WHERE tenant_id = $1 AND coordinator = $2 AND setting = $3",
            id,
        ),
        Of::Task(id) => (
            "INSERT INTO task_settings (tenant_id, task, setting, value) \
             VALUES ($1, $2, $3, $4) ON CONFLICT (tenant_id, task, setting) \
             DO UPDATE SET value = excluded.value",
            "DELETE FROM task_settings WHERE tenant_id = $1 AND task = $2 AND setting = $3",
            id,
        ),
    };
    let query = sqlx::query(if value.is_some() { upsert } else { delete })
        .bind(tenant)
        .bind(id)
        .bind(setting);
    match value {
        Some(value) => query.bind(value),
        None => query,
    }
    .execute(conn)
    .await
    .map(drop)
}

/// The `(setting, value)` rows of each owner, by id.
pub(crate) type RowsById = BTreeMap<String, Vec<(String, String)>>;

fn by_id(rows: Vec<(String, String, String)>) -> RowsById {
    let mut by_id = RowsById::new();
    for (id, setting, value) in rows {
        by_id.entry(id).or_default().push((setting, value));
    }
    by_id
}

/// The rows of every task that has an override.
pub(crate) async fn task_rows_in(
    read: &mut Reading<'_>,
    tenant: &str,
) -> Result<RowsById, sqlx::Error> {
    let query = Keyed {
        select: "SELECT task, setting, value FROM task_settings WHERE tenant_id = $1",
        key: "task",
        column: "task",
        group: "",
        order: &["task", "setting"],
    };
    let rows = read.keyed(&query, &[tenant]).await?;
    let texts = rows
        .iter()
        .map(|row| Ok((row.try_get(0)?, row.try_get(1)?, row.try_get(2)?)));
    texts.collect::<Result<Vec<_>, sqlx::Error>>().map(by_id)
}

/// The rows of `sql`, three texts each.
async fn triples(
    read: &mut Reading<'_>,
    sql: &str,
    tenant: &str,
) -> Result<Vec<(String, String, String)>, sqlx::Error> {
    let rows = read.rows(sql, &[tenant]).await?;
    let texts = rows
        .iter()
        .map(|row| Ok((row.try_get(0)?, row.try_get(1)?, row.try_get(2)?)));
    texts.collect()
}

/// The linked pull requests of every task, by task.
pub(crate) async fn task_prs_in(
    read: &mut Reading<'_>,
    tenant: &str,
) -> Result<BTreeMap<String, BTreeSet<String>>, sqlx::Error> {
    let query = Keyed {
        select: "SELECT task, pr FROM task_prs WHERE tenant_id = $1",
        key: "task",
        column: "task",
        group: "",
        order: &[],
    };
    let mut by_task: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for row in read.keyed(&query, &[tenant]).await?.iter() {
        let task = row.try_get(0)?;
        by_task.entry(task).or_default().insert(row.try_get(1)?);
    }
    Ok(by_task)
}

/// The rows of every coordinator, by id.
pub(crate) async fn coordinator_rows_in(
    read: &mut Reading<'_>,
    tenant: &str,
) -> Result<RowsById, sqlx::Error> {
    let sql = "SELECT coordinator, setting, value FROM coordinator_settings WHERE tenant_id = $1";
    triples(read, sql, tenant).await.map(by_id)
}

/// Links the pull request `pr` to the task whose worker is `unit`, if it is a task's.
pub(crate) async fn link_unit_in(
    conn: &mut AnyConnection,
    tenant: &str,
    unit: &str,
    pr: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO task_prs (tenant_id, task, pr) \
         SELECT tenant_id, id, CAST($3 AS TEXT) FROM queue_tasks \
         WHERE tenant_id = $1 AND unit_id = $2 ON CONFLICT DO NOTHING",
    )
    .bind(tenant)
    .bind(unit)
    .bind(pr)
    .execute(conn)
    .await
    .map(drop)
}

/// Links the pull requests `prs` to `task`.
pub(crate) async fn link_in<'a>(
    conn: &mut AnyConnection,
    tenant: &str,
    task: &str,
    prs: impl IntoIterator<Item = &'a String>,
) -> Result<(), sqlx::Error> {
    for pr in prs {
        sqlx::query(
            "INSERT INTO task_prs (tenant_id, task, pr) VALUES ($1, $2, $3) \
             ON CONFLICT DO NOTHING",
        )
        .bind(tenant)
        .bind(task)
        .bind(pr.as_str())
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}
