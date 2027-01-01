//! The coordinator runtime over the SQL store (#2460, migration 0019, data-model.md): one
//! `coordinator_runtime` row per coordinator this feature started or removed, and one
//! `coordinator_areas` row per daemon that holds the coordinator's state area; from migration
//! 0020 (M4), one `coordinator_area_backups` row per backed-up coordinator. M12a's
//! `coordinators` table is read through its foreign keys, never altered.

use std::sync::Arc;

use micold_core::coordination::coordinator_pod::{Placement, PodState};
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::StoreError;

use sqlx::any::AnyRow;
use sqlx::{AnyConnection, Row as _};

use crate::platform::store::StoreHandle;

/// A coordinator's runtime row: core's record, not serializable (SC-006).
pub use micold_core::coordination::coordinator_pod::PodRecord as RuntimeRow;

/// Whether a daemon's state area is there or waits to be removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AreaState {
    /// The area exists on the daemon.
    Present,
    /// Its removal is sent when the daemon next links (FR-020).
    RemovePending,
}

/// One daemon that holds a coordinator's state area.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AreaRow {
    /// The coordinator's id.
    pub coordinator: String,
    /// The daemon holding the area.
    pub daemon: String,
    /// Present, or removal pending.
    pub state: AreaState,
    /// When the row was written, unix seconds.
    pub created_at: i64,
}

/// The coordinator runtime of one tenant.
pub struct SqlCoordinatorRuntimeStore {
    db: Arc<StoreHandle>,
    tenant: TenantId,
    /// Woken on every write a client's coordinator list shows (#2778, FR-001): no poll.
    changed: Arc<tokio::sync::Notify>,
}

impl SqlCoordinatorRuntimeStore {
    /// The runtime rows of `tenant` in `db`.
    pub fn new(db: Arc<StoreHandle>, tenant: TenantId) -> Self {
        Self {
            db,
            tenant,
            changed: Arc::new(tokio::sync::Notify::new()),
        }
    }

    /// Woken after each runtime write and each coordinator change the service reports (#2778).
    pub fn changes(&self) -> Arc<tokio::sync::Notify> {
        Arc::clone(&self.changed)
    }

    fn woke<T>(&self, done: Result<T, StoreError>) -> Result<T, StoreError> {
        if done.is_ok() {
            self.changed.notify_waiters();
        }
        done
    }

    fn tenant(&self) -> String {
        self.tenant.as_str().to_owned()
    }

    /// Insert `row`, or replace the coordinator's row.
    pub fn put(&self, row: &RuntimeRow) -> Result<(), StoreError> {
        let sql = format!(
            "INSERT INTO coordinator_runtime (tenant_id, {RUNTIME_COLUMNS}) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14) \
             ON CONFLICT (tenant_id, coordinator_id) DO UPDATE SET \
             placement = excluded.placement, state = excluded.state, cause = excluded.cause, \
             cause_detail = excluded.cause_detail, instance = excluded.instance, \
             attempts = excluded.attempts, series_started_at = excluded.series_started_at, \
             running_since = excluded.running_since, session_id = excluded.session_id, \
             last_briefing = excluded.last_briefing, unlinked_since = excluded.unlinked_since, \
             updated_at = excluded.updated_at"
        );
        self.woke(self.db.run(async {
            self.bound(sqlx::query(&sql), row)
                .execute(self.db.pool())
                .await
                .map(|_| ())
        }))
    }

    /// Replace the coordinator's row with `row` only while the stored row is `expected` (#2460 M2
    /// review r1: a start task's write never undoes a removal, two restarts never both win):
    /// `false`, and nothing written, when it is in another state or absent.
    pub fn put_if(&self, row: &RuntimeRow, expected: PodState) -> Result<bool, StoreError> {
        self.woke(self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            let done = self
                .bound(
                    sqlx::query(
                        "UPDATE coordinator_runtime SET placement = $3, state = $4, cause = $5, \
                         cause_detail = $6, instance = $7, attempts = $8, series_started_at = $9, \
                         running_since = $10, session_id = $11, last_briefing = $12, \
                         unlinked_since = $13, updated_at = $14 \
                         WHERE tenant_id = $1 AND coordinator_id = $2 AND state = $15",
                    ),
                    row,
                )
                .bind(expected.as_str())
                .execute(&mut *tx)
                .await?
                .rows_affected()
                > 0;
            // In the same step, so that its name is free as soon as it is gone (#3032).
            if done && row.state == PodState::Removed {
                sqlx::query(
                    "UPDATE coordinators SET removed_at = $3 WHERE tenant_id = $1 AND id = $2",
                )
                .bind(self.tenant())
                .bind(row.coordinator.clone())
                .bind(row.updated_at)
                .execute(&mut *tx)
                .await?;
            }
            tx.commit().await?;
            Ok(done)
        }))
    }

    /// Put the coordinator's row in `removing`, every other field kept as stored (#2460 T030: an
    /// instance a start task recorded a moment before is never written over, so the removal finds
    /// it): `false` when it has no row or is already `removed`.
    pub fn mark_removing(&self, coordinator: &str, now: i64) -> Result<bool, StoreError> {
        self.woke(self.db.run(async {
            let mut conn = self.db.pool().acquire().await?;
            mark_removing_in(&mut conn, self.tenant.as_str(), coordinator, now).await
        }))
    }

    /// Clear the coordinator's `unlinked_since` only while its row is `expected`, every other
    /// field kept as stored (#2460 M3 review r3 A F1: the boot clear never writes over a hook's
    /// newer session or briefing): `false` when it has no row or is in another state.
    pub fn clear_unlinked_since(
        &self,
        coordinator: &str,
        expected: PodState,
    ) -> Result<bool, StoreError> {
        self.db.run(async {
            sqlx::query(
                "UPDATE coordinator_runtime SET unlinked_since = NULL \
                 WHERE tenant_id = $1 AND coordinator_id = $2 AND state = $3",
            )
            .bind(self.tenant())
            .bind(coordinator.to_owned())
            .bind(expected.as_str())
            .execute(self.db.pool())
            .await
            .map(|done| done.rows_affected() > 0)
        })
    }

    /// `query` with the tenant and `row`'s fields bound as `$1` to `$14`, in [`RUNTIME_COLUMNS`]'s
    /// order.
    fn bound<'q>(
        &self,
        query: sqlx::query::Query<'q, sqlx::Any, sqlx::any::AnyArguments<'q>>,
        row: &RuntimeRow,
    ) -> sqlx::query::Query<'q, sqlx::Any, sqlx::any::AnyArguments<'q>> {
        query
            .bind(self.tenant())
            .bind(row.coordinator.clone())
            .bind(row.placement.as_str())
            .bind(row.state.as_str())
            .bind(row.cause.clone())
            .bind(row.cause_detail.clone())
            .bind(row.instance.clone())
            .bind(i64::from(row.attempts))
            .bind(row.series_started_at)
            .bind(row.running_since)
            .bind(row.session.clone())
            .bind(row.last_briefing.clone())
            .bind(row.unlinked_since)
            .bind(row.updated_at)
    }

    /// The coordinator's row, if it has one.
    pub fn get(&self, coordinator: &str) -> Result<Option<RuntimeRow>, StoreError> {
        let row = self.db.run(async {
            sqlx::query(&format!(
                "SELECT {RUNTIME_COLUMNS} FROM coordinator_runtime \
                 WHERE tenant_id = $1 AND coordinator_id = $2"
            ))
            .bind(self.tenant())
            .bind(coordinator.to_owned())
            .fetch_optional(self.db.pool())
            .await
        })?;
        row.map(|row| self.decode(&row)).transpose()
    }

    /// The row of the dedicated coordinator whose current instance is `daemon` (#2460 R8,
    /// FR-015), if any: its units are its own and its provisioned row is not the owner's to touch.
    /// A removing or removed coordinator owns no daemon: its pod is the owner's again.
    pub fn dedicated_on(&self, daemon: &str) -> Result<Option<RuntimeRow>, StoreError> {
        let row = self.db.run(async {
            sqlx::query(&format!(
                "SELECT {RUNTIME_COLUMNS} FROM coordinator_runtime \
                 WHERE tenant_id = $1 AND instance = $2 AND placement = 'dedicated' \
                 AND state NOT IN ('removing', 'removed')"
            ))
            .bind(self.tenant())
            .bind(daemon.to_owned())
            .fetch_optional(self.db.pool())
            .await
        })?;
        row.map(|row| self.decode(&row)).transpose()
    }

    /// Every dedicated coordinator not yet removed, for the reconcile on start (FR-014).
    pub fn dedicated_live(&self) -> Result<Vec<RuntimeRow>, StoreError> {
        self.live_where(" AND placement = 'dedicated'")
    }

    /// Every coordinator not yet removed, of either placement: the one whose session made a call
    /// is found among them (#2778 M2).
    pub fn live(&self) -> Result<Vec<RuntimeRow>, StoreError> {
        self.live_where("")
    }

    fn live_where(&self, filter: &str) -> Result<Vec<RuntimeRow>, StoreError> {
        let rows = self.db.run(async {
            sqlx::query(&format!(
                "SELECT {RUNTIME_COLUMNS} FROM coordinator_runtime \
                 WHERE tenant_id = $1 AND state <> 'removed'{filter} \
                 ORDER BY coordinator_id"
            ))
            .bind(self.tenant())
            .fetch_all(self.db.pool())
            .await
        })?;
        rows.iter().map(|row| self.decode(row)).collect()
    }

    fn decode(&self, row: &AnyRow) -> Result<RuntimeRow, StoreError> {
        runtime_row(row).map_err(|_| self.db.corrupt("a coordinator runtime row"))
    }

    /// Insert `area`, or replace the state of the same coordinator and daemon.
    pub fn put_area(&self, area: &AreaRow) -> Result<(), StoreError> {
        self.db.run(async {
            sqlx::query(
                "INSERT INTO coordinator_areas \
                 (tenant_id, coordinator_id, daemon_id, state, created_at) \
                 VALUES ($1, $2, $3, $4, $5) \
                 ON CONFLICT (tenant_id, coordinator_id, daemon_id) DO UPDATE SET \
                 state = excluded.state",
            )
            .bind(self.tenant())
            .bind(area.coordinator.clone())
            .bind(area.daemon.clone())
            .bind(area.state.as_str())
            .bind(area.created_at)
            .execute(self.db.pool())
            .await
            .map(|_| ())
        })
    }

    /// The coordinator's areas, by daemon.
    pub fn areas_of(&self, coordinator: &str) -> Result<Vec<AreaRow>, StoreError> {
        self.areas("coordinator_id = $2 ORDER BY daemon_id", coordinator)
    }

    /// The areas whose removal waits for `daemon` to link, by coordinator.
    pub fn pending_on(&self, daemon: &str) -> Result<Vec<AreaRow>, StoreError> {
        self.areas(
            "daemon_id = $2 AND state = 'remove_pending' ORDER BY coordinator_id",
            daemon,
        )
    }

    /// The tenant's areas matching `filter`, whose one parameter is `value`.
    fn areas(&self, filter: &str, value: &str) -> Result<Vec<AreaRow>, StoreError> {
        let rows: Vec<(String, String, String, i64)> = self.db.run(async {
            sqlx::query_as(&format!(
                "SELECT coordinator_id, daemon_id, state, created_at FROM coordinator_areas \
                 WHERE tenant_id = $1 AND {filter}"
            ))
            .bind(self.tenant())
            .bind(value.to_owned())
            .fetch_all(self.db.pool())
            .await
        })?;
        rows.into_iter()
            .map(|(coordinator, daemon, state, created_at)| {
                Ok(AreaRow {
                    coordinator,
                    daemon,
                    state: AreaState::parse(&state)
                        .ok_or_else(|| self.db.corrupt("a coordinator area state"))?,
                    created_at,
                })
            })
            .collect()
    }

    /// Forget the coordinator's area on `daemon`; nothing when there is none.
    pub fn delete_area(&self, coordinator: &str, daemon: &str) -> Result<(), StoreError> {
        self.db.run(async {
            sqlx::query(
                "DELETE FROM coordinator_areas \
                 WHERE tenant_id = $1 AND coordinator_id = $2 AND daemon_id = $3",
            )
            .bind(self.tenant())
            .bind(coordinator.to_owned())
            .bind(daemon.to_owned())
            .execute(self.db.pool())
            .await
            .map(|_| ())
        })
    }
}

/// The backup's cause after an over-cap notice (FR-023): the stored bundle is out of date.
pub const BACKUP_OVER_CAP: &str = "coordinator.backup.over_cap";

/// The backup's cause after a failed restore (FR-024, M5): only a later successful restore clears
/// it, not a later bundle.
pub const BACKUP_RESTORE_FAILED: &str = "coordinator.backup.restore_failed";

/// A coordinator's stored area backup, its bytes included (#2460 M4, migration 0020).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupRow {
    /// The coordinator's id.
    pub coordinator: String,
    /// The `state` commit of the bundle.
    pub head: String,
    /// The bundle's size in bytes.
    pub size: u64,
    /// The bundle.
    pub bundle: Vec<u8>,
    /// When it arrived, unix seconds.
    pub received_at: i64,
}

/// What a client may see of a stored backup: never its bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupInfo {
    /// The `state` commit of the stored bundle.
    pub head: String,
    /// Its size in bytes.
    pub size: u64,
    /// When it arrived, unix seconds.
    pub received_at: i64,
    /// Why it is out of date, if it is.
    pub cause: Option<String>,
}

/// The condition under which daemon `$3` may write coordinator `$2`'s backup (FR-023): it is the
/// daemon of the coordinator's current dedicated instance and the coordinator is not being removed.
const CURRENT_INSTANCE: &str = "EXISTS (SELECT 1 FROM coordinator_runtime r \
     WHERE r.tenant_id = $1 AND r.coordinator_id = $2 AND r.instance = $3 \
     AND r.placement = 'dedicated' AND r.state NOT IN ('removing', 'removed'))";

impl SqlCoordinatorRuntimeStore {
    /// Store `row` as the coordinator's backup, replacing the previous one, only when `daemon` is
    /// the daemon of its current dedicated instance (FR-023): `false`, and nothing written, else.
    /// An over-cap cause is cleared; a failed restore's is kept (FR-024).
    pub fn put_backup_from(
        &self,
        daemon: &str,
        row: &BackupRow,
        now: i64,
    ) -> Result<bool, StoreError> {
        let sql = format!(
            "INSERT INTO coordinator_area_backups \
             (tenant_id, coordinator_id, head, size, bundle, received_at, cause, updated_at) \
             SELECT $1, $2, $4, $5, $6, $7, NULL, $8 WHERE {CURRENT_INSTANCE} \
             ON CONFLICT (tenant_id, coordinator_id) DO UPDATE SET \
             head = excluded.head, size = excluded.size, bundle = excluded.bundle, \
             received_at = excluded.received_at, updated_at = excluded.updated_at, \
             cause = CASE WHEN coordinator_area_backups.cause = '{BACKUP_RESTORE_FAILED}' \
             THEN coordinator_area_backups.cause ELSE NULL END"
        );
        self.db.run(async {
            sqlx::query(&sql)
                .bind(self.tenant())
                .bind(row.coordinator.clone())
                .bind(daemon.to_owned())
                .bind(row.head.clone())
                .bind(i64::try_from(row.size).unwrap_or(i64::MAX))
                .bind(row.bundle.clone())
                .bind(row.received_at)
                .bind(now)
                .execute(self.db.pool())
                .await
                .map(|done| done.rows_affected() > 0)
        })
    }

    /// Mark the coordinator's stored backup out of date after `daemon`'s over-cap notice, its
    /// bytes kept (FR-023), on the same condition as [`Self::put_backup_from`]: `false` when
    /// nothing was marked (no stored backup, another daemon, or a failed restore's cause).
    pub fn mark_over_cap_from(
        &self,
        daemon: &str,
        coordinator: &str,
        now: i64,
    ) -> Result<bool, StoreError> {
        let sql = format!(
            "UPDATE coordinator_area_backups SET cause = '{BACKUP_OVER_CAP}', updated_at = $4 \
             WHERE tenant_id = $1 AND coordinator_id = $2 \
             AND (cause IS NULL OR cause = '{BACKUP_OVER_CAP}') AND {CURRENT_INSTANCE}"
        );
        self.db.run(async {
            sqlx::query(&sql)
                .bind(self.tenant())
                .bind(coordinator.to_owned())
                .bind(daemon.to_owned())
                .bind(now)
                .execute(self.db.pool())
                .await
                .map(|done| done.rows_affected() > 0)
        })
    }

    /// Set or clear the coordinator's failed-restore cause (#2460 M5, FR-024): `failed` sets it
    /// over any cause; else only that cause is cleared, after a restore that worked. The bytes
    /// are kept either way. `false` when no row changed.
    pub fn set_restore_failed(
        &self,
        coordinator: &str,
        failed: bool,
        now: i64,
    ) -> Result<bool, StoreError> {
        let sql = if failed {
            format!(
                "UPDATE coordinator_area_backups SET cause = '{BACKUP_RESTORE_FAILED}', \
                 updated_at = $3 WHERE tenant_id = $1 AND coordinator_id = $2"
            )
        } else {
            format!(
                "UPDATE coordinator_area_backups SET cause = NULL, updated_at = $3 \
                 WHERE tenant_id = $1 AND coordinator_id = $2 AND cause = '{BACKUP_RESTORE_FAILED}'"
            )
        };
        self.db.run(async {
            sqlx::query(&sql)
                .bind(self.tenant())
                .bind(coordinator.to_owned())
                .bind(now)
                .execute(self.db.pool())
                .await
                .map(|done| done.rows_affected() > 0)
        })
    }

    /// The coordinator's stored backup with its bytes, if it has one.
    pub fn backup(&self, coordinator: &str) -> Result<Option<BackupRow>, StoreError> {
        let row: Option<(String, i64, Vec<u8>, i64)> = self.db.run(async {
            sqlx::query_as(
                "SELECT head, size, bundle, received_at FROM coordinator_area_backups \
                 WHERE tenant_id = $1 AND coordinator_id = $2",
            )
            .bind(self.tenant())
            .bind(coordinator.to_owned())
            .fetch_optional(self.db.pool())
            .await
        })?;
        Ok(row.map(|(head, size, bundle, received_at)| BackupRow {
            coordinator: coordinator.to_owned(),
            head,
            size: u64::try_from(size).unwrap_or_default(),
            bundle,
            received_at,
        }))
    }

    /// What a client sees of the coordinator's stored backup, read without its bytes.
    pub fn backup_info(&self, coordinator: &str) -> Result<Option<BackupInfo>, StoreError> {
        let row: Option<(String, i64, i64, Option<String>)> = self.db.run(async {
            sqlx::query_as(
                "SELECT head, size, received_at, cause FROM coordinator_area_backups \
                 WHERE tenant_id = $1 AND coordinator_id = $2",
            )
            .bind(self.tenant())
            .bind(coordinator.to_owned())
            .fetch_optional(self.db.pool())
            .await
        })?;
        Ok(row.map(|(head, size, received_at, cause)| BackupInfo {
            head,
            size: u64::try_from(size).unwrap_or_default(),
            received_at,
            cause,
        }))
    }

    /// Forget the coordinator's backup (FR-023, on removal); nothing when there is none.
    pub fn delete_backup(&self, coordinator: &str) -> Result<(), StoreError> {
        self.db.run(async {
            sqlx::query(
                "DELETE FROM coordinator_area_backups \
                 WHERE tenant_id = $1 AND coordinator_id = $2",
            )
            .bind(self.tenant())
            .bind(coordinator.to_owned())
            .execute(self.db.pool())
            .await
            .map(|_| ())
        })
    }
}

fn runtime_row(row: &AnyRow) -> Result<RuntimeRow, sqlx::Error> {
    let bad = |what: &str| sqlx::Error::Decode(format!("a coordinator runtime {what}").into());
    let placement: String = row.try_get("placement")?;
    let state: String = row.try_get("state")?;
    let attempts: i64 = row.try_get("attempts")?;
    Ok(RuntimeRow {
        coordinator: row.try_get("coordinator_id")?,
        placement: Placement::parse(&placement).ok_or_else(|| bad("placement"))?,
        state: PodState::parse(&state).ok_or_else(|| bad("state"))?,
        cause: row.try_get("cause")?,
        cause_detail: row.try_get("cause_detail")?,
        instance: row.try_get("instance")?,
        attempts: u32::try_from(attempts).unwrap_or(u32::MAX),
        series_started_at: row.try_get("series_started_at")?,
        running_since: row.try_get("running_since")?,
        session: row.try_get("session_id")?,
        last_briefing: row.try_get("last_briefing")?,
        unlinked_since: row.try_get("unlinked_since")?,
        updated_at: row.try_get("updated_at")?,
    })
}

/// Every row of `tenant`, in the caller's transaction.
pub(super) async fn runtime_rows_in(
    conn: &mut AnyConnection,
    tenant: &str,
) -> Result<Vec<RuntimeRow>, sqlx::Error> {
    sqlx::query(&format!(
        "SELECT {RUNTIME_COLUMNS} FROM coordinator_runtime WHERE tenant_id = $1 \
         ORDER BY coordinator_id"
    ))
    .bind(tenant.to_owned())
    .fetch_all(conn)
    .await?
    .iter()
    .map(runtime_row)
    .collect()
}

/// [`SqlCoordinatorRuntimeStore::mark_removing`] in the caller's transaction.
pub(super) async fn mark_removing_in(
    conn: &mut AnyConnection,
    tenant: &str,
    coordinator: &str,
    now: i64,
) -> Result<bool, sqlx::Error> {
    sqlx::query(
        "UPDATE coordinator_runtime SET state = 'removing', updated_at = $3 \
         WHERE tenant_id = $1 AND coordinator_id = $2 AND state <> 'removed'",
    )
    .bind(tenant.to_owned())
    .bind(coordinator.to_owned())
    .bind(now)
    .execute(conn)
    .await
    .map(|done| done.rows_affected() > 0)
}

const RUNTIME_COLUMNS: &str = "coordinator_id, placement, state, cause, cause_detail, instance, \
     attempts, series_started_at, running_since, session_id, last_briefing, unlinked_since, \
     updated_at";

impl AreaState {
    /// The stored text.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Present => "present",
            Self::RemovePending => "remove_pending",
        }
    }

    /// The state stored as `text`.
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "present" => Some(Self::Present),
            "remove_pending" => Some(Self::RemovePending),
            _ => None,
        }
    }
}
