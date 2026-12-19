//! The coordinator runtime over the SQL store (#2460, migration 0019, data-model.md): one
//! `coordinator_runtime` row per coordinator this feature started or removed, and one
//! `coordinator_areas` row per daemon that holds the coordinator's state area. M12a's
//! `coordinators` table is read through its foreign keys, never altered.

use std::sync::Arc;

use micold_core::orchestrator::coordinator_pod::{Placement, PodState};
use micold_core::orchestrator::{StoreError, TenantId};

use sqlx::any::AnyRow;
use sqlx::Row as _;

use super::StoreHandle;

/// A coordinator's runtime row. Not serializable: `instance` names a daemon (SC-006).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeRow {
    /// The coordinator's id.
    pub coordinator: String,
    /// Where its session runs.
    pub placement: Placement,
    /// How far it got.
    pub state: PodState,
    /// The last failure's cause key (`coordinator.pod.*`).
    pub cause: Option<String>,
    /// The cause in plain words; never a secret.
    pub cause_detail: Option<String>,
    /// The provisioned-daemon row of the current attempt.
    pub instance: Option<String>,
    /// Failed attempts in the current series.
    pub attempts: u32,
    /// When the current series began, unix seconds.
    pub series_started_at: i64,
    /// When it last became `running`.
    pub running_since: Option<i64>,
    /// Its session on the current daemon.
    pub session: Option<String>,
    /// The first prompt of the last started session.
    pub last_briefing: Option<String>,
    /// When the current daemon's link was first seen down.
    pub unlinked_since: Option<i64>,
    /// When the row last changed, unix seconds.
    pub updated_at: i64,
}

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
}

impl SqlCoordinatorRuntimeStore {
    /// The runtime rows of `tenant` in `db`.
    pub fn new(db: Arc<StoreHandle>, tenant: TenantId) -> Self {
        Self { db, tenant }
    }

    fn tenant(&self) -> String {
        self.tenant.as_str().to_owned()
    }

    /// Insert `row`, or replace the coordinator's row.
    pub fn put(&self, row: &RuntimeRow) -> Result<(), StoreError> {
        self.db.run(async {
            sqlx::query(&format!(
                "INSERT INTO coordinator_runtime (tenant_id, {RUNTIME_COLUMNS}) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14) \
                 ON CONFLICT (tenant_id, coordinator_id) DO UPDATE SET \
                 placement = excluded.placement, state = excluded.state, cause = excluded.cause, \
                 cause_detail = excluded.cause_detail, instance = excluded.instance, \
                 attempts = excluded.attempts, series_started_at = excluded.series_started_at, \
                 running_since = excluded.running_since, session_id = excluded.session_id, \
                 last_briefing = excluded.last_briefing, unlinked_since = excluded.unlinked_since, \
                 updated_at = excluded.updated_at"
            ))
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
            .execute(self.db.pool())
            .await
            .map(|_| ())
        })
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
        row.map(|row| self.runtime_row(&row)).transpose()
    }

    fn runtime_row(&self, row: &AnyRow) -> Result<RuntimeRow, StoreError> {
        let corrupt = |_| self.db.corrupt("a coordinator runtime row");
        let placement: String = row.try_get("placement").map_err(corrupt)?;
        let state: String = row.try_get("state").map_err(corrupt)?;
        let attempts: i64 = row.try_get("attempts").map_err(corrupt)?;
        Ok(RuntimeRow {
            coordinator: row.try_get("coordinator_id").map_err(corrupt)?,
            placement: Placement::parse(&placement)
                .ok_or_else(|| self.db.corrupt("a coordinator runtime placement"))?,
            state: PodState::parse(&state)
                .ok_or_else(|| self.db.corrupt("a coordinator runtime state"))?,
            cause: row.try_get("cause").map_err(corrupt)?,
            cause_detail: row.try_get("cause_detail").map_err(corrupt)?,
            instance: row.try_get("instance").map_err(corrupt)?,
            attempts: u32::try_from(attempts).unwrap_or(u32::MAX),
            series_started_at: row.try_get("series_started_at").map_err(corrupt)?,
            running_since: row.try_get("running_since").map_err(corrupt)?,
            session: row.try_get("session_id").map_err(corrupt)?,
            last_briefing: row.try_get("last_briefing").map_err(corrupt)?,
            unlinked_since: row.try_get("unlinked_since").map_err(corrupt)?,
            updated_at: row.try_get("updated_at").map_err(corrupt)?,
        })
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
