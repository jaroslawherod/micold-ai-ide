//! A coordinator's task queue over the SQL store (#2778 M5, FR-060..FR-069, migration 0024): the
//! `queue_tasks` rows and the per-tenant `capacity_versions` counter. Phases and marks are written
//! by the board alone (`db/board.rs`, #2814), which bumps the row's `version` with them.

use crate::platform::store::{Keyed, Reading};
use std::collections::BTreeSet;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, RwLock};

use micold_core::access::worker_access::AccessRefusal;
use micold_core::coordination::board::{
    AutoFix, BlockCause, Ending, Evidence, Follow, Handoff, ItemState, Phase, ReviewClock, Slot,
    TroubleRecord,
};
use micold_core::coordination::hand_off::HandOffState;
use micold_core::coordination::kanban::KanbanDefaults;
use micold_core::coordination::pr_monitor::CheckLink;
use micold_core::coordination::queue::{
    enqueue_check, BlockedCause, Enqueue, EnqueueRefusal, Task, TaskState,
};
use micold_core::coordination::settings::TaskSettings;
use micold_core::coordination::unit::UnitId;
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::StoreError;
use micold_core::platform::client_api::flow_refusal::FlowRefusal;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sqlx::any::AnyRow;
use sqlx::{AnyConnection, Row};

use super::beside_store::LastStart;
use super::holds::{First, Hold, HoldNote};
use super::task_flows_store::SqlTaskFlowsStore;
use super::task_steps_store::SqlTaskStepsStore;
use crate::platform::store::StoreHandle;

pub(crate) const COLUMNS: &str =
    "id, coordinator_id, project, title, brief, position, after_task, \
     version, unit_id, created_at, updated_at, started_at, phase, phase_since, want, want_cause, \
     want_since, holds_slot, issue_repository, issue_number, fast_path, reported_at, \
     no_checks_since, no_checks_told, bounces, failure_log, return_evidence, plan_invalid, \
     machine_wait, attempt, reject_note, review_reminded_at, review_since, review_waited, \
     merged_without_approval, start_refusal, auto_start_held, last_start, start_cause, told_at, \
     on_hold_at, on_hold_by, on_hold_for, resumed_at, hold_note, first_order, first_by, first_at, \
     orders, trouble, auto_fix, flow_refusal, follow, handoff, dead_since, slot_released";

/// A handoff report and the phase its item was in when it was given.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandoffGiven {
    /// The phase.
    pub phase: Phase,
    /// The report.
    pub report: Handoff,
}

/// One pull request whose failed checks brought its item back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Failure {
    /// The repository's label and the number, `web#12`.
    pub pr: String,
    /// The commit.
    pub head: String,
    /// The checks that failed; empty when they are past the first page GitHub gives.
    pub checks: Vec<CheckLink>,
}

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
    /// Unix seconds of the last change.
    pub updated_at: i64,
    /// Unix seconds of the claim.
    pub started_at: Option<i64>,
    /// Its place on the board; `task.state` and `task.cause` are derived from it.
    pub place: ItemState,
    /// Unix seconds since when it is there.
    pub since: i64,
    /// Its GitHub issue: the repository's label and the number (FR-020).
    pub issue: Option<(String, u64)>,
    /// It skipped PLAN (FR-024).
    pub fast_path: bool,
    /// Unix milliseconds of the last report of its pull requests.
    pub reported_at: Option<i64>,
    /// Since when its pull request has no check, and when the coordinator was told (FR-018).
    pub no_checks_since: Option<i64>,
    /// See `no_checks_since`.
    pub no_checks_told: Option<i64>,
    /// How often failed checks brought it back since the last green or answer (FR-034).
    pub bounces: u32,
    /// What failed since then, oldest first.
    pub failure_log: Vec<Failure>,
    /// What already returned it (FR-018).
    pub evidence: Evidence,
    /// What its worker said about the pull requests that follow (#2814 FR-039).
    pub follow: Follow,
    /// What is remembered of its failed checks and conflicts (#3072).
    pub trouble: TroubleRecord,
    /// Whether its worker fixes them without being asked, before what its coordinator says.
    pub auto_fix: AutoFix,
    /// Why its plan does not hold, until the next one is recorded.
    pub plan_invalid: Option<String>,
    /// Its worker waits for room on its machine to go on.
    pub machine_wait: bool,
    /// Since when its worker is dead, Unix seconds (#2904).
    pub dead_since: Option<i64>,
    /// Which start of it this is: one more after each rejection to TODO.
    pub attempt: u32,
    /// What the user wrote when it was sent back to TODO.
    pub reject_note: Option<String>,
    /// How long it is in REVIEW/SHIP, and when the user was reminded in this stay (FR-046).
    pub review: ReviewClock,
    /// See `review`.
    pub review_reminded_at: Option<i64>,
    /// A pull request of it was merged past the approval its project requires (FR-047).
    pub merged_without_approval: bool,
    /// What the project missed when the task's last start was refused (#2816).
    pub start_refusal: Option<AccessRefusal>,
    /// Why the flow of its project kept it from starting (#3060).
    pub flow_refusal: Option<FlowRefusal>,
    /// How its last start ended without a worker, and the cause's key (#2915).
    pub last_start: Option<LastStart>,
    /// See `last_start`.
    pub start_cause: Option<String>,
    /// When its coordinator was told that it can be started, Unix seconds.
    pub told_at: Option<i64>,
    /// Its start failed, and auto-start does not try again until the coordinator acts (#2910).
    pub held: bool,
    /// Its hold (#2956).
    pub hold: Option<Hold>,
    /// What its worker is still to be told about its last hold.
    pub hold_note: Option<HoldNote>,
    /// Its mark that it runs first.
    pub first: Option<First>,
    /// The handoff report its worker last gave (#3159).
    pub handoff: Option<HandoffGiven>,
    /// How many holds, resumes and changes of the mark it had.
    pub orders: i64,
    /// Its own overrides (#3247); the board's load fills them.
    pub settings: TaskSettings,
}

impl StoredTask {
    /// Whether it did not end.
    pub fn is_open(&self) -> bool {
        matches!(self.place, ItemState::Open(_))
    }

    /// Whether it is in `phase`.
    pub fn place_in(&self, phase: Phase) -> bool {
        matches!(&self.place, ItemState::Open(o) if o.phase == phase)
    }

    /// Why it is BLOCKED; empty when it is not.
    pub fn blocks(&self) -> BTreeSet<BlockCause> {
        match &self.place {
            ItemState::Open(o) => o.blocks.clone(),
            ItemState::Ended(_) => BTreeSet::new(),
        }
    }

    /// The text of its phase or ending.
    pub fn phase_text(&self) -> &'static str {
        match &self.place {
            ItemState::Open(o) => o.phase.as_str(),
            ItemState::Ended(e) => e.as_str(),
        }
    }

    /// What a change of raises its version.
    pub(crate) fn shown(
        &self,
    ) -> (
        &'static str,
        BTreeSet<BlockCause>,
        i64,
        AutoFix,
        &TaskSettings,
    ) {
        let (blocks, settings) = (self.blocks(), &self.settings);
        (
            self.phase_text(),
            blocks,
            self.orders,
            self.auto_fix,
            settings,
        )
    }

    /// Whether a person put it on hold.
    pub fn on_hold(&self) -> bool {
        matches!(&self.place, ItemState::Open(o) if o.on_hold())
    }

    /// Whether it is counted in its phase (FR-010).
    pub fn holds_slot(&self) -> bool {
        matches!(&self.place, ItemState::Open(o) if o.holds_slot())
    }

    /// Whether it gave its slot up because its worker is dead (#2904).
    pub fn released(&self) -> bool {
        matches!(&self.place, ItemState::Open(o) if o.slot == Slot::Released)
    }

    /// Since when it waits for room after a hold, or after its worker was dead, Unix seconds.
    pub fn waits_since(&self) -> Option<i64> {
        match &self.place {
            ItemState::Open(o) => match o.slot {
                Slot::AfterHold { since } => Some(since),
                _ => None,
            },
            ItemState::Ended(_) => None,
        }
    }

    /// The queue's view of its place: what may be edited, and what is over.
    pub(crate) fn derive_state(&mut self) {
        let blocks = self.blocks();
        self.task.cause = None;
        self.task.state = match &self.place {
            ItemState::Ended(Ending::Done) => TaskState::Done,
            ItemState::Ended(Ending::Cancelled) => TaskState::Cancelled,
            ItemState::Ended(Ending::Failed | Ending::Rejected) => TaskState::Failed,
            ItemState::Open(o) if o.phase != Phase::Todo => TaskState::Running,
            ItemState::Open(_) if blocks.is_empty() => TaskState::Queued,
            ItemState::Open(_) => {
                self.task.cause = blocks
                    .iter()
                    .find_map(|cause| BlockedCause::parse(cause.as_str()));
                TaskState::Blocked
            }
        };
    }
}

/// A JSON column; empty when it is null. One that does not parse is an error: evidence read as empty
/// would return the item for what already returned it.
pub(super) fn json_of<T: Default + DeserializeOwned>(
    row: &AnyRow,
    name: &str,
) -> Result<T, sqlx::Error> {
    let text: Option<String> = row.try_get(name)?;
    text.map_or_else(
        || Ok(T::default()),
        |t| serde_json::from_str(&t).map_err(|e| sqlx::Error::Decode(Box::new(e))),
    )
}

/// A JSON column that has to be there.
fn json_at<T: DeserializeOwned>(row: &AnyRow, name: &str) -> Result<T, sqlx::Error> {
    let text: String = row.try_get(name)?;
    serde_json::from_str(&text).map_err(|e| sqlx::Error::Decode(Box::new(e)))
}

/// Link `unit` to the started task `id`, in the caller's transaction; whether it is one.
pub(super) async fn link_unit_in(
    conn: &mut AnyConnection,
    tenant: &str,
    id: &str,
    unit: &str,
) -> Result<bool, sqlx::Error> {
    let done = sqlx::query(
        "UPDATE queue_tasks SET unit_id = $3 WHERE tenant_id = $1 AND id = $2 \
         AND phase IN ('plan', 'implement', 'ci', 'review_ship')",
    )
    .bind(tenant.to_owned())
    .bind(id.to_owned())
    .bind(unit.to_owned())
    .execute(conn)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// The queues of one tenant.
pub struct SqlQueueStore {
    pub(crate) db: Arc<StoreHandle>,
    pub(super) tenant: TenantId,
    pub(crate) kanban: RwLock<KanbanDefaults>,
    /// The tasks on hold whose worker was not seen stopped yet.
    pub(super) unstopped: RwLock<BTreeSet<String>>,
    /// What the last look saw of the daemons (#2956).
    pub(super) look: RwLock<Option<Arc<super::host_room::Look>>>,
    /// Since when a daemon of the registry is waited for (#3230).
    pub(super) waiting: RwLock<Option<i64>>,
    /// How often a look took the place of one that knew another cluster, counted under the lock of
    /// `look`.
    pub(super) cluster_changes: AtomicU64,
}

impl SqlQueueStore {
    /// The flows of the tasks of these queues.
    pub(super) fn flows(&self) -> SqlTaskFlowsStore {
        SqlTaskFlowsStore::new(Arc::clone(&self.db), self.tenant.clone())
    }

    /// The steps of the tasks of these queues.
    pub(super) fn steps(&self) -> SqlTaskStepsStore {
        SqlTaskStepsStore::new(Arc::clone(&self.db), self.tenant.clone())
    }

    /// Keeps which held tasks still have a session, or one on a daemon that does not answer. Whether that
    /// is another set than before, which the board shows.
    pub(super) fn set_unstopped(&self, tasks: BTreeSet<String>) -> bool {
        let mut last = self.unstopped.write().unwrap_or_else(|e| e.into_inner());
        let changed = *last != tasks;
        *last = tasks;
        changed
    }

    /// The task of the worker `named` when it is on hold (`true`) or waits for room after a hold.
    /// **Blocking.**
    pub(super) fn held_worker(
        &self,
        named: super::holds::Named<'_>,
    ) -> Result<Option<(String, bool)>, StoreError> {
        let (column, id) = self.named_by(named)?;
        self.db.run(async {
            let sql = format!(
                "SELECT t.id, t.on_hold_at FROM queue_tasks t \
                 JOIN units u ON u.tenant_id = t.tenant_id AND u.id = t.unit_id \
                 WHERE t.tenant_id = $1 AND u.{column} = $2 \
                 AND (t.on_hold_at IS NOT NULL OR t.resumed_at IS NOT NULL)"
            );
            let row: Option<(String, Option<i64>)> = sqlx::query_as(&sql)
                .bind(self.tenant())
                .bind(id.to_owned())
                .fetch_optional(self.db.pool())
                .await?;
            Ok(row.map(|(task, held)| (task, held.is_some())))
        })
    }

    /// The column of `units` that `named` is in, and its value.
    fn named_by<'n>(
        &self,
        named: super::holds::Named<'n>,
    ) -> Result<(&'static str, &'n str), StoreError> {
        match named {
            super::holds::Named::Session(id) => Ok(("session_id", id)),
            super::holds::Named::Unit(id) => Ok(("id", id)),
            // Its unit is looked up before: what cannot be read is refused.
            super::holds::Named::Location(_) => {
                Err(self.db.corrupt("a location was not read as its unit"))
            }
        }
    }

    /// The unit of the worker `named` when its task is Done or in HANDOFF, and where the hand-off stands; none
    /// for a task without one (#3060 FR-034).
    pub(super) fn finished_worker(
        &self,
        named: super::holds::Named<'_>,
    ) -> Result<Option<(UnitId, Option<HandOffState>)>, StoreError> {
        let (column, id) = self.named_by(named)?;
        let row: Option<(String, Option<String>)> = self.db.run(async {
            let sql = format!(
                "SELECT u.id, h.state FROM queue_tasks t \
                 JOIN units u ON u.tenant_id = t.tenant_id AND u.id = t.unit_id \
                 LEFT JOIN task_hand_offs h ON h.tenant_id = t.tenant_id AND h.task_id = t.id \
                 WHERE t.tenant_id = $1 AND u.{column} = $2 AND t.phase IN ('done', 'handoff')"
            );
            sqlx::query_as(&sql)
                .bind(self.tenant())
                .bind(id.to_owned())
                .fetch_optional(self.db.pool())
                .await
        })?;
        let Some((unit, state)) = row else {
            return Ok(None);
        };
        let read = |text: String| {
            let state = HandOffState::parse(&text);
            state.ok_or_else(|| self.db.corrupt(format!("a hand-off is {text:?}")))
        };
        Ok(Some((UnitId::new(unit), state.map(read).transpose()?)))
    }

    /// Whether an open task is to run first (#2956). **Blocking.**
    pub(crate) fn has_first(&self) -> Result<bool, StoreError> {
        self.db.run(async {
            let sql = "SELECT COUNT(*) FROM queue_tasks WHERE tenant_id = $1 \
                 AND first_order IS NOT NULL";
            let count: i64 = sqlx::query_scalar(sql)
                .bind(self.tenant())
                .fetch_one(self.db.pool())
                .await?;
            Ok(count > 0)
        })
    }

    /// [`StoreHandle::rows_fetched`] of the database of these queues.
    #[cfg(test)]
    pub(crate) fn rows_fetched(&self) -> usize {
        self.db.rows_fetched()
    }

    /// The queues of `tenant` in `db`.
    pub fn new(db: Arc<StoreHandle>, tenant: TenantId) -> Self {
        Self {
            db,
            tenant,
            kanban: RwLock::default(),
            look: RwLock::default(),
            waiting: RwLock::default(),
            cluster_changes: AtomicU64::default(),
            unstopped: RwLock::default(),
        }
    }

    pub(crate) fn tenant(&self) -> String {
        self.tenant.as_str().to_owned()
    }

    pub(crate) fn decode(
        row: &AnyRow,
        blocks: BTreeSet<BlockCause>,
    ) -> Result<StoredTask, sqlx::Error> {
        let position: i64 = row.try_get("position")?;
        let version: i64 = row.try_get("version")?;
        let repository: Option<String> = row.try_get("issue_repository")?;
        let number: Option<i64> = row.try_get("issue_number")?;
        let mut stored = StoredTask {
            task: Task {
                id: row.try_get("id")?,
                coordinator: row.try_get("coordinator_id")?,
                project: row.try_get("project")?,
                title: row.try_get("title")?,
                state: TaskState::Queued,
                cause: None,
                after: row.try_get("after_task")?,
                position: u32::try_from(position).unwrap_or(u32::MAX),
                version: u64::try_from(version).unwrap_or(0),
            },
            brief: row.try_get("brief")?,
            unit: row.try_get("unit_id")?,
            created_at: row.try_get("created_at")?,
            updated_at: row.try_get("updated_at")?,
            started_at: row.try_get("started_at")?,
            place: crate::coordination::board_store::place(row, blocks)?,
            since: row.try_get("phase_since")?,
            issue: repository.zip(number.and_then(|n| u64::try_from(n).ok())),
            fast_path: row.try_get::<i64, _>("fast_path")? != 0,
            reported_at: row.try_get("reported_at")?,
            no_checks_since: row.try_get("no_checks_since")?,
            no_checks_told: row.try_get("no_checks_told")?,
            bounces: u32::try_from(row.try_get::<i64, _>("bounces")?).unwrap_or(0),
            failure_log: json_of(row, "failure_log")?,
            evidence: json_of(row, "return_evidence")?,
            follow: json_of(row, "follow")?,
            trouble: json_of(row, "trouble")?,
            auto_fix: AutoFix::parse(row.try_get("auto_fix")?),
            plan_invalid: row.try_get("plan_invalid")?,
            machine_wait: row.try_get::<i64, _>("machine_wait")? != 0,
            dead_since: row.try_get("dead_since")?,
            attempt: u32::try_from(row.try_get::<i64, _>("attempt")?).unwrap_or(1),
            reject_note: row.try_get("reject_note")?,
            review: ReviewClock {
                waited: row.try_get("review_waited")?,
                since: row.try_get("review_since")?,
            },
            review_reminded_at: row.try_get("review_reminded_at")?,
            merged_without_approval: row.try_get::<i64, _>("merged_without_approval")? != 0,
            // A record for the reader: one that does not parse is none.
            start_refusal: row
                .try_get::<Option<String>, _>("start_refusal")?
                .and_then(|text| serde_json::from_str(&text).ok()),
            flow_refusal: row
                .try_get::<Option<String>, _>("flow_refusal")?
                .and_then(|text| serde_json::from_str(&text).ok()),
            last_start: row
                .try_get::<Option<String>, _>("last_start")?
                .and_then(|text| LastStart::parse(&text)),
            start_cause: row.try_get("start_cause")?,
            told_at: row.try_get("told_at")?,
            held: row.try_get::<i64, _>("auto_start_held")? != 0,
            hold: match row.try_get("on_hold_at")? {
                Some(at) => Some(Hold {
                    at,
                    by: json_at(row, "on_hold_by")?,
                    for_task: row.try_get("on_hold_for")?,
                }),
                None => None,
            },
            hold_note: json_of(row, "hold_note")?,
            first: match row.try_get::<Option<i64>, _>("first_order")? {
                Some(order) => Some(First {
                    order: u64::try_from(order).unwrap_or(0),
                    at: row.try_get::<Option<i64>, _>("first_at")?.unwrap_or(0),
                    by: json_at(row, "first_by")?,
                }),
                None => None,
            },
            orders: row.try_get("orders")?,
            // A record of what a worker said: one that does not parse is none.
            handoff: row
                .try_get::<Option<String>, _>("handoff")?
                .and_then(|text| serde_json::from_str(&text).ok()),
            settings: TaskSettings::default(),
        };
        stored.derive_state();
        Ok(stored)
    }

    async fn select(
        &self,
        filter: &str,
        bind: Option<&str>,
    ) -> Result<Vec<StoredTask>, sqlx::Error> {
        let mut tx = self.db.begin_read().await?;
        let mut read = Reading::cached(&self.db, &mut tx).await?;
        let mut blocks = self.blocks_in(&mut read).await?;
        let sql = format!("SELECT {COLUMNS} FROM queue_tasks WHERE tenant_id = $1{filter}");
        let query = Keyed {
            select: &sql,
            key: "id",
            column: "id",
            group: "",
            order: &["coordinator_id", "position", "created_at", "id"],
        };
        let tenant = self.tenant();
        let binds: Vec<&str> = std::iter::once(tenant.as_str()).chain(bind).collect();
        read.keyed(&query, &binds)
            .await?
            .iter()
            .map(|row| {
                let id: String = row.try_get("id")?;
                Self::decode(row, blocks.remove(&id).unwrap_or_default())
            })
            .collect()
    }

    /// The tasks of `coordinator` (every queue with `None`), in queue order.
    pub fn list(&self, coordinator: Option<&str>) -> Result<Vec<StoredTask>, StoreError> {
        let filter = coordinator.map_or("", |_| " AND coordinator_id = $2");
        self.db.run(self.select(filter, coordinator))
    }

    /// One task.
    pub fn get(&self, id: &str) -> Result<Option<StoredTask>, StoreError> {
        Ok(self.db.run(self.select(" AND id = $2", Some(id)))?.pop())
    }

    /// The task whose worker is `unit`.
    pub fn of_unit(&self, unit: &str) -> Result<Option<StoredTask>, StoreError> {
        Ok(self
            .db
            .run(self.select(" AND unit_id = $2", Some(unit)))?
            .pop())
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
        self.enqueue_for_issue(coordinator, new, None, selection, now)
    }

    /// [`Self::enqueue`] of a task that works on `issue`: its repository's label and number.
    pub fn enqueue_for_issue(
        &self,
        coordinator: &str,
        new: Enqueue<'_>,
        issue: Option<(&str, u64)>,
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
                tasks.push(Self::decode(row, BTreeSet::new())?.task);
            }
            if let Err(refused) = enqueue_check(new, &tasks, selection) {
                return Ok(Err(refused));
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
                 started_at, phase, phase_since, issue_repository, issue_number) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'queued', NULL, 1, NULL, $9, \
                 $9, NULL, 'todo', $9, $10, $11)",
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
            .bind(issue.map(|(repository, _)| repository.to_owned()))
            .bind(issue.and_then(|(_, number)| i64::try_from(number).ok()))
            .execute(&mut *tx)
            .await?;
            tx.commit().await?;
            Ok(Ok(()))
        })?;
        match outcome {
            Ok(()) => Ok(Ok(self
                .get(&id)?
                .ok_or_else(|| self.db.corrupt("an enqueued task is gone"))?)),
            Err(refused) => Ok(Err(refused)),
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

    /// Link the unit a start created.
    ///
    /// The worker of a task that was put on hold while it started has not read its brief: it reads it
    /// once the task was resumed and has room again (#2956 FR-031), also when the resume came first.
    pub fn link_unit(&self, id: &str, unit: &str) -> Result<bool, StoreError> {
        self.db.run(async {
            let tenant = self.tenant();
            let mut tx = self.db.begin_write().await?;
            super::board_store::lock_board_in(&mut tx, &tenant).await?;
            let linked = link_unit_in(&mut tx, &tenant, id, unit).await?;
            let sql = "SELECT on_hold_at, on_hold_by FROM queue_tasks \
                       WHERE tenant_id = $1 AND id = $2 \
                       AND (on_hold_at IS NOT NULL OR resumed_at IS NOT NULL)";
            let held = sqlx::query(sql).bind(tenant.clone()).bind(id.to_owned());
            if let Some(row) = held.fetch_optional(&mut *tx).await?.filter(|_| linked) {
                if let Some(held_at) = row.try_get("on_hold_at")? {
                    let note = HoldNote {
                        held_at,
                        by: json_at(&row, "on_hold_by")?,
                        resumed_at: None,
                        cut_off: false,
                        told: None,
                    };
                    self.set_hold_note(&mut tx, id, &note).await?;
                }
                sqlx::query("UPDATE units SET brief_due = 1 WHERE tenant_id = $1 AND id = $2")
                    .bind(tenant)
                    .bind(unit.to_owned())
                    .execute(&mut *tx)
                    .await?;
            }
            tx.commit().await?;
            Ok(linked)
        })
    }

    /// Record what the project missed when a start of `id` was refused, or that the last start was
    /// not refused for that (#2816). Only a task in TODO holds one: a start and an end clear it.
    pub fn set_start_refusal(
        &self,
        id: &str,
        refused: Option<&AccessRefusal>,
    ) -> Result<(), StoreError> {
        let text = refused.and_then(|r| serde_json::to_string(r).ok());
        self.update(
            "UPDATE queue_tasks SET start_refusal = $3 \
             WHERE tenant_id = $1 AND id = $2 AND phase = 'todo'",
            vec![text],
            id,
        )
        .map(|_| ())
    }

    /// Record why the flow of the project keeps `id` from starting, or that it does not (#3060). Only a
    /// task in TODO holds it: a start and an end clear it.
    pub fn set_flow_refusal(
        &self,
        id: &str,
        refused: Option<&FlowRefusal>,
    ) -> Result<(), StoreError> {
        let text = refused.and_then(|r| serde_json::to_string(r).ok());
        self.update(
            "UPDATE queue_tasks SET flow_refusal = $3 \
             WHERE tenant_id = $1 AND id = $2 AND phase = 'todo'",
            vec![text],
            id,
        )
        .map(|_| ())
    }

    /// Forgets what `coordinator` was offered, so that it is news to it again: its own `start_task`
    /// does this, started or refused (#3230 FR-015). Auto-start does not.
    pub fn forget_offers(&self, coordinator: &str) -> Result<(), StoreError> {
        self.offers().remove_coordinator(coordinator)
    }

    /// Remember that `coordinator` waits for capacity (#2883): only such a coordinator is told
    /// `capacity_free`. After a refused start, or after an offer to it was withdrawn (#3230). The
    /// offers it read stay: the coordinator's own `start_task` removes them.
    pub fn mark_capacity_refused(&self, coordinator: &str, now: i64) -> Result<(), StoreError> {
        self.db.run(async {
            sqlx::query(
                "INSERT INTO capacity_refusals (tenant_id, coordinator_id, refused_at) \
                 VALUES ($1, $2, $3) ON CONFLICT (tenant_id, coordinator_id) \
                 DO UPDATE SET refused_at = excluded.refused_at",
            )
            .bind(self.tenant())
            .bind(coordinator.to_owned())
            .bind(now)
            .execute(self.db.pool())
            .await
            .map(|_| ())
        })
    }

    /// The coordinators remembered as refused for capacity.
    pub fn capacity_refused(&self) -> Result<Vec<String>, StoreError> {
        self.db.run(async {
            let rows: Vec<(String,)> = sqlx::query_as(
                "SELECT coordinator_id FROM capacity_refusals WHERE tenant_id = $1 \
                 ORDER BY coordinator_id",
            )
            .bind(self.tenant())
            .fetch_all(self.db.pool())
            .await?;
            Ok(rows.into_iter().map(|(c,)| c).collect())
        })
    }

    /// Forget the refusal of `coordinator`: it was told, or its start succeeded.
    pub fn clear_capacity_refused(&self, coordinator: &str) -> Result<(), StoreError> {
        self.db.run(async {
            sqlx::query(
                "DELETE FROM capacity_refusals WHERE tenant_id = $1 AND coordinator_id = $2",
            )
            .bind(self.tenant())
            .bind(coordinator.to_owned())
            .execute(self.db.pool())
            .await
            .map(|_| ())
        })
    }

    /// Hold `id` out of auto-start (its start failed), or release it (#2910).
    pub fn set_held(&self, id: &str, held: bool) -> Result<(), StoreError> {
        self.db.run(async {
            sqlx::query(
                "UPDATE queue_tasks SET auto_start_held = $3 WHERE tenant_id = $1 AND id = $2",
            )
            .bind(self.tenant())
            .bind(id.to_owned())
            .bind(i64::from(held))
            .execute(self.db.pool())
            .await
            .map(|_| ())
        })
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
