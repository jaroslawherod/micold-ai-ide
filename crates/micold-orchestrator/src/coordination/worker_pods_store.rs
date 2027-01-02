//! The `worker_pods` rows over the SQL store (#2915, migration 0032, data-model.md): one row per
//! worker pod, from the accepted start until everything of the pod is gone.
//!
//! An insert counts the places in its own transaction, and every later write names the state it
//! expects. Both take the tenant's board lock, as the removal of a coordinator and the deletion of
//! a project do, so none of them judges what another is changing.

use crate::platform::store::Reading;
use std::collections::BTreeSet;
use std::sync::Arc;

use micold_core::coordination::coordinator::{OfProject, SessionPicks, WorkerSession};
use micold_core::coordination::coordinator_pod::{Placement, PodState};
use micold_core::coordination::places::{Asks, Book, Claim, ComesBack, Refused, Waiting};
use micold_core::coordination::worker_place::PodAt;
use micold_core::coordination::worker_pod::{Over, StartStep, WorkerRecord, WorkerState};
use micold_core::coordination::worker_resize::Resize;
use micold_core::fleet::daemon_instance::names::instance_name;
use micold_core::fleet::daemon_instance::worker_settings::settings_name;
use micold_core::fleet::provisioning::{ProvisionKind, ProvisionState, Step};
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::StoreError;
use sqlx::any::AnyRow;
use sqlx::{AnyConnection, Row as _};

use super::coordinator_runtime_store::{runtime_rows_in, RuntimeRow};
use crate::fleet::provisioned_store::{Desired, ProvisionedRow, SqlProvisionedStore};
use crate::fleet::provisioning::worker_settings::SettingsOfWorker;
use crate::platform::store::StoreHandle;

const COLUMNS: &str = "unit_id, coordinator, project, branch, worktree, task_id, start_id, state, \
     step, instance, attempts, cause, cause_detail, online_at, briefed, running_since, \
     on_node, unlinked_since, over, over_at, confirmed_by, unsaved, checked_at, model, effort, \
     terminal, model_of_project, effort_of_project, resize, resize_memory, resize_cpu, pod, \
     away_since, active_at, wanted_since, by_hand, received, last_size, created_at, updated_at";

/// The minutes without an announcement after a start that found no room, by step (research R7).
const QUIET_MINUTES: [i64; 5] = [5, 10, 20, 40, 60];

/// The template's places as the cluster has them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cluster {
    /// The template's `maxInstances`.
    pub limit: u32,
    /// The names of the template's instances, those being deleted included.
    pub instances: BTreeSet<String>,
}

/// What [`SqlWorkerPodStore::insert`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Inserted {
    /// The row holds its place.
    Done,
    /// There is no place.
    NoPlace(Refused),
    /// The next place is kept for the task with this title, which runs first (#2956).
    KeptForFirst(String),
    /// The project left the registry.
    UnknownProject,
    /// Its coordinator is being removed, or was.
    CoordinatorRemoved,
}

/// What [`SqlWorkerPodStore::take_place`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TookPlace {
    /// The row is `resuming` and has its place.
    Done,
    /// There is no place for it yet.
    Waits,
    /// The row is in another state by now.
    Changed,
}

/// What a stored row has to say of its pod for a write over it: a user's wish or a place that came
/// meanwhile would be forgotten (#2968).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PodThen {
    /// Where its pod is.
    pub pod: PodAt,
    /// Since when it is wanted.
    pub wanted_since: Option<i64>,
    /// Whether a user wants it.
    pub by_hand: bool,
    /// When its session last worked, or was asked for: in a pod that is there, a user's **Start
    /// session** may change nothing else.
    pub active_at: Option<i64>,
}

impl PodThen {
    /// As `row` was read.
    pub fn of(row: &WorkerRecord) -> Self {
        Self {
            pod: row.pod,
            wanted_since: row.wanted_since,
            by_hand: row.by_hand,
            active_at: row.active_at,
        }
    }
}

/// A write of one row, in the transaction of [`super::beside_store::Beside`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PodWrite {
    /// Store `row` while the stored one is in `expected`.
    Put {
        /// The row.
        row: Box<WorkerRecord>,
        /// The state the stored row has to be in.
        expected: WorkerState,
        /// The instance the stored row has to name: one that it was given meanwhile would be
        /// forgotten.
        instance: Option<String>,
        /// Where its pod has to be, and who has to want it.
        then: PodThen,
    },
    /// Delete the row of this unit, which has to be `releasing`.
    Delete(String),
}

impl PodWrite {
    /// Store `new` over `old` as it was read.
    pub fn put(old: &WorkerRecord, new: WorkerRecord) -> Self {
        Self::Put {
            row: Box::new(new),
            expected: old.state,
            instance: old.instance.clone(),
            then: PodThen::of(old),
        }
    }
}

/// The worker pods of one tenant.
pub struct SqlWorkerPodStore {
    db: Arc<StoreHandle>,
    tenant: TenantId,
}

impl SqlWorkerPodStore {
    /// The rows of `tenant` in `db`.
    pub fn new(db: Arc<StoreHandle>, tenant: TenantId) -> Self {
        Self { db, tenant }
    }

    fn tenant(&self) -> String {
        self.tenant.as_str().to_owned()
    }

    /// Every row, oldest first.
    pub fn list(&self) -> Result<Vec<WorkerRecord>, StoreError> {
        self.db.run(async {
            let mut tx = self.db.begin_read().await?;
            let mut read = Reading::cached(&self.db, &mut tx).await?;
            rows_in(&mut read, &self.tenant()).await
        })
    }

    /// The row of `unit`.
    pub fn get(&self, unit: &str) -> Result<Option<WorkerRecord>, StoreError> {
        self.db.run(async {
            sqlx::query(&format!(
                "SELECT {COLUMNS} FROM worker_pods WHERE tenant_id = $1 AND unit_id = $2"
            ))
            .bind(self.tenant())
            .bind(unit.to_owned())
            .fetch_optional(self.db.pool())
            .await?
            .as_ref()
            .map(decode)
            .transpose()
        })
    }

    /// The row that starts `task`.
    pub fn starting(&self, task: &str) -> Result<Option<WorkerRecord>, StoreError> {
        let of_task = |row: &WorkerRecord| {
            row.state == WorkerState::Starting && row.task.as_deref() == Some(task)
        };
        Ok(self.list()?.into_iter().find(of_task))
    }

    /// Take a place for `row` in `cluster` and store it, in one transaction.
    pub fn insert(&self, row: &WorkerRecord, cluster: &Cluster) -> Result<Inserted, StoreError> {
        self.db.run(async {
            let tenant = self.tenant();
            let mut tx = self.db.begin_write().await?;
            super::board_store::lock_board_in(&mut tx, &tenant).await?;
            let known: Option<i64> = sqlx::query_scalar(
                "SELECT CAST(1 AS BIGINT) FROM project_registry \
                 WHERE tenant_id = $1 AND identity = $2",
            )
            .bind(tenant.clone())
            .bind(row.project.clone())
            .fetch_optional(&mut *tx)
            .await?;
            let state: Option<String> = sqlx::query_scalar(
                "SELECT state FROM coordinator_runtime \
                 WHERE tenant_id = $1 AND coordinator_id = $2",
            )
            .bind(tenant.clone())
            .bind(row.coordinator.clone())
            .fetch_optional(&mut *tx)
            .await?;
            if matches!(
                state.as_deref().and_then(PodState::parse),
                Some(PodState::Removing | PodState::Removed)
            ) {
                return Ok(Inserted::CoordinatorRemoved);
            }
            if known.is_none() {
                return Ok(Inserted::UnknownProject);
            }
            let book = self.book_in(&mut tx, cluster).await?;
            let first: Option<i64> = sqlx::query_scalar(
                "SELECT CAST(1 AS BIGINT) FROM queue_tasks \
                 WHERE tenant_id = $1 AND id = $2 AND first_order IS NOT NULL",
            )
            .bind(tenant.clone())
            .bind(row.task.clone())
            .fetch_optional(&mut *tx)
            .await?;
            let first = first.is_some();
            if let Err(refused) = book.judge(Asks::Worker { first }) {
                return Ok(Inserted::NoPlace(refused));
            }
            let places: Vec<String> = (1..=41).map(|n| format!("${n}")).collect();
            let sql = format!(
                "INSERT INTO worker_pods (tenant_id, {COLUMNS}) VALUES ({})",
                places.join(", ")
            );
            bound(sqlx::query(&sql), &tenant, row)
                .bind(row.created_at)
                .bind(row.updated_at)
                .execute(&mut *tx)
                .await?;
            tx.commit().await?;
            Ok(Inserted::Done)
        })
    }

    /// How often the board was written: what [`Self::take_place`] is given of what its caller read.
    pub fn board_version(&self) -> Result<i64, StoreError> {
        self.db.run(async {
            let version: Option<i64> =
                sqlx::query_scalar("SELECT version FROM board_versions WHERE tenant_id = $1")
                    .bind(self.tenant())
                    .fetch_optional(self.db.pool())
                    .await?;
            Ok(version.unwrap_or(0))
        })
    }

    /// Take a place in `cluster` for the worker of `row`, which is away and whose session a user
    /// started, in one transaction: not in a quiet time, in which a pod would find no node, and not
    /// while a first task that was just started has its phase and not yet its pod's row.
    ///
    /// `seen` is the [`Self::board_version`] from before the caller read that no first task keeps the
    /// place: where the board was written since, a task may be marked first and the place be free
    /// only now, so it waits for the next look (#3193).
    pub fn take_place(
        &self,
        row: &WorkerRecord,
        cluster: &Cluster,
        now: i64,
        seen: i64,
    ) -> Result<TookPlace, StoreError> {
        self.db.run(async {
            let tenant = self.tenant();
            let mut tx = self.db.begin_write().await?;
            super::board_store::lock_board_in(&mut tx, &tenant).await?;
            let locked: i64 =
                sqlx::query_scalar("SELECT version FROM board_versions WHERE tenant_id = $1")
                    .bind(tenant.clone())
                    .fetch_one(&mut *tx)
                    .await?;
            // The lock itself counted as one write.
            if locked != seen + 1 {
                return Ok(TookPlace::Waits);
            }
            let quiet: Option<i64> = sqlx::query_scalar(
                "SELECT quiet_until FROM room_backoff WHERE tenant_id = $1 AND quiet_until > $2",
            )
            .bind(tenant.clone())
            .bind(now)
            .fetch_optional(&mut *tx)
            .await?;
            let starts: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM queue_tasks t WHERE t.tenant_id = $1 \
                 AND t.first_order IS NOT NULL AND t.phase <> 'todo' AND t.unit_id IS NULL \
                 AND NOT EXISTS (SELECT 1 FROM worker_pods p WHERE p.tenant_id = $1 \
                 AND p.task_id = t.id AND p.state IN ('starting', 'running', 'unreachable'))",
            )
            .bind(tenant.clone())
            .fetch_one(&mut *tx)
            .await?;
            let book = self.book_in(&mut tx, cluster).await?;
            let judged = book.judge(Asks::ComeBack(&row.unit));
            if quiet.is_some() || starts > 0 || judged.is_err() {
                return Ok(TookPlace::Waits);
            }
            let write = PodWrite::put(row, row.admitted(now));
            if !write_in(&mut tx, &tenant, &write).await? {
                return Ok(TookPlace::Changed);
            }
            tx.commit().await?;
            Ok(TookPlace::Done)
        })
    }

    /// Store `labels` as what the worker of `unit` was given, where that is not known: it is from
    /// before #2968 (research R6).
    pub fn fill_received(&self, unit: &str, labels: &[String]) -> Result<(), StoreError> {
        self.db.run(async {
            sqlx::query(
                "UPDATE worker_pods SET received = $3 \
                 WHERE tenant_id = $1 AND unit_id = $2 AND received IS NULL",
            )
            .bind(self.tenant())
            .bind(unit.to_owned())
            .bind(serde_json::json!(labels).to_string())
            .execute(self.db.pool())
            .await
            .map(|_| ())
        })
    }

    /// The places of the template now.
    pub fn book(&self, cluster: &Cluster) -> Result<Book, StoreError> {
        self.db.run(async {
            let mut conn = self.db.pool().begin().await?;
            self.book_in(&mut conn, cluster).await
        })
    }

    async fn book_in(
        &self,
        conn: &mut AnyConnection,
        cluster: &Cluster,
    ) -> Result<Book, sqlx::Error> {
        let read = &mut Reading::fresh(&self.db, &mut *conn);
        let workers = rows_in(read, &self.tenant()).await?;
        let coordinators = runtime_rows_in(read, &self.tenant()).await?;
        book_from(
            conn,
            &self.db,
            &self.tenant,
            &workers,
            &coordinators,
            cluster,
        )
        .await
    }

    /// Until when nothing is announced (research R7).
    pub fn quiet_until(&self) -> Result<Option<i64>, StoreError> {
        let until: Option<Option<i64>> = self.db.run(async {
            sqlx::query_scalar("SELECT quiet_until FROM room_backoff WHERE tenant_id = $1")
                .bind(self.tenant())
                .fetch_optional(self.db.pool())
                .await
        })?;
        Ok(until.flatten())
    }
}

impl SqlWorkerPodStore {
    /// The name of the object that has the values of `project` for its workers (#2996).
    pub fn settings_name(&self, project: &str) -> String {
        settings_name(self.tenant.as_str(), project)
    }
}

impl SettingsOfWorker for SqlWorkerPodStore {
    fn settings_of(&self, daemon: &str) -> Result<Option<String>, StoreError> {
        let project: Option<String> = self.db.run(async {
            sqlx::query_scalar(
                "SELECT project FROM worker_pods WHERE tenant_id = $1 AND instance = $2",
            )
            .bind(self.tenant())
            .bind(daemon.to_owned())
            .fetch_optional(self.db.pool())
            .await
        })?;
        Ok(project.map(|project| self.settings_name(&project)))
    }
}

impl super::queue_store::SqlQueueStore {
    /// The rows of workers' pods: a task that one of them starts has no unit yet.
    pub fn worker_rows(&self) -> Result<Vec<WorkerRecord>, StoreError> {
        SqlWorkerPodStore::new(Arc::clone(&self.db), self.tenant.clone()).list()
    }
}

/// The places of the template, of the rows that the caller read in its transaction.
pub(super) async fn book_from(
    conn: &mut AnyConnection,
    db: &Arc<StoreHandle>,
    tenant: &TenantId,
    workers: &[WorkerRecord],
    coordinators: &[RuntimeRow],
    cluster: &Cluster,
) -> Result<Book, sqlx::Error> {
    let provisioned = SqlProvisionedStore::new(Arc::clone(db), tenant.clone())
        .list_in(conn)
        .await?;
    Ok(book_of(workers, coordinators, &provisioned, cluster))
}

/// The places as the records and the `cluster` say (data-model.md *Places*).
fn book_of(
    workers: &[WorkerRecord],
    coordinators: &[RuntimeRow],
    provisioned: &[ProvisionedRow],
    cluster: &Cluster,
) -> Book {
    let named = |id: &str| Claim::Named(instance_name(id));
    let live = |row: &&RuntimeRow| {
        row.placement == Placement::Dedicated
            && !matches!(row.state, PodState::Removing | PodState::Removed)
    };
    // One without a pod takes no place (#2968).
    let mut claims: Vec<Claim> = workers
        .iter()
        .filter(|row| row.pod != PodAt::Away)
        .map(|row| row.instance.as_deref().map_or(Claim::Unnamed, named))
        .collect();
    let mut waiting = Vec::new();
    let mut recovering_unplaced = false;
    for row in coordinators.iter().filter(live) {
        let recovering = row.state == PodState::Recovering;
        match &row.instance {
            Some(id) => {
                claims.push(named(id));
                recovering_unplaced |= recovering && {
                    let made = provisioned.iter().find(|p| p.id == *id);
                    made.is_none_or(|p| !placed(&p.state))
                };
            }
            None if recovering || row.state == PodState::Starting => waiting.push(Waiting {
                coordinator: row.coordinator.clone(),
                since: if recovering {
                    row.updated_at
                } else {
                    row.series_started_at
                },
            }),
            None => {}
        }
    }
    let wanted = |row: &&ProvisionedRow| {
        row.kind == ProvisionKind::Kubernetes
            && row.desired == Desired::Running
            && !matches!(row.state, ProvisionState::Failed { .. })
    };
    claims.extend(provisioned.iter().filter(wanted).map(|row| named(&row.id)));
    let coming_back = workers.iter().filter(|row| row.pod == PodAt::Away);
    let coming_back = coming_back.filter_map(|row| {
        Some(ComesBack {
            unit: row.unit.clone(),
            since: row.wanted_since?,
            by_hand: row.by_hand,
        })
    });
    Book {
        coming_back: coming_back.collect(),
        limit: cluster.limit,
        in_cluster: cluster.instances.clone(),
        claims,
        waiting,
        recovering_unplaced,
    }
}

/// Whether the cluster gave an instance in `state` its node.
fn placed(state: &ProvisionState) -> bool {
    match state {
        ProvisionState::Starting { step, waiting, .. } => {
            waiting.is_none() && *step == Step::AwaitLink
        }
        ProvisionState::Running => true,
        _ => false,
    }
}

/// Every row of `tenant`, oldest first, in the caller's transaction.
pub(super) async fn rows_in(
    read: &mut Reading<'_>,
    tenant: &str,
) -> Result<Vec<WorkerRecord>, sqlx::Error> {
    let sql = format!(
        "SELECT {COLUMNS} FROM worker_pods WHERE tenant_id = $1 ORDER BY created_at, unit_id"
    );
    read.rows(&sql, &[tenant])
        .await?
        .iter()
        .map(|row| decode(row))
        .collect()
}

/// Carry out `write` in the caller's transaction: `false` when the stored row is in another state
/// or gone.
pub(super) async fn write_in(
    conn: &mut AnyConnection,
    tenant: &str,
    write: &PodWrite,
) -> Result<bool, sqlx::Error> {
    match write {
        PodWrite::Put {
            row,
            expected,
            instance,
            then,
        } => {
            let sets: Vec<String> = COLUMNS
                .split(", ")
                .skip(1)
                .take(37)
                .zip(3..)
                .map(|(column, n)| format!("{} = ${n}", column.trim()))
                .collect();
            // The pod of the last attempt is gone, or the one that was given back.
            let kept = (row.pod != PodAt::Away).then_some(row.instance.as_deref());
            node_free_in(&mut *conn, tenant, &row.unit, kept).await?;
            let sql = format!(
                "UPDATE worker_pods SET {}, updated_at = $40 \
                 WHERE tenant_id = $1 AND unit_id = $2 AND state = $41 \
                 AND COALESCE(instance, '') = $42 AND pod = $43 \
                 AND COALESCE(wanted_since, -1) = $44 AND by_hand = $45 \
                 AND COALESCE(active_at, -1) = $46",
                sets.join(", ")
            );
            let done = bound(sqlx::query(&sql), tenant, row)
                .bind(row.updated_at)
                .bind(expected.as_str())
                .bind(instance.clone().unwrap_or_default())
                .bind(then.pod.as_str())
                .bind(then.wanted_since.unwrap_or(-1))
                .bind(i64::from(then.by_hand))
                .bind(then.active_at.unwrap_or(-1))
                .execute(conn)
                .await?;
            Ok(done.rows_affected() == 1)
        }
        PodWrite::Delete(unit) => {
            node_free_in(&mut *conn, tenant, unit, None).await?;
            let done = sqlx::query(
                "DELETE FROM worker_pods \
                 WHERE tenant_id = $1 AND unit_id = $2 AND state = 'releasing'",
            )
            .bind(tenant.to_owned())
            .bind(unit.clone())
            .execute(&mut *conn)
            .await?;
            Ok(done.rows_affected() == 1)
        }
    }
}

/// End the quiet time when the pod of `unit` had a node, which its end frees: that is news (research R7
/// of #2915, #2956 FR-016). `kept`: the instance that the row names from now on; one that it named
/// already is not gone.
async fn node_free_in(
    conn: &mut AnyConnection,
    tenant: &str,
    unit: &str,
    kept: Option<Option<&str>>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE room_backoff SET quiet_until = NULL WHERE tenant_id = $1 \
         AND EXISTS (SELECT 1 FROM worker_pods p WHERE p.tenant_id = $1 AND p.unit_id = $2 \
         AND p.on_node = 1 AND ($3 = 0 OR COALESCE(p.instance, '') <> $4))",
    )
    .bind(tenant.to_owned())
    .bind(unit.to_owned())
    .bind(i64::from(kept.is_some()))
    .bind(kept.flatten().unwrap_or_default().to_owned())
    .execute(conn)
    .await
    .map(|_| ())
}

/// Begin the next quiet time at `now`, unless one is running.
pub(super) async fn quiet_in(
    conn: &mut AnyConnection,
    tenant: &str,
    now: i64,
) -> Result<(), sqlx::Error> {
    let stored: Option<(i64, Option<i64>)> =
        sqlx::query_as("SELECT step, quiet_until FROM room_backoff WHERE tenant_id = $1")
            .bind(tenant.to_owned())
            .fetch_optional(&mut *conn)
            .await?;
    let (step, until) = stored.unwrap_or((0, None));
    if until.is_some_and(|until| now < until) {
        return Ok(());
    }
    let last = QUIET_MINUTES.len() - 1;
    let at = usize::try_from(step).unwrap_or(0).min(last);
    sqlx::query(
        "INSERT INTO room_backoff (tenant_id, step, quiet_until) VALUES ($1, $2, $3) \
         ON CONFLICT (tenant_id) DO UPDATE \
         SET step = excluded.step, quiet_until = excluded.quiet_until",
    )
    .bind(tenant.to_owned())
    .bind(i64::try_from((at + 1).min(last)).unwrap_or(0))
    .bind(now.saturating_add(QUIET_MINUTES[at] * 60))
    .execute(conn)
    .await
    .map(|_| ())
}

/// The next quiet time is the shortest again: a worker pod was placed.
pub(super) async fn placed_in(conn: &mut AnyConnection, tenant: &str) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE room_backoff SET step = 0 WHERE tenant_id = $1")
        .bind(tenant.to_owned())
        .execute(conn)
        .await
        .map(|_| ())
}

/// `query` with the tenant and the fields of `row` as `$1` to `$39`: [`COLUMNS`] without the two
/// times of the row itself.
fn bound<'q>(
    query: sqlx::query::Query<'q, sqlx::Any, sqlx::any::AnyArguments<'q>>,
    tenant: &str,
    row: &WorkerRecord,
) -> sqlx::query::Query<'q, sqlx::Any, sqlx::any::AnyArguments<'q>> {
    let (model, effort) = row.session.picks.to_stored();
    query
        .bind(tenant.to_owned())
        .bind(row.unit.clone())
        .bind(row.coordinator.clone())
        .bind(row.project.clone())
        .bind(row.branch.clone())
        .bind(row.worktree.clone())
        .bind(row.task.clone())
        .bind(row.start_id.clone())
        .bind(row.state.as_str())
        .bind(row.step.map(|step| step.as_str().to_owned()))
        .bind(row.instance.clone())
        .bind(i64::from(row.attempts))
        .bind(row.cause.clone())
        .bind(row.cause_detail.clone())
        .bind(row.online_at)
        .bind(i64::from(row.briefed))
        .bind(row.running_since)
        .bind(i64::from(row.on_node))
        .bind(row.unlinked_since)
        .bind(row.over.map(|over| over.as_str().to_owned()))
        .bind(row.over_at)
        .bind(row.confirmed_by.clone())
        .bind(row.unsaved.clone())
        .bind(row.checked_at)
        .bind(model)
        .bind(effort)
        .bind(i64::from(row.session.terminal))
        .bind(i64::from(row.session.of_project.model))
        .bind(i64::from(row.session.of_project.effort))
        .bind(row.resize.as_str())
        .bind(row.resize_memory.clone())
        .bind(row.resize_cpu.clone())
        .bind(row.pod.as_str())
        .bind(row.away_since)
        .bind(row.active_at)
        .bind(row.wanted_since)
        .bind(i64::from(row.by_hand))
        .bind(
            row.received
                .as_ref()
                .map(|r| serde_json::json!(r).to_string()),
        )
        .bind(
            row.last_size
                .as_ref()
                .map(|last| serde_json::json!(last).to_string()),
        )
}

fn decode(row: &AnyRow) -> Result<WorkerRecord, sqlx::Error> {
    fn known<T>(
        text: Option<String>,
        parse: impl Fn(&str) -> Option<T>,
    ) -> Result<Option<T>, sqlx::Error> {
        text.map(|text| {
            parse(&text)
                .ok_or_else(|| sqlx::Error::Decode("an unknown word in a worker pod's row".into()))
        })
        .transpose()
    }
    Ok(WorkerRecord {
        unit: row.try_get("unit_id")?,
        coordinator: row.try_get("coordinator")?,
        project: row.try_get("project")?,
        branch: row.try_get("branch")?,
        worktree: row.try_get("worktree")?,
        task: row.try_get("task_id")?,
        start_id: row.try_get("start_id")?,
        state: known(Some(row.try_get("state")?), WorkerState::parse)?.unwrap_or(WorkerState::Kept),
        step: known(row.try_get("step")?, StartStep::parse)?,
        instance: row.try_get("instance")?,
        attempts: u32::try_from(row.try_get::<i64, _>("attempts")?).unwrap_or(u32::MAX),
        cause: row.try_get("cause")?,
        cause_detail: row.try_get("cause_detail")?,
        online_at: row.try_get("online_at")?,
        briefed: row.try_get::<i64, _>("briefed")? != 0,
        running_since: row.try_get("running_since")?,
        on_node: row.try_get::<i64, _>("on_node")? != 0,
        unlinked_since: row.try_get("unlinked_since")?,
        over: known(row.try_get("over")?, Over::parse)?,
        over_at: row.try_get("over_at")?,
        confirmed_by: row.try_get("confirmed_by")?,
        unsaved: row.try_get("unsaved")?,
        checked_at: row.try_get("checked_at")?,
        session: WorkerSession {
            terminal: row.try_get::<i64, _>("terminal")? != 0,
            picks: SessionPicks::stored(row.try_get("model")?, row.try_get("effort")?),
            of_project: OfProject {
                model: row.try_get::<i64, _>("model_of_project")? != 0,
                effort: row.try_get::<i64, _>("effort_of_project")? != 0,
            },
        },
        resize: known(Some(row.try_get("resize")?), Resize::parse)?.unwrap_or_default(),
        resize_memory: row.try_get("resize_memory")?,
        resize_cpu: row.try_get("resize_cpu")?,
        last_size: row
            .try_get::<Option<String>, _>("last_size")?
            .and_then(|last| serde_json::from_str(&last).ok()),
        pod: known(Some(row.try_get("pod")?), PodAt::parse)?.unwrap_or_default(),
        away_since: row.try_get("away_since")?,
        active_at: row.try_get("active_at")?,
        wanted_since: row.try_get("wanted_since")?,
        by_hand: row.try_get::<i64, _>("by_hand")? != 0,
        received: row
            .try_get::<Option<String>, _>("received")?
            .and_then(|labels| serde_json::from_str(&labels).ok()),
        created_at: row.try_get("created_at")?,
        updated_at: row.try_get("updated_at")?,
    })
}
