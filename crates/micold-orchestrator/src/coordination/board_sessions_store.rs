//! What the board keeps of its workers' sessions (#2814 M2, migration 0027): that one is parked, who
//! claimed its resume, and the move of a unit and its messages to a session that replaces it.

use micold_core::coordination::unit::{StoredUnit, UnitId};
use micold_core::fleet::store::StoreError;
use sqlx::Row;

use crate::coordination::holds::{HoldNote, Named, Told};
use crate::coordination::queue_store::SqlQueueStore;

impl SqlQueueStore {
    /// Runs one statement about `unit`, whose `$1` is the tenant and `$2` the unit; whether it
    /// changed the row.
    fn on_unit(&self, unit: &UnitId, sql: &str, at: Option<i64>) -> Result<bool, StoreError> {
        let changed = self.db.run(async {
            let mut query = sqlx::query(sql).bind(self.tenant()).bind(unit.as_str());
            if let Some(at) = at {
                query = query.bind(at);
            }
            query.execute(self.db.pool()).await
        })?;
        Ok(changed.rows_affected() == 1)
    }

    /// Marks `unit` parked at `now`; a claimed resume of it is over. Its session is to be down, so its stop is
    /// due until [`Self::clear_stop_due`]: one that is lost is still made once the item is over (#3011).
    pub fn park_unit(&self, unit: &UnitId, now: i64) -> Result<bool, StoreError> {
        self.on_unit(unit, PARK, Some(now))
    }

    /// [`Self::park_unit`] unless its item `task` needs a session by now: judged under the lock of
    /// the board, so a return stored meanwhile is not parked.
    pub fn park(
        &self,
        units: &[StoredUnit],
        task: &str,
        unit: &UnitId,
        now: i64,
    ) -> Result<bool, StoreError> {
        self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            self.lock_board(&mut tx).await?;
            if self.wants_session_in(&mut tx, units, task).await? {
                return Ok(false);
            }
            let done = sqlx::query(PARK)
                .bind(self.tenant())
                .bind(unit.as_str())
                .bind(now)
                .execute(&mut *tx)
                .await?;
            tx.commit().await?;
            Ok(done.rows_affected() == 1)
        })
    }

    /// Marks the running worker `unit` of the held `task` parked at `now`, and notes for its resume when
    /// that cuts off a turn (#2956 research R6): judged under the lock of the board, so a resume stored
    /// meanwhile is not parked. Whether its session is to be stopped.
    pub fn park_held(
        &self,
        task: &str,
        unit: &UnitId,
        cut_off: bool,
        now: i64,
    ) -> Result<bool, StoreError> {
        self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            self.lock_board(&mut tx).await?;
            let held: Option<Option<String>> = sqlx::query_scalar(
                "SELECT hold_note FROM queue_tasks \
                 WHERE tenant_id = $1 AND id = $2 AND on_hold_at IS NOT NULL",
            )
            .bind(self.tenant())
            .bind(task)
            .fetch_optional(&mut *tx)
            .await?;
            let Some(note) = held else {
                return Ok(false);
            };
            sqlx::query(PARK)
                .bind(self.tenant())
                .bind(unit.as_str())
                .bind(now)
                .execute(&mut *tx)
                .await?;
            let note = note.and_then(|text| serde_json::from_str::<HoldNote>(&text).ok());
            if let Some(note) = note.filter(|_| cut_off) {
                let note = HoldNote { cut_off, ..note };
                self.set_hold_note(&mut tx, task, &note).await?;
            }
            tx.commit().await?;
            Ok(true)
        })
    }

    /// Parks at `now` the `unit` of an item that is over (#2814 FR-030): a session of it that runs
    /// later was started by a user. With `stop_due` its session is still to be stopped, noted in the
    /// same statement so that a restart between the park and the stop keeps it (#2886).
    pub fn park_over(&self, unit: &UnitId, stop_due: bool, now: i64) -> Result<bool, StoreError> {
        let due = i64::from(stop_due);
        let sql = format!(
            "UPDATE units SET parked_at = $3, stop_due = {due} WHERE tenant_id = $1 AND id = $2 \
             AND state IN ('running', 'done') AND parked_at IS NULL"
        );
        self.on_unit(unit, &sql, Some(now))
    }

    /// The parked `unit` is needed no more while its session runs or starts: its stop is due, and a start
    /// may still come up for a while after `now` (#3060 FR-030).
    pub fn stop_later(&self, unit: &UnitId, now: i64) -> Result<bool, StoreError> {
        let sql = "UPDATE units SET stop_due = 1, resume_started_at = $3 \
                   WHERE tenant_id = $1 AND id = $2 AND parked_at IS NOT NULL";
        self.on_unit(unit, sql, Some(now))
    }

    /// The stop of `unit` that was due is made, or its session is down.
    pub fn clear_stop_due(&self, unit: &UnitId) -> Result<bool, StoreError> {
        let sql = "UPDATE units SET stop_due = 0 WHERE tenant_id = $1 AND id = $2 AND stop_due = 1";
        self.on_unit(unit, sql, None)
    }

    /// The session of `unit` is live again and was told what it has to know.
    pub fn unpark_unit(&self, unit: &UnitId) -> Result<bool, StoreError> {
        self.on_unit(
            unit,
            "UPDATE units SET parked_at = NULL, resume_started_at = NULL, resume_failures = 0, \
             brief_due = 0, replace_known = NULL, stop_due = 0, go_on_due = 0 \
             WHERE tenant_id = $1 AND id = $2 AND parked_at IS NOT NULL",
            None,
        )
    }

    /// A person starts the session of the worker `named` at `now`, whose task is Done: it is theirs until
    /// they end it, and is parked no more (#3060 FR-035). The unit; none when its task is not Done.
    pub fn person_starts(&self, named: Named<'_>, now: i64) -> Result<Option<UnitId>, StoreError> {
        let Some((unit, _)) = self.finished_worker(named)? else {
            return Ok(None);
        };
        let sql =
            "UPDATE units SET person_since = $3, parked_at = NULL, resume_started_at = NULL, \
                   resume_failures = 0, stop_due = 0 WHERE tenant_id = $1 AND id = $2";
        self.on_unit(&unit, sql, Some(now))?;
        Ok(Some(unit))
    }

    /// The session of `unit` that a person started at `since` is over.
    pub(super) fn person_left(&self, unit: &UnitId, since: i64) -> Result<bool, StoreError> {
        let sql = "UPDATE units SET person_since = NULL \
                   WHERE tenant_id = $1 AND id = $2 AND person_since = $3";
        self.on_unit(unit, sql, Some(since))
    }

    /// A person ended `session`, which they had started when its task was finished.
    pub fn person_ended(&self, session: &str) -> Result<(), StoreError> {
        self.db.run(async {
            let sql = "UPDATE units SET person_since = NULL \
                       WHERE tenant_id = $1 AND session_id = $2 AND person_since IS NOT NULL";
            let query = sqlx::query(sql).bind(self.tenant());
            let query = query.bind(session.to_owned());
            query.execute(self.db.pool()).await.map(|_| ())
        })
    }

    /// Marks `unit` as to be told to go on (`due`), or notes that it was told (#2884).
    pub fn set_go_on_due(&self, unit: &UnitId, due: bool) -> Result<bool, StoreError> {
        let sql = if due {
            "UPDATE units SET go_on_due = 1 WHERE tenant_id = $1 AND id = $2 AND go_on_due = 0"
        } else {
            "UPDATE units SET go_on_due = 0 WHERE tenant_id = $1 AND id = $2 AND go_on_due = 1"
        };
        self.on_unit(unit, sql, None)
    }

    /// Notes that the session of `unit` was seen without a process (`down`), or takes the note back
    /// once the unit runs again (#2885).
    pub fn set_seen_down(&self, unit: &UnitId, down: bool) -> Result<bool, StoreError> {
        let sql = if down {
            "UPDATE units SET seen_down = 1 WHERE tenant_id = $1 AND id = $2 AND seen_down = 0"
        } else {
            "UPDATE units SET seen_down = 0 WHERE tenant_id = $1 AND id = $2 AND seen_down = 1"
        };
        self.on_unit(unit, sql, None)
    }

    /// Keeps the run of `unit`'s session (`SessionSummary::run`). A failed unit whose run is another
    /// one than the kept one was started again, whether or not its daemon was watched then (#3266).
    pub fn note_run(&self, unit: &UnitId, run: u32) -> Result<(), StoreError> {
        let sql =
            "UPDATE units SET seen_down = CASE WHEN state = 'failed' AND seen_run IS NOT NULL \
                   THEN 1 ELSE seen_down END, seen_run = $3 WHERE tenant_id = $1 AND id = $2 \
                   AND (seen_run IS NULL OR seen_run <> $3)";
        self.db.run(async {
            let query = sqlx::query(sql).bind(self.tenant()).bind(unit.to_string());
            query.bind(i64::from(run)).execute(self.db.pool()).await
        })?;
        Ok(())
    }

    /// Notes that `daemon` is back as another process, with which every session it had went: each of its
    /// failed units that is live again was started again (#2904).
    pub fn note_daemon_restarted(&self, daemon: &str) -> Result<(), StoreError> {
        self.note_failed_restarted(daemon, None)
    }

    /// Notes that `daemon` was asked to start `session` again, and to end it first when it was live: a
    /// failed unit of it that is live again was started again, whether or not the daemon was watched
    /// then (#2904).
    pub fn note_session_restarted(&self, daemon: &str, session: &str) -> Result<(), StoreError> {
        self.note_failed_restarted(daemon, Some(session))
    }

    fn note_failed_restarted(&self, daemon: &str, session: Option<&str>) -> Result<(), StoreError> {
        let sql = "UPDATE units SET seen_down = 1 WHERE tenant_id = $1 AND daemon_id = $2 \
                   AND state = 'failed' AND seen_down = 0 \
                   AND session_id = COALESCE($3, session_id)";
        self.db.run(async {
            let query = sqlx::query(sql).bind(self.tenant()).bind(daemon.to_owned());
            let query = query.bind(session.map(str::to_owned));
            query.execute(self.db.pool()).await
        })?;
        Ok(())
    }

    /// The worker of `task` was told of the hold since `held_at`, and of `told` with it.
    pub(super) fn resume_told(
        &self,
        task: &str,
        held_at: i64,
        told: Told,
    ) -> Result<(), StoreError> {
        self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            self.lock_board(&mut tx).await?;
            let sql = "SELECT hold_note FROM queue_tasks WHERE tenant_id = $1 AND id = $2 \
                       AND hold_note IS NOT NULL";
            let note: Option<String> = sqlx::query_scalar(sql)
                .bind(self.tenant())
                .bind(task)
                .fetch_optional(&mut *tx)
                .await?;
            let note = note.and_then(|text| serde_json::from_str::<HoldNote>(&text).ok());
            // One that was put on hold again meanwhile is told of that hold.
            if let Some(note) = note.filter(|n| n.held_at == held_at && n.untold().is_some()) {
                let told = Some(told);
                self.set_hold_note(&mut tx, task, &HoldNote { told, ..note })
                    .await?;
            }
            tx.commit().await
        })
    }

    pub(super) async fn set_hold_note(
        &self,
        tx: &mut sqlx::AnyConnection,
        task: &str,
        note: &HoldNote,
    ) -> Result<(), sqlx::Error> {
        let text = serde_json::to_string(note).map_err(|e| sqlx::Error::Encode(e.into()))?;
        sqlx::query("UPDATE queue_tasks SET hold_note = $3 WHERE tenant_id = $1 AND id = $2")
            .bind(self.tenant())
            .bind(task)
            .bind(text)
            .execute(tx)
            .await?;
        Ok(())
    }

    /// Claims the resume of the parked `unit` at `now`. Whether this run holds it.
    pub fn claim_resume(&self, unit: &UnitId, now: i64) -> Result<bool, StoreError> {
        self.on_unit(
            unit,
            "UPDATE units SET resume_started_at = $3 WHERE tenant_id = $1 AND id = $2 \
             AND state = 'running' AND parked_at IS NOT NULL AND resume_started_at IS NULL",
            Some(now),
        )
    }

    /// The resume claimed at `claimed` did not bring the session back: it counts, and the claim is
    /// free.
    pub fn resume_failed(&self, unit: &UnitId, claimed: i64) -> Result<bool, StoreError> {
        self.on_unit(
            unit,
            "UPDATE units SET resume_started_at = NULL, resume_failures = resume_failures + 1 \
             WHERE tenant_id = $1 AND id = $2 AND resume_started_at = $3",
            Some(claimed),
        )
    }

    /// The sessions that were in the workspace of `unit` before one was made to replace its own;
    /// none when none was made.
    pub fn replace_known(&self, unit: &UnitId) -> Result<Option<Vec<String>>, StoreError> {
        let stored: Option<Option<String>> = self.db.run(async {
            sqlx::query_scalar("SELECT replace_known FROM units WHERE tenant_id = $1 AND id = $2")
                .bind(self.tenant())
                .bind(unit.as_str())
                .fetch_optional(self.db.pool())
                .await
        })?;
        stored
            .flatten()
            .map(|text| serde_json::from_str(&text))
            .transpose()
            .map_err(|e| self.db.corrupt(format!("the sessions of a workspace: {e}")))
    }

    /// Stores [`Self::replace_known`] for the run that claimed `unit` at `claimed`, or with `None`
    /// takes it back: no session was made. Whether that run still holds the claim.
    pub fn set_replace_known(
        &self,
        unit: &UnitId,
        claimed: i64,
        known: Option<&[String]>,
    ) -> Result<bool, StoreError> {
        let known = known.map(|k| serde_json::json!(k).to_string());
        let changed = self.db.run(async {
            sqlx::query(
                "UPDATE units SET replace_known = $4 WHERE tenant_id = $1 AND id = $2 \
                 AND resume_started_at = $3",
            )
            .bind(self.tenant())
            .bind(unit.as_str())
            .bind(claimed)
            .bind(known)
            .execute(self.db.pool())
            .await
        })?;
        Ok(changed.rows_affected() == 1)
    }

    /// `task` waits, or does not, for room on its machine. Whether that is new.
    pub fn set_machine_wait(&self, task: &str, waits: bool) -> Result<bool, StoreError> {
        let changed = self.db.run(async {
            sqlx::query(
                "UPDATE queue_tasks SET machine_wait = $3 \
                 WHERE tenant_id = $1 AND id = $2 AND machine_wait <> $3",
            )
            .bind(self.tenant())
            .bind(task.to_owned())
            .bind(i64::from(waits))
            .execute(self.db.pool())
            .await
        })?;
        Ok(changed.rows_affected() == 1)
    }

    /// Makes `new` the session of `unit` in place of `old`, for the run that claimed it at
    /// `claimed`: its unread messages and its open questions move with it, in one transaction. The
    /// unit stays parked and claimed until the new session is live and has its brief.
    pub fn replace_session(
        &self,
        unit: &UnitId,
        old: &str,
        new: &str,
        claimed: i64,
    ) -> Result<bool, StoreError> {
        self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            let done = sqlx::query(
                "UPDATE units SET session_id = $5, resume_failures = 0, brief_due = 1, \
                 replace_known = NULL WHERE tenant_id = $1 AND id = $2 AND session_id = $3 \
                 AND resume_started_at = $4",
            )
            .bind(self.tenant())
            .bind(unit.as_str())
            .bind(old.to_owned())
            .bind(claimed)
            .bind(new.to_owned())
            .execute(&mut *tx)
            .await?;
            if done.rows_affected() != 1 {
                return Ok(false);
            }
            sqlx::query(
                "UPDATE messages SET from_session = $4 WHERE tenant_id = $1 AND unit_id = $2 \
                 AND from_session = $3 AND kind = 'question' AND id IN (SELECT message_id \
                 FROM message_state WHERE tenant_id = $1 AND answered_by IS NULL)",
            )
            .bind(self.tenant())
            .bind(unit.as_str())
            .bind(old.to_owned())
            .bind(new.to_owned())
            .execute(&mut *tx)
            .await?;
            self.forward_in(&mut tx).await?;
            tx.commit().await?;
            Ok(true)
        })
    }

    /// Sends the unread messages of a session that a unit no longer has to the one it has now: an
    /// answer may be stored while the session is replaced. The coordinator and the session of each.
    pub fn forward_messages(&self) -> Result<Vec<(String, String)>, StoreError> {
        let stray = self.db.run(async {
            sqlx::query(&format!("SELECT m.id {STRAY} LIMIT 1"))
                .bind(self.tenant())
                .fetch_optional(self.db.pool())
                .await
        })?;
        if stray.is_none() {
            return Ok(Vec::new());
        }
        self.db.run(async {
            let mut tx = self.db.begin_write().await?;
            let moved = self.forward_in(&mut tx).await?;
            tx.commit().await?;
            Ok(moved)
        })
    }

    async fn forward_in(
        &self,
        conn: &mut sqlx::AnyConnection,
    ) -> Result<Vec<(String, String)>, sqlx::Error> {
        let rows = sqlx::query(&format!(
            "SELECT m.id, m.coordinator_id, u.session_id {STRAY}"
        ))
        .bind(self.tenant())
        .fetch_all(&mut *conn)
        .await?;
        let mut readers = Vec::new();
        for row in &rows {
            let (id, session): (String, String) = (row.try_get("id")?, row.try_get("session_id")?);
            sqlx::query("UPDATE messages SET to_session = $3 WHERE tenant_id = $1 AND id = $2")
                .bind(self.tenant())
                .bind(id.clone())
                .bind(session.clone())
                .execute(&mut *conn)
                .await?;
            sqlx::query(
                "UPDATE message_state SET pointer_pending = 1 \
                 WHERE tenant_id = $1 AND message_id = $2",
            )
            .bind(self.tenant())
            .bind(id)
            .execute(&mut *conn)
            .await?;
            let reader = (row.try_get("coordinator_id")?, session);
            if !readers.contains(&reader) {
                readers.push(reader);
            }
        }
        Ok(readers)
    }
}

const PARK: &str = "UPDATE units SET parked_at = COALESCE(parked_at, $3), \
     resume_started_at = NULL, resume_failures = 0, replace_known = NULL, \
     stop_due = 1 WHERE tenant_id = $1 AND id = $2 AND state = 'running'";

/// The unread messages to a session that is not, or no longer, their unit's.
const STRAY: &str = "FROM messages m JOIN message_state s \
     ON s.tenant_id = m.tenant_id AND s.message_id = m.id \
     JOIN units u ON u.tenant_id = m.tenant_id AND u.id = m.unit_id \
     WHERE m.tenant_id = $1 AND u.state = 'running' AND u.session_id IS NOT NULL \
     AND m.to_session IS NOT NULL AND m.to_session <> u.session_id \
     AND s.acked_at IS NULL AND s.asker_gone_at IS NULL";
