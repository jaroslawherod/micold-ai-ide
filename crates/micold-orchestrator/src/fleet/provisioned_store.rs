//! The orchestrator's provisioned daemon rows and their start attempts over the SQL store (#1957,
//! migration 0016). Settings, state and failure are JSON of the core types; no secret value reaches
//! a statement.

use std::sync::Arc;

use micold_core::fleet::provisioning::{
    FailureRecord, KindSettings, ProvisionKind, ProvisionState,
};
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::StoreError;
use sqlx::any::AnyRow;
use sqlx::{AnyConnection, Row as _};

use crate::platform::store::{to_i64, to_u64, StoreHandle};

/// How many attempts of one daemon are kept; older ones are deleted as a newer one is saved.
pub const ATTEMPTS_KEPT: usize = 5;

/// What the owner last asked of a daemon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Desired {
    /// Asked to run.
    Running,
    /// Asked to stop.
    Stopped,
}

impl Desired {
    fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Stopped => "stopped",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        match text {
            "running" => Some(Self::Running),
            "stopped" => Some(Self::Stopped),
            _ => None,
        }
    }
}

/// Whom a daemon was made for (#2915): its pod's resources and how long it waits for room.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MadeFor {
    /// The owner added it.
    Owner,
    /// A coordinator runs in it.
    Coordinator,
    /// One worker of a coordinator runs in it.
    Worker {
        /// The coordinator's id.
        coordinator: String,
    },
}

/// One `provisioned_daemons` row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProvisionedRow {
    /// The id the daemon enrolls under.
    pub id: String,
    /// Its name, unique per tenant.
    pub name: String,
    /// Its kind.
    pub kind: ProvisionKind,
    /// The kind's settings.
    pub settings: KindSettings,
    /// Whom it was made for.
    pub made_for: MadeFor,
    /// What the owner last asked.
    pub desired: Desired,
    /// The last known state.
    pub state: ProvisionState,
    /// The counter of start attempts.
    pub attempt: u64,
    /// The last failed attempt.
    pub failure: Option<FailureRecord>,
    /// The pod name the orchestrator created.
    pub target_ref: Option<String>,
    /// The owner's user id.
    pub created_by: String,
    /// Unix seconds.
    pub created_at: u64,
    /// Unix seconds.
    pub updated_at: u64,
}

impl ProvisionedRow {
    /// The row of daemon `id`, added for the owner by `created_by` at `now` and not started.
    pub fn added(
        id: String,
        name: String,
        settings: KindSettings,
        created_by: &str,
        now: u64,
    ) -> Self {
        Self {
            id,
            name,
            kind: settings.kind(),
            settings,
            made_for: MadeFor::Owner,
            desired: Desired::Stopped,
            state: ProvisionState::Stopped,
            attempt: 0,
            failure: None,
            target_ref: None,
            created_by: created_by.to_owned(),
            created_at: now,
            updated_at: now,
        }
    }
}

/// What [`SqlProvisionedStore::insert`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Insert {
    /// The row was stored.
    Inserted,
    /// The name (or the id) is in use; nothing changed.
    NameTaken {
        /// The daemon that holds the name.
        existing_id: String,
    },
}

/// One `provision_attempts` row; `steps` and `created_resources` are JSON.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttemptRow {
    /// The attempt number.
    pub attempt: u64,
    /// Unix seconds.
    pub started_at: u64,
    /// Unix seconds, once it ended.
    pub finished_at: Option<u64>,
    /// The ordered steps, as JSON.
    pub steps: String,
    /// The last install lines, redacted.
    pub output_tail: String,
    /// What the attempt created, as JSON: rollback reads and clears it.
    pub created_resources: String,
    /// `running`, `ok`, `failed`, `cancelled` or `interrupted`.
    pub outcome: String,
}

/// The provisioned daemon rows of one tenant.
pub struct SqlProvisionedStore {
    db: Arc<StoreHandle>,
    tenant: TenantId,
}

const COLUMNS: &str = "id, name, kind, settings, desired, state, attempt, failure, target_ref, \
                       created_by, created_at, updated_at, role, parent";

impl SqlProvisionedStore {
    /// The rows of `tenant` in `db`.
    pub fn new(db: Arc<StoreHandle>, tenant: TenantId) -> Self {
        Self { db, tenant }
    }

    fn tenant(&self) -> String {
        self.tenant.as_str().to_owned()
    }

    fn json<T: serde::Serialize>(&self, value: &T) -> Result<String, StoreError> {
        serde_json::to_string(value).map_err(|e| self.db.corrupt(e.to_string()))
    }

    fn decode(&self, row: &AnyRow) -> Result<ProvisionedRow, StoreError> {
        let bad = |what: &str| self.db.corrupt(format!("a provisioned daemon's {what}"));
        let read = || -> Result<_, sqlx::Error> {
            Ok((
                row.try_get::<String, _>("kind")?,
                row.try_get::<String, _>("settings")?,
                row.try_get::<String, _>("desired")?,
                row.try_get::<String, _>("state")?,
                row.try_get::<Option<String>, _>("failure")?,
            ))
        };
        let (kind, settings, desired, state, failure) =
            read().map_err(|e| self.db.map_error(&e))?;
        let number = |name: &str| -> Result<i64, StoreError> {
            row.try_get(name).map_err(|e| self.db.map_error(&e))
        };
        let text = |name: &str| -> Result<String, StoreError> {
            row.try_get(name).map_err(|e| self.db.map_error(&e))
        };
        let optional = |name: &str| -> Result<Option<String>, StoreError> {
            row.try_get(name).map_err(|e| self.db.map_error(&e))
        };
        let made_for = match (optional("role")?.as_deref(), optional("parent")?) {
            (None, _) => MadeFor::Owner,
            (Some("coordinator"), _) => MadeFor::Coordinator,
            (Some("worker"), Some(coordinator)) => MadeFor::Worker { coordinator },
            _ => return Err(bad("role")),
        };
        Ok(ProvisionedRow {
            made_for,
            id: text("id")?,
            name: text("name")?,
            kind: ProvisionKind::parse(&kind).ok_or_else(|| bad("kind"))?,
            settings: serde_json::from_str(&settings).map_err(|_| bad("settings"))?,
            desired: Desired::parse(&desired).ok_or_else(|| bad("desired"))?,
            state: serde_json::from_str(&state).map_err(|_| bad("state"))?,
            attempt: to_u64(number("attempt")?),
            failure: failure
                .map(|f| serde_json::from_str(&f).map_err(|_| bad("failure")))
                .transpose()?,
            target_ref: row
                .try_get("target_ref")
                .map_err(|e| self.db.map_error(&e))?,
            created_by: text("created_by")?,
            created_at: to_u64(number("created_at")?),
            updated_at: to_u64(number("updated_at")?),
        })
    }

    /// Every daemon, in name order.
    pub fn list(&self) -> Result<Vec<ProvisionedRow>, StoreError> {
        self.db.run(async {
            let mut conn = self.db.pool().acquire().await?;
            self.list_in(&mut conn).await
        })
    }

    /// [`Self::list`] in the caller's transaction.
    pub(crate) async fn list_in(
        &self,
        conn: &mut AnyConnection,
    ) -> Result<Vec<ProvisionedRow>, sqlx::Error> {
        sqlx::query(&format!(
            "SELECT {COLUMNS} FROM provisioned_daemons WHERE tenant_id = $1 ORDER BY name, id"
        ))
        .bind(self.tenant())
        .fetch_all(conn)
        .await?
        .iter()
        .map(|row| {
            self.decode(row)
                .map_err(|e| sqlx::Error::Decode(Box::new(e)))
        })
        .collect()
    }

    /// Daemon `id`, or `None`.
    pub fn get(&self, id: &str) -> Result<Option<ProvisionedRow>, StoreError> {
        let row = self.db.run(
            sqlx::query(&format!(
                "SELECT {COLUMNS} FROM provisioned_daemons WHERE tenant_id = $1 AND id = $2"
            ))
            .bind(self.tenant())
            .bind(id.to_owned())
            .fetch_optional(self.db.pool()),
        )?;
        row.as_ref().map(|row| self.decode(row)).transpose()
    }

    /// Store `row`; when its name is taken nothing changes and the holder is named.
    pub fn insert(&self, row: &ProvisionedRow) -> Result<Insert, StoreError> {
        let settings = self.json(&row.settings)?;
        let state = self.json(&row.state)?;
        let failure = row.failure.as_ref().map(|f| self.json(f)).transpose()?;
        let (role, parent) = match &row.made_for {
            MadeFor::Owner => (None, None),
            MadeFor::Coordinator => (Some("coordinator".to_owned()), None),
            MadeFor::Worker { coordinator } => {
                (Some("worker".to_owned()), Some(coordinator.clone()))
            }
        };
        self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            let holder: Option<String> = sqlx::query_scalar(
                "SELECT id FROM provisioned_daemons WHERE tenant_id = $1 AND name = $2",
            )
            .bind(self.tenant())
            .bind(row.name.clone())
            .fetch_optional(&mut *tx)
            .await?;
            if let Some(existing_id) = holder {
                return Ok(Insert::NameTaken { existing_id });
            }
            sqlx::query(&format!(
                "INSERT INTO provisioned_daemons (tenant_id, {COLUMNS}) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)"
            ))
            .bind(self.tenant())
            .bind(row.id.clone())
            .bind(row.name.clone())
            .bind(row.kind.as_str().to_owned())
            .bind(settings)
            .bind(row.desired.as_str().to_owned())
            .bind(state)
            .bind(to_i64(row.attempt))
            .bind(failure)
            .bind(row.target_ref.clone())
            .bind(row.created_by.clone())
            .bind(to_i64(row.created_at))
            .bind(to_i64(row.updated_at))
            .bind(role)
            .bind(parent)
            .execute(&mut *tx)
            .await?;
            tx.commit().await?;
            Ok(Insert::Inserted)
        })
    }

    /// One UPDATE of `set` (columns after `updated_at = $1`) on daemon `id`; whether a row matched.
    fn update(
        &self,
        set: &str,
        at: u64,
        binds: Vec<Option<String>>,
        id: &str,
    ) -> Result<bool, StoreError> {
        let first = binds.len() + 2;
        let sql = format!(
            "UPDATE provisioned_daemons SET updated_at = $1, {set} \
             WHERE tenant_id = ${first} AND id = ${}",
            first + 1
        );
        self.db.run(async {
            let mut query = sqlx::query(&sql).bind(to_i64(at));
            for bind in binds {
                query = query.bind(bind);
            }
            let done = query
                .bind(self.tenant())
                .bind(id.to_owned())
                .execute(self.db.pool())
                .await?;
            Ok(done.rows_affected() > 0)
        })
    }

    /// Set the state and the last failure of daemon `id`; `false` when there is none.
    pub fn set_state(
        &self,
        id: &str,
        state: &ProvisionState,
        failure: Option<&FailureRecord>,
        at: u64,
    ) -> Result<bool, StoreError> {
        let state = self.json(state)?;
        let failure = failure.map(|f| self.json(f)).transpose()?;
        self.update(
            "state = $2, failure = $3",
            at,
            vec![Some(state), failure],
            id,
        )
    }

    /// Replace the settings of daemon `id`; `false` when there is none.
    pub fn set_settings(
        &self,
        id: &str,
        settings: &KindSettings,
        at: u64,
    ) -> Result<bool, StoreError> {
        let settings = self.json(settings)?;
        self.update("settings = $2", at, vec![Some(settings)], id)
    }

    /// Set what the owner last asked of daemon `id`.
    pub fn set_desired(&self, id: &str, desired: Desired, at: u64) -> Result<bool, StoreError> {
        self.update(
            "desired = $2",
            at,
            vec![Some(desired.as_str().to_owned())],
            id,
        )
    }

    /// Set what the orchestrator created for daemon `id`.
    pub fn set_target_ref(
        &self,
        id: &str,
        target_ref: Option<&str>,
        at: u64,
    ) -> Result<bool, StoreError> {
        self.update(
            "target_ref = $2",
            at,
            vec![target_ref.map(str::to_owned)],
            id,
        )
    }

    /// The compare-and-set of a start: when daemon `id` still holds `expected` attempts, make it
    /// `expected + 1` and answer that; `None` when another start won or there is no such daemon.
    pub fn claim_attempt(
        &self,
        id: &str,
        expected: u64,
        at: u64,
    ) -> Result<Option<u64>, StoreError> {
        let claimed = self.db.run(async {
            let done = sqlx::query(
                "UPDATE provisioned_daemons SET attempt = attempt + 1, updated_at = $1 \
                 WHERE tenant_id = $2 AND id = $3 AND attempt = $4",
            )
            .bind(to_i64(at))
            .bind(self.tenant())
            .bind(id.to_owned())
            .bind(to_i64(expected))
            .execute(self.db.pool())
            .await?;
            Ok(done.rows_affected() > 0)
        })?;
        Ok(claimed.then(|| expected + 1))
    }

    /// Give back attempt `claimed` of daemon `id` (#2689 FR-009: a start that failed because the
    /// listener is not running uses up no attempt); `false` when another claim came in between.
    pub fn release_attempt(&self, id: &str, claimed: u64, at: u64) -> Result<bool, StoreError> {
        self.db.run(async {
            let done = sqlx::query(
                "UPDATE provisioned_daemons SET attempt = attempt - 1, updated_at = $1 \
                 WHERE tenant_id = $2 AND id = $3 AND attempt = $4 AND attempt > 0",
            )
            .bind(to_i64(at))
            .bind(self.tenant())
            .bind(id.to_owned())
            .bind(to_i64(claimed))
            .execute(self.db.pool())
            .await?;
            Ok(done.rows_affected() > 0)
        })
    }

    /// Insert or update `attempt` of daemon `id`, then drop all but the latest [`ATTEMPTS_KEPT`].
    pub fn save_attempt(&self, id: &str, attempt: &AttemptRow) -> Result<(), StoreError> {
        self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            sqlx::query(
                "INSERT INTO provision_attempts (tenant_id, daemon_id, attempt, started_at, \
                 finished_at, steps, output_tail, created_resources, outcome) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) \
                 ON CONFLICT (tenant_id, daemon_id, attempt) DO UPDATE SET \
                 started_at = $4, finished_at = $5, steps = $6, output_tail = $7, \
                 created_resources = $8, outcome = $9",
            )
            .bind(self.tenant())
            .bind(id.to_owned())
            .bind(to_i64(attempt.attempt))
            .bind(to_i64(attempt.started_at))
            .bind(attempt.finished_at.map(to_i64))
            .bind(attempt.steps.clone())
            .bind(attempt.output_tail.clone())
            .bind(attempt.created_resources.clone())
            .bind(attempt.outcome.clone())
            .execute(&mut *tx)
            .await?;
            sqlx::query(
                "DELETE FROM provision_attempts WHERE tenant_id = $1 AND daemon_id = $2 \
                 AND attempt NOT IN (SELECT attempt FROM provision_attempts \
                 WHERE tenant_id = $1 AND daemon_id = $2 ORDER BY attempt DESC LIMIT $3)",
            )
            .bind(self.tenant())
            .bind(id.to_owned())
            .bind(i64::try_from(ATTEMPTS_KEPT).unwrap_or(i64::MAX))
            .execute(&mut *tx)
            .await?;
            tx.commit().await
        })
    }

    /// The kept attempts of daemon `id`, newest first.
    pub fn attempts(&self, id: &str) -> Result<Vec<AttemptRow>, StoreError> {
        self.db.run(async {
            let rows = sqlx::query(
                "SELECT attempt, started_at, finished_at, steps, output_tail, created_resources, \
                 outcome FROM provision_attempts WHERE tenant_id = $1 AND daemon_id = $2 \
                 ORDER BY attempt DESC",
            )
            .bind(self.tenant())
            .bind(id.to_owned())
            .fetch_all(self.db.pool())
            .await?;
            rows.iter()
                .map(|row| {
                    Ok(AttemptRow {
                        attempt: to_u64(row.try_get("attempt")?),
                        started_at: to_u64(row.try_get("started_at")?),
                        finished_at: row.try_get::<Option<i64>, _>("finished_at")?.map(to_u64),
                        steps: row.try_get("steps")?,
                        output_tail: row.try_get("output_tail")?,
                        created_resources: row.try_get("created_resources")?,
                        outcome: row.try_get("outcome")?,
                    })
                })
                .collect()
        })
    }

    /// Delete daemon `id` with its attempts in one transaction; `false` when there
    /// is none.
    pub fn delete(&self, id: &str) -> Result<bool, StoreError> {
        self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            for statement in
                ["DELETE FROM provision_attempts WHERE tenant_id = $1 AND daemon_id = $2"]
            {
                sqlx::query(statement)
                    .bind(self.tenant())
                    .bind(id.to_owned())
                    .execute(&mut *tx)
                    .await?;
            }
            let done =
                sqlx::query("DELETE FROM provisioned_daemons WHERE tenant_id = $1 AND id = $2")
                    .bind(self.tenant())
                    .bind(id.to_owned())
                    .execute(&mut *tx)
                    .await?;
            tx.commit().await?;
            Ok(done.rows_affected() > 0)
        })
    }
}
