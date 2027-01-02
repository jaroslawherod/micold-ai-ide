//! The hand-off of each finished task (#3060, FR-028, migration 0047, `task_hand_offs`). The board makes the
//! row when it moves a task to Done; [`super::hand_offs`] and the worker's report change it.

use crate::platform::store::{Keyed, Reading};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use micold_core::coordination::board::{Change, Phase};
use micold_core::coordination::hand_off::{HandOff, HandOffOutcome, HandOffState};
use micold_core::coordination::message::{NewMessage, StoredMessage};
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::StoreError;
use sqlx::{AnyConnection, Row};

use crate::platform::store::StoreHandle;

/// The hand-offs of one tenant.
pub struct SqlHandOffsStore {
    db: Arc<StoreHandle>,
    tenant: TenantId,
}

const COLUMNS: &str = "task_id, state, tries, due_since, prompted_at, outcome, note";

impl SqlHandOffsStore {
    /// The hand-offs of `tenant` in `db`.
    pub fn new(db: Arc<StoreHandle>, tenant: TenantId) -> Self {
        Self { db, tenant }
    }

    fn tenant(&self) -> String {
        self.tenant.as_str().to_owned()
    }

    /// Forgets the hand-off of `task`, whose report sent it back to IMPLEMENT: nothing of it is
    /// left to settle (#3159).
    pub fn remove(&self, task: &str) -> Result<(), StoreError> {
        self.db.run(async {
            sqlx::query("DELETE FROM task_hand_offs WHERE tenant_id = $1 AND task_id = $2")
                .bind(self.tenant())
                .bind(task.to_owned())
                .execute(self.db.pool())
                .await
        })?;
        Ok(())
    }

    /// The hand-off of `task`; `None` for one that has none.
    pub fn get(&self, task: &str) -> Result<Option<HandOff>, StoreError> {
        let mut all = self.read("AND task_id = $2", Some(task))?;
        Ok(all.remove(task))
    }

    /// The hand-offs that still need their worker, by task.
    pub fn open(&self) -> Result<BTreeMap<String, HandOff>, StoreError> {
        self.read("AND state IN ('due', 'running')", None)
    }

    /// Those that are over and whose end is not settled yet: the issue was not read, or the coordinator
    /// not told.
    pub fn unsettled(&self) -> Result<BTreeMap<String, HandOff>, StoreError> {
        self.read("AND state IN ('ended', 'given_up') AND told = 0", None)
    }

    fn read(
        &self,
        only: &str,
        task: Option<&str>,
    ) -> Result<BTreeMap<String, HandOff>, StoreError> {
        let sql = format!("SELECT {COLUMNS} FROM task_hand_offs WHERE tenant_id = $1 {only}");
        let query = Keyed {
            select: &sql,
            key: "task_id",
            column: "task_id",
            group: "",
            order: &[],
        };
        let tenant = self.tenant();
        let binds: Vec<&str> = std::iter::once(tenant.as_str()).chain(task).collect();
        let rows = self.db.run(self.db.select_keyed(&query, &binds))?;
        let read = |row: &std::sync::Arc<sqlx::any::AnyRow>| self.decode(row);
        rows.iter().map(read).collect()
    }

    fn decode(&self, row: &sqlx::any::AnyRow) -> Result<(String, HandOff), StoreError> {
        let read = || -> Result<_, sqlx::Error> {
            let outcome: Option<String> = row.try_get("outcome")?;
            Ok((
                row.try_get::<String, _>("task_id")?,
                row.try_get::<String, _>("state")?,
                HandOff {
                    state: HandOffState::Due,
                    tries: u32::try_from(row.try_get::<i64, _>("tries")?).unwrap_or(u32::MAX),
                    since: row.try_get("due_since")?,
                    prompted_at: row.try_get("prompted_at")?,
                    outcome: outcome.as_deref().and_then(HandOffOutcome::parse),
                    note: row.try_get("note")?,
                },
            ))
        };
        let (task, state, hand_off) = self.db.run(async { read() })?;
        let state = HandOffState::parse(&state).ok_or_else(|| {
            self.db
                .corrupt(format!("the hand-off of {task} is {state:?}"))
        })?;
        Ok((task, HandOff { state, ..hand_off }))
    }

    /// Stores `after` as the hand-off of `task` if it is still `before`: the look at the worker and its
    /// report may both have read that. Whether it was.
    pub fn change(
        &self,
        task: &str,
        before: &HandOff,
        after: &HandOff,
    ) -> Result<bool, StoreError> {
        let changed = self.db.run(async {
            sqlx::query(
                "UPDATE task_hand_offs SET state = $6, tries = $7, due_since = $8, prompted_at = $9, \
                 outcome = $10, note = $11 WHERE tenant_id = $1 AND task_id = $2 AND state = $3 \
                 AND tries = $4 AND due_since = $5",
            )
            .bind(self.tenant())
            .bind(task.to_owned())
            .bind(before.state.as_str())
            .bind(i64::from(before.tries))
            .bind(before.since)
            .bind(after.state.as_str())
            .bind(i64::from(after.tries))
            .bind(after.since)
            .bind(after.prompted_at)
            .bind(after.outcome.map(HandOffOutcome::as_str))
            .bind(after.note.clone())
            .execute(self.db.pool())
            .await
        })?;
        Ok(changed.rows_affected() == 1)
    }

    /// The end of the hand-off of `task` is settled, and `message` is what its coordinator is told of it:
    /// both or nothing. The message, when it was not stored before.
    pub fn settle(
        &self,
        task: &str,
        message: Option<&NewMessage>,
        now: i64,
    ) -> Result<Option<StoredMessage>, StoreError> {
        self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            let settled = sqlx::query(
                "UPDATE task_hand_offs SET told = 1 WHERE tenant_id = $1 AND task_id = $2 AND told = 0",
            )
            .bind(self.tenant())
            .bind(task.to_owned())
            .execute(&mut *tx)
            .await?;
            let stored = match message.filter(|_| settled.rows_affected() == 1) {
                Some(message) => {
                    super::messages_store::tell_in(&mut tx, self.tenant.as_str(), message, now)
                        .await?
                }
                None => None,
            };
            tx.commit().await?;
            Ok(stored)
        })
    }
}

/// Makes the hand-off due of each task that `changes` moved to Done and that has a stored flow, in the
/// caller's transaction: one that started before there were flows closes as it did then.
pub(super) async fn begin_in(
    conn: &mut AnyConnection,
    tenant: &str,
    changes: &[Change],
    now: i64,
) -> Result<BTreeSet<String>, sqlx::Error> {
    let mut begun = BTreeSet::new();
    for change in changes {
        let Change::Moved {
            item,
            to: Phase::Handoff,
            ..
        } = change
        else {
            continue;
        };
        let due = HandOff::due(now);
        let made = sqlx::query(
            "INSERT INTO task_hand_offs (tenant_id, task_id, state, tries, due_since, told) \
             SELECT tenant_id, task_id, $3, 0, $4, 0 FROM task_flows \
             WHERE tenant_id = $1 AND task_id = $2 ON CONFLICT (tenant_id, task_id) DO UPDATE \
             SET state = excluded.state, tries = 0, due_since = excluded.due_since, \
             prompted_at = NULL, outcome = NULL, note = NULL, told = 0",
        )
        .bind(tenant.to_owned())
        .bind(item.clone())
        .bind(due.state.as_str())
        .bind(due.since)
        .execute(&mut *conn)
        .await?;
        if made.rows_affected() == 1 {
            begun.insert(item.clone());
        }
    }
    Ok(begun)
}

/// The tasks whose hand-off still needs its worker.
pub(super) async fn open_in(
    read: &mut Reading<'_>,
    tenant: &str,
) -> Result<BTreeSet<String>, sqlx::Error> {
    let query = Keyed {
        select: "SELECT task_id FROM task_hand_offs WHERE tenant_id = $1 \
             AND state IN ('due', 'running')",
        key: "task_id",
        column: "task_id",
        group: "",
        order: &[],
    };
    let rows = read.keyed(&query, &[tenant]).await?;
    rows.iter().map(|row| row.try_get(0)).collect()
}
