//! The changes that users confirmed of how a project's workers run, and the writes of them to the
//! cluster that are under way (#2996, FR-016, FR-031, research R8, migration 0040), over the SQL
//! store. Nothing here says which value is in force: the cluster's `WorkerSettings` does (FR-026).

use std::collections::BTreeMap;
use std::sync::Arc;

use micold_core::coordination::message::StoredMessage;
use micold_core::coordination::worker_settings_view::Setting;
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::StoreError;
use sqlx::any::AnyRow;
use sqlx::{AnyConnection, Row as _};

use super::worker_proposals_store::{barred_in, confirm_in, with_in, Barred, With};
use crate::platform::store::StoreHandle;

const COLUMNS: &str = "project, setting, change_id, proposal, reverts, by_user, by_name, at, \
     old_value, old_above_limit, new_value, new_above_limit";

/// A value as the cluster has it, or that it has none.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Value {
    /// The value; `None` for no value.
    pub value: Option<String>,
    /// The largest limit that it was confirmed above.
    pub above_limit: Option<String>,
}

/// A write to the cluster that is under way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Write {
    /// The id of the change that it makes, which the cluster gets with the value.
    pub change: String,
    /// The project's identity.
    pub project: String,
    /// The setting.
    pub setting: Setting,
    /// The proposal that a user confirmed.
    pub proposal: Option<String>,
    /// The change that a user reverts.
    pub reverts: Option<String>,
    /// The id and the name of the user.
    pub by: (String, String),
    /// What the cluster had before.
    pub old: Value,
    /// What it gets.
    pub new: Value,
    /// Since when, in Unix seconds.
    pub at: i64,
}

/// A change that a user confirmed, or made by a revert, as it is listed (FR-031).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    /// Its id.
    pub id: String,
    /// The project's identity.
    pub project: String,
    /// The setting.
    pub setting: Setting,
    /// What the cluster had before.
    pub old: Value,
    /// What it got.
    pub new: Value,
    /// The change that it takes back.
    pub reverts: Option<String>,
    /// The coordinator that proposed it.
    pub coordinator: Option<String>,
    /// The name of the user.
    pub by: String,
    /// Why.
    pub reason: String,
    /// When, in Unix seconds.
    pub at: i64,
}

const CHANGE_COLUMNS: &str = "id, project, setting, old_value, old_above_limit, new_value, \
     new_above_limit, reverts, coordinator, by_user, reason, at";

/// What came of [`SqlWorkerSettingsStore::begin`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Begun {
    /// The write is under way: it ends with [`SqlWorkerSettingsStore::finish`] or
    /// [`SqlWorkerSettingsStore::give_up`].
    Yes,
    /// The proposal is not open.
    NotOpen,
    /// Another write of the setting is under way.
    Settling,
    /// Its coordinator can propose nothing for the project any more.
    Barred(Barred),
}

/// The changes and the writes of one tenant.
pub struct SqlWorkerSettingsStore {
    db: Arc<StoreHandle>,
    tenant: TenantId,
}

impl SqlWorkerSettingsStore {
    /// Those of `tenant` in `db`.
    pub fn new(db: Arc<StoreHandle>, tenant: TenantId) -> Self {
        Self { db, tenant }
    }

    fn tenant(&self) -> String {
        self.tenant.as_str().to_owned()
    }

    /// Put `write`, the confirmation of a proposal of `coordinator` for the project `name`, under
    /// way: the proposal is `applying` from then on.
    pub fn begin(&self, write: &Write, coordinator: &str, name: &str) -> Result<Begun, StoreError> {
        self.db.run(async {
            let tenant = self.tenant();
            let mut tx = self.db.begin_write().await?;
            // The project, the selection and the coordinator go before this lock or see what is
            // stored here.
            super::board_store::lock_board_in(&mut tx, &tenant).await?;
            let project = (write.project.as_str(), name);
            if let Some(barred) = barred_in(&mut tx, &tenant, coordinator, project).await? {
                return Ok(Begun::Barred(barred));
            }
            let opened = sqlx::query(
                "UPDATE worker_proposals SET state = 'applying' \
                 WHERE tenant_id = $1 AND id = $2 AND state = 'open'",
            )
            .bind(tenant.clone())
            .bind(write.proposal.clone())
            .execute(&mut *tx)
            .await?;
            if opened.rows_affected() != 1 {
                return Ok(Begun::NotOpen);
            }
            if !insert_in(&mut tx, &tenant, write).await? {
                return Ok(Begun::Settling);
            }
            tx.commit().await?;
            Ok(Begun::Yes)
        })
    }

    /// Put `write`, the revert of a change, under way.
    pub fn begin_revert(&self, write: &Write) -> Result<Begun, StoreError> {
        self.db.run(async {
            let tenant = self.tenant();
            let mut tx = self.db.begin_write().await?;
            // The project goes before this lock, with its changes, or sees what is stored here.
            super::board_store::lock_board_in(&mut tx, &tenant).await?;
            let there: Option<i64> = sqlx::query_scalar(
                "SELECT CAST(1 AS BIGINT) FROM worker_changes WHERE tenant_id = $1 AND id = $2",
            )
            .bind(tenant.clone())
            .bind(write.reverts.clone())
            .fetch_optional(&mut *tx)
            .await?;
            if there.is_none() {
                return Ok(Begun::Barred(Barred::Unregistered));
            }
            if !insert_in(&mut tx, &tenant, write).await? {
                return Ok(Begun::Settling);
            }
            tx.commit().await?;
            Ok(Begun::Yes)
        })
    }

    /// The change `id`.
    pub fn change(&self, id: &str) -> Result<Option<Change>, StoreError> {
        self.db.run(async {
            let row = sqlx::query(&format!(
                "SELECT {CHANGE_COLUMNS} FROM worker_changes WHERE tenant_id = $1 AND id = $2"
            ))
            .bind(self.tenant())
            .bind(id.to_owned())
            .fetch_optional(self.db.pool())
            .await?;
            row.as_ref().map(change_of).transpose()
        })
    }

    /// The newest `count` changes of `project`, the newest first: those before the change `before`,
    /// when one is named. Whether there are older ones.
    pub fn changes(
        &self,
        project: &str,
        before: Option<&str>,
        count: usize,
    ) -> Result<(Vec<Change>, bool), StoreError> {
        self.db.run(async {
            let more = i64::try_from(count).unwrap_or(i64::MAX).saturating_add(1);
            let rows = sqlx::query(&format!(
                "SELECT {CHANGE_COLUMNS} FROM worker_changes c WHERE tenant_id = $1 \
                 AND project = $2 AND ($3 = '' OR EXISTS (SELECT 1 FROM worker_changes b \
                   WHERE b.tenant_id = $1 AND b.project = $2 AND b.id = $3 \
                   AND (c.at < b.at OR (c.at = b.at AND c.id < b.id)))) \
                 ORDER BY at DESC, id DESC LIMIT $4"
            ))
            .bind(self.tenant())
            .bind(project.to_owned())
            .bind(before.unwrap_or_default().to_owned())
            .bind(more)
            .fetch_all(self.db.pool())
            .await?;
            let mut all: Vec<Change> = rows.iter().map(change_of).collect::<Result<_, _>>()?;
            let older = all.len() > count;
            all.truncate(count);
            Ok((all, older))
        })
    }

    /// How many changes each project has that has one.
    pub fn counts(&self) -> Result<BTreeMap<String, i64>, StoreError> {
        self.db.run(async {
            let rows: Vec<(String, i64)> = sqlx::query_as(
                "SELECT project, COUNT(*) FROM worker_changes WHERE tenant_id = $1 \
                 GROUP BY project",
            )
            .bind(self.tenant())
            .fetch_all(self.db.pool())
            .await?;
            Ok(rows.into_iter().collect())
        })
    }

    /// The writes that are under way, the oldest first.
    pub fn under_way(&self) -> Result<Vec<Write>, StoreError> {
        self.db.run(async {
            sqlx::query(&format!(
                "SELECT {COLUMNS} FROM worker_settings_writes WHERE tenant_id = $1 \
                 ORDER BY at, change_id"
            ))
            .bind(self.tenant())
            .fetch_all(self.db.pool())
            .await?
            .iter()
            .map(decode)
            .collect()
        })
    }

    /// The write of `change` did not land and cannot any more: its proposal is open again. Whether
    /// it was under way.
    pub fn give_up(&self, change: &str) -> Result<bool, StoreError> {
        self.db.run(async {
            let tenant = self.tenant();
            let mut tx = self.db.begin_write().await?;
            // The order of a project's deletion, which takes the lock before it reaches these rows.
            super::board_store::lock_board_in(&mut tx, &tenant).await?;
            let Some(write) = take_in(&mut tx, &tenant, change).await? else {
                return Ok(false);
            };
            sqlx::query(
                "UPDATE worker_proposals SET state = 'open' \
                 WHERE tenant_id = $1 AND id = $2 AND state = 'applying'",
            )
            .bind(tenant)
            .bind(write.proposal)
            .execute(&mut *tx)
            .await?;
            tx.commit().await?;
            Ok(true)
        })
    }

    /// The write of `change` landed: store it as a change with this `reason` and, of a proposal,
    /// its `coordinator`, and the proposal as confirmed. The messages of `with` that were stored;
    /// `None`, and nothing stored, when it is not under way.
    pub fn finish(
        &self,
        change: &str,
        (reason, coordinator): (&str, Option<&str>),
        with: &With,
        now: i64,
    ) -> Result<Option<Vec<StoredMessage>>, StoreError> {
        self.db.run(async {
            let tenant = self.tenant();
            let mut tx = self.db.begin_write().await?;
            super::board_store::lock_board_in(&mut tx, &tenant).await?;
            let Some(write) = take_in(&mut tx, &tenant, change).await? else {
                return Ok(None);
            };
            // The changes of a project are listed by their time, and the newest one of a setting counts.
            let last: Option<i64> = sqlx::query_scalar(
                "SELECT at FROM worker_changes WHERE tenant_id = $1 AND project = $2 \
                 ORDER BY at DESC LIMIT 1",
            )
            .bind(tenant.clone())
            .bind(write.project.clone())
            .fetch_optional(&mut *tx)
            .await?;
            super::worker_evidence_store::forget_in(
                &mut tx,
                &tenant,
                &write.project,
                &write.setting,
            )
            .await?;
            let (_, by_name) = &write.by;
            sqlx::query(
                "INSERT INTO worker_changes (tenant_id, id, project, setting, old_value, \
                 old_above_limit, new_value, new_above_limit, proposal, reverts, coordinator, \
                 by_user, reason, at) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)",
            )
            .bind(tenant.clone())
            .bind(write.change)
            .bind(write.project)
            .bind(write.setting.as_str())
            .bind(write.old.value)
            .bind(write.old.above_limit)
            .bind(write.new.value)
            .bind(write.new.above_limit)
            .bind(write.proposal.clone())
            .bind(write.reverts)
            .bind(coordinator.map(str::to_owned))
            .bind(by_name.clone())
            .bind(reason.to_owned())
            .bind(last.map_or(now, |last| now.max(last.saturating_add(1))))
            .execute(&mut *tx)
            .await?;
            if let Some(proposal) = &write.proposal {
                confirm_in(&mut tx, &tenant, proposal, by_name, now).await?;
            }
            let told = with_in(&mut tx, &tenant, with, now).await?;
            tx.commit().await?;
            Ok(Some(told))
        })
    }
}

/// Delete the changes and the writes of `project`, which goes.
pub(super) async fn delete_of_project_in(
    conn: &mut AnyConnection,
    tenant: &str,
    project: &str,
) -> Result<(), sqlx::Error> {
    for statement in [
        "DELETE FROM worker_changes WHERE tenant_id = $1 AND project = $2",
        "DELETE FROM worker_settings_writes WHERE tenant_id = $1 AND project = $2",
        "DELETE FROM worker_script_told WHERE tenant_id = $1 AND project = $2",
        "DELETE FROM worker_setting_reports WHERE tenant_id = $1 AND project = $2",
    ] {
        sqlx::query(statement)
            .bind(tenant.to_owned())
            .bind(project.to_owned())
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

/// Insert `write`: whether no other one of its setting is under way.
async fn insert_in(
    conn: &mut AnyConnection,
    tenant: &str,
    write: &Write,
) -> Result<bool, sqlx::Error> {
    let (by_user, by_name) = &write.by;
    let done = sqlx::query(&format!(
        "INSERT INTO worker_settings_writes (tenant_id, {COLUMNS}) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13) ON CONFLICT DO NOTHING"
    ))
    .bind(tenant.to_owned())
    .bind(write.project.clone())
    .bind(write.setting.as_str())
    .bind(write.change.clone())
    .bind(write.proposal.clone())
    .bind(write.reverts.clone())
    .bind(by_user.clone())
    .bind(by_name.clone())
    .bind(write.at)
    .bind(write.old.value.clone())
    .bind(write.old.above_limit.clone())
    .bind(write.new.value.clone())
    .bind(write.new.above_limit.clone())
    .execute(conn)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// Take the write of `change` out of those under way.
async fn take_in(
    conn: &mut AnyConnection,
    tenant: &str,
    change: &str,
) -> Result<Option<Write>, sqlx::Error> {
    let row = sqlx::query(&format!(
        "SELECT {COLUMNS} FROM worker_settings_writes WHERE tenant_id = $1 AND change_id = $2"
    ))
    .bind(tenant.to_owned())
    .bind(change.to_owned())
    .fetch_optional(&mut *conn)
    .await?;
    let Some(row) = row else { return Ok(None) };
    sqlx::query("DELETE FROM worker_settings_writes WHERE tenant_id = $1 AND change_id = $2")
        .bind(tenant.to_owned())
        .bind(change.to_owned())
        .execute(conn)
        .await?;
    decode(&row).map(Some)
}

fn setting_of(row: &AnyRow) -> Result<Setting, sqlx::Error> {
    let setting: String = row.try_get("setting")?;
    let unknown = || sqlx::Error::Decode("a change has an unknown setting".into());
    Setting::parse(&setting).ok_or_else(unknown)
}

/// The value before or after, `end`, in `row`.
fn value_of(row: &AnyRow, end: &str) -> Result<Value, sqlx::Error> {
    Ok(Value {
        value: row.try_get(&*format!("{end}_value"))?,
        above_limit: row.try_get(&*format!("{end}_above_limit"))?,
    })
}

fn change_of(row: &AnyRow) -> Result<Change, sqlx::Error> {
    Ok(Change {
        id: row.try_get("id")?,
        project: row.try_get("project")?,
        setting: setting_of(row)?,
        old: value_of(row, "old")?,
        new: value_of(row, "new")?,
        reverts: row.try_get("reverts")?,
        coordinator: row.try_get("coordinator")?,
        by: row.try_get("by_user")?,
        reason: row.try_get("reason")?,
        at: row.try_get("at")?,
    })
}

fn decode(row: &AnyRow) -> Result<Write, sqlx::Error> {
    Ok(Write {
        change: row.try_get("change_id")?,
        project: row.try_get("project")?,
        setting: setting_of(row)?,
        proposal: row.try_get("proposal")?,
        reverts: row.try_get("reverts")?,
        by: (row.try_get("by_user")?, row.try_get("by_name")?),
        old: value_of(row, "old")?,
        new: value_of(row, "new")?,
        at: row.try_get("at")?,
    })
}
