//! The evidence of the workers and what a worker's row keeps of its size and failures (#2996,
//! migrations 0040 and 0043), over the SQL store. One transaction stores what one look at a worker found:
//! the records, the row's columns, the messages to its coordinator and what the worker reported of
//! the project's settings (migration 0042).

use std::collections::BTreeMap;
use std::sync::Arc;

use micold_core::coordination::message::{NewMessage, StoredMessage};
use micold_core::coordination::worker_pod::WorkerRecord;
use micold_core::coordination::worker_settings_view::{LastChange, Setting};
use micold_core::coordination::worker_tuning::{
    EvidenceKind, EvidenceRecord, Found, Health, Sighting, KEPT_SECS,
};
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::StoreError;
use micold_core::fleet::worker_report::{NotInEffectCause, ScriptReport, WorkerReport};
use sqlx::any::AnyRow;
use sqlx::{AnyConnection, Row as _};

use crate::platform::store::StoreHandle;

const COLUMNS: &str = "id, project, coordinator, unit, task, kind, measured, value_in_force, \
     exit_code, count, first_at, last_at, last_source, request_in_force";

/// A message about a failure, stored unless an earlier one that says the same is unread (FR-005).
#[derive(Debug, Clone)]
pub struct Tell {
    /// The message.
    pub message: NewMessage,
    /// When it is not to be told again.
    pub unless: Unless,
}

/// What keeps a message from being stored.
#[derive(Debug, Clone)]
pub enum Unless {
    /// One of this worker is unread that says the same: its `request_id` begins with this.
    Unread(String),
    /// The coordinator was told of the project's script with this hash (FR-021).
    ScriptTold(String),
}

/// What a worker with the values in force says of one of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingReport {
    /// The setting's name.
    pub setting: String,
    /// The hash of its value.
    pub value_hash: String,
    /// The run of the script.
    pub script: Option<ScriptReport>,
    /// Why the sessions do not have the value.
    pub because: Option<NotInEffectCause>,
}

/// The newest reports of the workers of a project, by the setting.
pub type SettingReports = BTreeMap<String, SettingReport>;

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
                "SELECT failure, memory_peak, memory_peak_at, measurements, script_result, \
                 not_in_effect FROM worker_pods \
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

    /// What the workers of `project` reported last of its settings.
    pub fn reports(&self, project: &str) -> Result<SettingReports, StoreError> {
        self.db.run(async {
            sqlx::query(
                "SELECT setting, value_hash, script_result, because FROM worker_setting_reports \
                 WHERE tenant_id = $1 AND project = $2",
            )
            .bind(self.tenant())
            .bind(project.to_owned())
            .fetch_all(self.db.pool())
            .await?
            .iter()
            .map(|row| {
                let because: Option<String> = row.try_get("because")?;
                let report = SettingReport {
                    setting: row.try_get("setting")?,
                    value_hash: row.try_get("value_hash")?,
                    script: read_json(row, "script_result")?,
                    because: because.map(|word| {
                        serde_json::from_value(word.into()).unwrap_or(NotInEffectCause::Unknown)
                    }),
                };
                Ok((report.setting.clone(), report))
            })
            .collect()
        })
    }

    /// The script of `project` in the cluster is the one with the hash `script`: a failure of any
    /// other one is told again when that is in force once more.
    pub fn script_is(&self, project: &str, script: Option<&str>) -> Result<(), StoreError> {
        self.db.run(async {
            sqlx::query(
                "DELETE FROM worker_script_told \
                 WHERE tenant_id = $1 AND project = $2 AND script_hash <> $3",
            )
            .bind(self.tenant())
            .bind(project.to_owned())
            .bind(script.unwrap_or_default().to_owned())
            .execute(self.db.pool())
            .await
            .map(|_| ())
        })
    }

    /// Store what a look at `row`'s worker `found`, with what is to `tell`, at `now`: the messages
    /// that were stored, or `None`, and nothing stored, when the row is gone. `reports` is what the
    /// worker says of the project's settings, when it has the values in force.
    pub fn record(
        &self,
        row: &WorkerRecord,
        found: &Found,
        tell: &[Tell],
        reports: Option<&[SettingReport]>,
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
            report_in(&mut tx, &tenant, row, &found.health.report, reports, now).await?;
            let mut told = Vec::new();
            for tell in tell {
                let known = match &tell.unless {
                    Unless::Unread(same) => unread_in(&mut tx, &tenant, tell, same).await?,
                    Unless::ScriptTold(hash) => {
                        !script_told_in(&mut tx, &tenant, row, hash, now).await?
                    }
                };
                if !known {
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
         measurements = $6, script_result = $7, not_in_effect = $8 WHERE tenant_id = $1 AND unit_id = $2",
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
    .bind(health.report.script.as_ref().map(json).transpose()?)
    .bind(
        health
            .report
            .settings_source
            .as_ref()
            .map(|_| {
                json(&WorkerReport {
                    script: None,
                    ..health.report.clone()
                })
            })
            .transpose()?,
    )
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
         WHERE tenant_id = $1 AND unit = $2 AND kind = $3 AND value_in_force = $4 \
         AND request_in_force = $5"
    ))
    .bind(tenant.to_owned())
    .bind(row.unit.clone())
    .bind(sighting.kind.as_str())
    .bind(sighting.value_in_force.clone())
    .bind(sighting.request_in_force.clone().unwrap_or_default())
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
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)"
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
    .bind(next.last.request_in_force.unwrap_or_default())
    .execute(conn)
    .await
    .map(|_| ())
}

/// Remember that `row`'s coordinator is told of the script `hash`: whether that is news.
async fn script_told_in(
    conn: &mut AnyConnection,
    tenant: &str,
    row: &WorkerRecord,
    hash: &str,
    now: i64,
) -> Result<bool, sqlx::Error> {
    sqlx::query(
        "INSERT INTO worker_script_told (tenant_id, project, coordinator, script_hash, told_at) \
         VALUES ($1, $2, $3, $4, $5) ON CONFLICT DO NOTHING",
    )
    .bind(tenant.to_owned())
    .bind(row.project.clone())
    .bind(row.coordinator.clone())
    .bind(hash.to_owned())
    .bind(now)
    .execute(conn)
    .await
    .map(|done| done.rows_affected() == 1)
}

/// Keep `reports`, those of `row`'s worker in its report `whole`, in the place of what an earlier
/// worker said; `None` for a worker without the values in force. Before a session started there
/// nothing is known of the other settings.
async fn report_in(
    conn: &mut AnyConnection,
    tenant: &str,
    row: &WorkerRecord,
    whole: &WorkerReport,
    reports: Option<&[SettingReport]>,
    now: i64,
) -> Result<(), sqlx::Error> {
    let Some(reports) = reports else {
        return Ok(());
    };
    // The other settings than the script are listed only when they are not in effect.
    if whole.not_in_effect.is_some() {
        sqlx::query(
            "DELETE FROM worker_setting_reports \
             WHERE tenant_id = $1 AND project = $2 AND setting <> $3",
        )
        .bind(tenant.to_owned())
        .bind(row.project.clone())
        .bind(Setting::StartupScript.as_str())
        .execute(&mut *conn)
        .await?;
    }
    for report in reports {
        forget_report_in(conn, tenant, &row.project, &report.setting).await?;
        let because = report.because.map(serde_json::to_value).transpose();
        let because = because.map_err(|e| sqlx::Error::Encode(e.into()))?;
        sqlx::query(
            "INSERT INTO worker_setting_reports (tenant_id, project, setting, unit, value_hash, \
             reported_at, script_result, because) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(tenant.to_owned())
        .bind(row.project.clone())
        .bind(report.setting.clone())
        .bind(row.unit.clone())
        .bind(report.value_hash.clone())
        .bind(now)
        .bind(report.script.as_ref().map(json).transpose()?)
        .bind(
            because
                .as_ref()
                .and_then(|word| word.as_str())
                .map(str::to_owned),
        )
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// Forget what was said of `setting` of `project`, which changes.
pub(super) async fn forget_in(
    conn: &mut AnyConnection,
    tenant: &str,
    project: &str,
    setting: &Setting,
) -> Result<(), sqlx::Error> {
    if *setting == Setting::StartupScript {
        sqlx::query("DELETE FROM worker_script_told WHERE tenant_id = $1 AND project = $2")
            .bind(tenant.to_owned())
            .bind(project.to_owned())
            .execute(&mut *conn)
            .await?;
    }
    forget_report_in(conn, tenant, project, setting.as_str()).await
}

async fn forget_report_in(
    conn: &mut AnyConnection,
    tenant: &str,
    project: &str,
    setting: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "DELETE FROM worker_setting_reports WHERE tenant_id = $1 AND project = $2 AND setting = $3",
    )
    .bind(tenant.to_owned())
    .bind(project.to_owned())
    .bind(setting.to_owned())
    .execute(conn)
    .await
    .map(|_| ())
}

/// Whether the reader has not acknowledged a message that says the `same` as `tell`.
async fn unread_in(
    conn: &mut AnyConnection,
    tenant: &str,
    tell: &Tell,
    same: &str,
) -> Result<bool, sqlx::Error> {
    let unread: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM messages m JOIN message_state s \
         ON s.tenant_id = m.tenant_id AND s.message_id = m.id \
         WHERE m.tenant_id = $1 AND m.coordinator_id = $2 AND s.acked_at IS NULL \
         AND substr(m.request_id, 1, CAST($3 AS INTEGER)) = $4",
    )
    .bind(tenant.to_owned())
    .bind(tell.message.coordinator.clone())
    .bind(i64::try_from(same.chars().count()).unwrap_or(i64::MAX))
    .bind(same.to_owned())
    .fetch_one(conn)
    .await?;
    Ok(unread > 0)
}

/// A column that a later release wrote in another form reads as nothing.
fn read_json<T: serde::de::DeserializeOwned>(
    row: &AnyRow,
    column: &str,
) -> Result<Option<T>, sqlx::Error> {
    let text: Option<String> = row.try_get(column)?;
    Ok(text.and_then(|text| serde_json::from_str(&text).ok()))
}

fn health_of(row: &AnyRow) -> Result<Health, sqlx::Error> {
    let peak: Option<i64> = row.try_get("memory_peak")?;
    Ok(Health {
        failure: read_json(row, "failure")?,
        memory_peak_mib: peak.and_then(|n| u64::try_from(n).ok()),
        memory_peak_at: row.try_get("memory_peak_at")?,
        measurements: read_json(row, "measurements")?.unwrap_or_default(),
        report: WorkerReport {
            script: read_json(row, "script_result")?,
            ..read_json(row, "not_in_effect")?.unwrap_or_default()
        },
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
            // Empty when it was the limit, or in a record from before it was kept.
            request_in_force: Some(row.try_get("request_in_force")?)
                .filter(|r: &String| !r.is_empty()),
            exit_code: whole("exit_code")?.and_then(|n| i32::try_from(n).ok()),
            at: row.try_get("last_at")?,
            source: row.try_get("last_source")?,
        },
    })
}
