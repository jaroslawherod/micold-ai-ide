//! The evidence of the workers and what a worker's row keeps of its size and failures (#2996,
//! migration 0040), over the SQL store. One transaction stores what one look at a worker found:
//! the records, the row's columns and the message to its coordinator.

use std::collections::BTreeMap;
use std::sync::Arc;

use micold_core::coordination::message::{NewMessage, StoredMessage};
use micold_core::coordination::worker_pod::WorkerRecord;
use micold_core::coordination::worker_settings_view::LastChange;
use micold_core::coordination::worker_tuning::{
    EvidenceKind, EvidenceRecord, Found, Health, Sighting, KEPT_SECS,
};
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::StoreError;
use sqlx::any::AnyRow;
use sqlx::{AnyConnection, Row as _};

use crate::platform::store::StoreHandle;

const COLUMNS: &str = "id, project, coordinator, unit, task, kind, measured, value_in_force, \
     exit_code, count, first_at, last_at, last_source";

/// A message about a failure, stored unless an earlier one that says the same is unread (FR-005).
#[derive(Debug, Clone)]
pub struct Tell {
    /// The message.
    pub message: NewMessage,
    /// What the `request_id` of every message begins with that says the same of this worker.
    pub same: String,
}

/// The newest confirmed change of each setting of a project that ever had one, by the setting.
pub type LastChanges = BTreeMap<String, LastChange>;

/// The evidence of one tenant's workers.
pub struct SqlWorkerEvidenceStore {
    db: Arc<StoreHandle>,
    tenant: TenantId,
}

impl SqlWorkerEvidenceStore {
    /// The records of `tenant` in `db`.
    pub fn new(db: Arc<StoreHandle>, tenant: TenantId) -> Self {
        Self { db, tenant }
    }

    fn tenant(&self) -> String {
        self.tenant.as_str().to_owned()
    }

    /// The records of `project` that are kept at `now`, the newest first.
    pub fn of_project(&self, project: &str, now: i64) -> Result<Vec<EvidenceRecord>, StoreError> {
        self.db.run(async {
            sqlx::query(&format!(
                "SELECT {COLUMNS} FROM worker_evidence WHERE tenant_id = $1 AND project = $2 \
                 AND last_at > $3 ORDER BY last_at DESC, id"
            ))
            .bind(self.tenant())
            .bind(project.to_owned())
            .bind(now.saturating_sub(KEPT_SECS))
            .fetch_all(self.db.pool())
            .await?
            .iter()
            .map(decode)
            .collect()
        })
    }

    /// The newest confirmed change of each setting of `project`.
    pub fn last_changes(&self, project: &str) -> Result<LastChanges, StoreError> {
        self.db.run(async {
            let rows = sqlx::query(
                "SELECT setting, id, new_value, new_above_limit FROM worker_changes \
                 WHERE tenant_id = $1 AND project = $2 ORDER BY at, id",
            )
            .bind(self.tenant())
            .bind(project.to_owned())
            .fetch_all(self.db.pool())
            .await?;
            let mut all = LastChanges::new();
            for row in &rows {
                // A later row replaces an earlier one, but for the values.
                let last = all.entry(row.try_get("setting")?).or_default();
                last.id = row.try_get("id")?;
                last.value = row.try_get("new_value")?;
                last.above_limit = row.try_get("new_above_limit")?;
                last.wrote.extend(last.value.clone());
            }
            Ok(all)
        })
    }

    /// Delete the records that are kept no longer at `now`: how many there were.
    pub fn expire(&self, now: i64) -> Result<u64, StoreError> {
        self.db.run(async {
            sqlx::query("DELETE FROM worker_evidence WHERE tenant_id = $1 AND last_at <= $2")
                .bind(self.tenant())
                .bind(now.saturating_sub(KEPT_SECS))
                .execute(self.db.pool())
                .await
                .map(|done| done.rows_affected())
        })
    }

    /// What the row of `unit` keeps; `None` without a row.
    pub fn health(&self, unit: &str) -> Result<Option<Health>, StoreError> {
        self.db.run(async {
            sqlx::query(
                "SELECT failure, memory_peak, memory_peak_at, measurements FROM worker_pods \
                 WHERE tenant_id = $1 AND unit_id = $2",
            )
            .bind(self.tenant())
            .bind(unit.to_owned())
            .fetch_optional(self.db.pool())
            .await?
            .as_ref()
            .map(health_of)
            .transpose()
        })
    }

    /// Store what a look at `row`'s worker `found`, with what is to `tell`, at `now`: the messages
    /// that were stored, or `None`, and nothing stored, when the row is gone.
    pub fn record(
        &self,
        row: &WorkerRecord,
        found: &Found,
        tell: &[Tell],
        now: i64,
    ) -> Result<Option<Vec<StoredMessage>>, StoreError> {
        self.db.run(async {
            let tenant = self.tenant();
            let mut tx = self.db.begin_write().await?;
            if !keep_in(&mut tx, &tenant, &row.unit, &found.health).await? {
                return Ok(None);
            }
            for sighting in &found.sightings {
                see_in(&mut tx, &tenant, row, sighting).await?;
            }
            let mut told = Vec::new();
            for tell in tell {
                if !unread_in(&mut tx, &tenant, tell).await? {
                    let message = &tell.message;
                    told.extend(
                        super::messages_store::tell_in(&mut tx, &tenant, message, now).await?,
                    );
                }
            }
            tx.commit().await?;
            Ok(Some(told))
        })
    }
}

fn json(value: &impl serde::Serialize) -> Result<String, sqlx::Error> {
    serde_json::to_string(value).map_err(|e| sqlx::Error::Encode(e.into()))
}

/// Write `health` into the row of `unit`: whether there is one.
async fn keep_in(
    conn: &mut AnyConnection,
    tenant: &str,
    unit: &str,
    health: &Health,
) -> Result<bool, sqlx::Error> {
    let done = sqlx::query(
        "UPDATE worker_pods SET failure = $3, memory_peak = $4, memory_peak_at = $5, \
         measurements = $6 WHERE tenant_id = $1 AND unit_id = $2",
    )
    .bind(tenant.to_owned())
    .bind(unit.to_owned())
    .bind(health.failure.as_ref().map(json).transpose()?)
    .bind(
        health
            .memory_peak_mib
            .map(|n| i64::try_from(n).unwrap_or(i64::MAX)),
    )
    .bind(health.memory_peak_at)
    .bind(json(&health.measurements)?)
    .execute(conn)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// Count `sighting` in the record of `row`'s worker for it, which is made when there is none, or
/// only one whose time is over.
async fn see_in(
    conn: &mut AnyConnection,
    tenant: &str,
    row: &WorkerRecord,
    sighting: &Sighting,
) -> Result<(), sqlx::Error> {
    let stored = sqlx::query(&format!(
        "SELECT {COLUMNS} FROM worker_evidence \
         WHERE tenant_id = $1 AND unit = $2 AND kind = $3 AND value_in_force = $4"
    ))
    .bind(tenant.to_owned())
    .bind(row.unit.clone())
    .bind(sighting.kind.as_str())
    .bind(sighting.value_in_force.clone())
    .fetch_optional(&mut *conn)
    .await?
    .as_ref()
    .map(decode)
    .transpose()?;
    let next = match &stored {
        Some(known) if !known.is_over(sighting.at) => match known.repeated(sighting) {
            Some(next) => next,
            None => return Ok(()),
        },
        _ => EvidenceRecord::first(uuid::Uuid::new_v4().to_string(), row, sighting.clone()),
    };
    if let Some(known) = stored {
        sqlx::query("DELETE FROM worker_evidence WHERE tenant_id = $1 AND id = $2")
            .bind(tenant.to_owned())
            .bind(known.id)
            .execute(&mut *conn)
            .await?;
    }
    sqlx::query(&format!(
        "INSERT INTO worker_evidence (tenant_id, {COLUMNS}) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)"
    ))
    .bind(tenant.to_owned())
    .bind(next.id)
    .bind(next.project)
    .bind(next.coordinator)
    .bind(next.unit)
    .bind(next.task)
    .bind(next.last.kind.as_str())
    .bind(next.last.measured)
    .bind(next.last.value_in_force)
    .bind(next.last.exit_code.map(i64::from))
    .bind(i64::from(next.count))
    .bind(next.first_at)
    .bind(next.last.at)
    .bind(next.last.source)
    .execute(conn)
    .await
    .map(|_| ())
}

/// Whether the reader has not acknowledged a message that says the same as `tell`.
async fn unread_in(
    conn: &mut AnyConnection,
    tenant: &str,
    tell: &Tell,
) -> Result<bool, sqlx::Error> {
    let unread: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM messages m JOIN message_state s \
         ON s.tenant_id = m.tenant_id AND s.message_id = m.id \
         WHERE m.tenant_id = $1 AND m.coordinator_id = $2 AND s.acked_at IS NULL \
         AND substr(m.request_id, 1, CAST($3 AS INTEGER)) = $4",
    )
    .bind(tenant.to_owned())
    .bind(tell.message.coordinator.clone())
    .bind(i64::try_from(tell.same.chars().count()).unwrap_or(i64::MAX))
    .bind(tell.same.clone())
    .fetch_one(conn)
    .await?;
    Ok(unread > 0)
}

/// A column that a later release wrote in another form reads as nothing.
fn health_of(row: &AnyRow) -> Result<Health, sqlx::Error> {
    let text = |column: &str| row.try_get::<Option<String>, _>(column);
    let peak: Option<i64> = row.try_get("memory_peak")?;
    Ok(Health {
        failure: text("failure")?.and_then(|t| serde_json::from_str(&t).ok()),
        memory_peak_mib: peak.and_then(|n| u64::try_from(n).ok()),
        memory_peak_at: row.try_get("memory_peak_at")?,
        measurements: text("measurements")?
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default(),
    })
}

fn decode(row: &AnyRow) -> Result<EvidenceRecord, sqlx::Error> {
    let kind: String = row.try_get("kind")?;
    let whole = |column: &str| {
        let n: Option<i64> = row.try_get(column)?;
        Ok::<_, sqlx::Error>(n)
    };
    Ok(EvidenceRecord {
        id: row.try_get("id")?,
        project: row.try_get("project")?,
        coordinator: row.try_get("coordinator")?,
        unit: row.try_get("unit")?,
        task: row.try_get("task")?,
        count: whole("count")?.map_or(1, |n| u32::try_from(n).unwrap_or(u32::MAX)),
        first_at: row.try_get("first_at")?,
        last: Sighting {
            // One of a later release.
            kind: EvidenceKind::parse(&kind).unwrap_or(EvidenceKind::Unknown),
            measured: row.try_get("measured")?,
            value_in_force: row.try_get("value_in_force")?,
            exit_code: whole("exit_code")?.and_then(|n| i32::try_from(n).ok()),
            at: row.try_get("last_at")?,
            source: row.try_get("last_source")?,
        },
    })
}
