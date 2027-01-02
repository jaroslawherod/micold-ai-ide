//! The orchestrator's coordinator and unit rows over the SQL store (#2450, migration 0017). The
//! daemon a unit runs on is a plain text column: no foreign key, so it outlives the daemon's
//! registry row (FR-007).

use crate::platform::store::Keyed;
use std::future::Future;
use std::sync::Arc;

use micold_core::coordination::coordinator::unix_now;
use micold_core::coordination::unit::{
    CoordinatorId, NewUnit, Parking, StoredUnit, UnitError, UnitId, UnitRecord, UnitState,
    IMPLICIT_COORDINATOR,
};
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::UnitStore;
use sqlx::any::AnyRow;
use sqlx::{AnyConnection, Row as _};

use crate::platform::store::{to_i64, to_u64, StoreHandle};

const COLUMNS: &str =
    "id, project, worktree, coordinator_id, attempt, state, pr, daemon_id, session_id, workspace";

/// What the board keeps of a unit's session (#2814 M2, migration 0027).
const PARKING: &str =
    "parked_at, resume_started_at, resume_failures, brief_due, go_on_due, seen_down, stop_due, \
     person_since";

/// The unit rows of one tenant.
pub struct SqlUnitStore {
    db: Arc<StoreHandle>,
    tenant: TenantId,
}

impl SqlUnitStore {
    /// The units of `tenant` in `db`.
    pub fn new(db: Arc<StoreHandle>, tenant: TenantId) -> Self {
        Self { db, tenant }
    }

    fn tenant(&self) -> String {
        self.tenant.as_str().to_owned()
    }

    /// A driver error: the live-unit index's violation is [`UnitError::LiveUnitExists`], read
    /// before `map_error` folds every constraint into one `Refused`.
    fn unit_error(&self, error: &sqlx::Error) -> UnitError {
        match error {
            sqlx::Error::Database(db) if db.is_unique_violation() => UnitError::LiveUnitExists,
            other => UnitError::Store(self.db.map_error(other)),
        }
    }

    fn run<T>(&self, work: impl Future<Output = Result<T, sqlx::Error>>) -> Result<T, UnitError> {
        self.db
            .block_on(work)?
            .map_err(|error| self.unit_error(&error))
    }

    fn decode(&self, row: &AnyRow) -> Result<Option<StoredUnit>, sqlx::Error> {
        let state: String = row.try_get("state")?;
        let id: String = row.try_get("id")?;
        let Some(state) = UnitState::parse(&state) else {
            tracing::warn!(unit = %id, "a stored unit has an unknown state: skipped, kept in place");
            return Ok(None);
        };
        let pr: Option<i64> = row.try_get("pr")?;
        let attempt: i64 = row.try_get("attempt")?;
        Ok(Some(StoredUnit {
            record: UnitRecord {
                id: UnitId::new(id),
                project: row.try_get("project")?,
                worktree: row.try_get("worktree")?,
                coordinator: CoordinatorId::new(row.try_get::<String, _>("coordinator_id")?),
                attempt: u32::try_from(attempt).unwrap_or(u32::MAX),
                state,
                pr: pr.map(to_u64),
            },
            daemon: row.try_get("daemon_id")?,
            session_id: row.try_get("session_id")?,
            workspace: row
                .try_get::<Option<String>, _>("workspace")?
                .and_then(|text| serde_json::from_str(&text).ok()),
            parking: Parking {
                at: row.try_get("parked_at")?,
                resume_started_at: row.try_get("resume_started_at")?,
                resume_failures: u32::try_from(row.try_get::<i64, _>("resume_failures")?)
                    .unwrap_or(u32::MAX),
                brief_due: row.try_get::<i64, _>("brief_due")? != 0,
                go_on_due: row.try_get::<i64, _>("go_on_due")? != 0,
                seen_down: row.try_get::<i64, _>("seen_down")? != 0,
                stop_due: row.try_get::<i64, _>("stop_due")? != 0,
            },
            person_since: row.try_get("person_since")?,
        }))
    }

    fn decode_all(&self, rows: &[std::sync::Arc<AnyRow>]) -> Result<Vec<StoredUnit>, UnitError> {
        let mut units = Vec::new();
        for row in rows {
            if let Some(unit) = self.decode(row).map_err(|e| self.unit_error(&e))? {
                units.push(unit);
            }
        }
        Ok(units)
    }
}

async fn insert_coordinator(conn: &mut AnyConnection, tenant: &str) -> Result<(), sqlx::Error> {
    // #2451 (FR-008): the record is named `implicit`, with no creator.
    sqlx::query(
        "INSERT INTO coordinators (tenant_id, id, name, created_at) VALUES ($1, $2, $3, $4) \
         ON CONFLICT DO NOTHING",
    )
    .bind(tenant.to_owned())
    .bind(IMPLICIT_COORDINATOR.to_owned())
    .bind(IMPLICIT_COORDINATOR.to_owned())
    .bind(unix_now())
    .execute(conn)
    .await?;
    Ok(())
}

/// Set the running unit `id` `stopped` in the caller's transaction; one that is over stays as it is.
pub(super) async fn stop_in(
    conn: &mut AnyConnection,
    tenant: &str,
    id: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE units SET state = 'stopped' WHERE tenant_id = $1 AND id = $2 AND state = 'running'",
    )
    .bind(tenant.to_owned())
    .bind(id.to_owned())
    .execute(conn)
    .await?;
    Ok(())
}

/// The running unit `id` has failed, and stays parked as it was, in the caller's transaction: its
/// worker did not come back (#2968).
pub(super) async fn fail_parked_in(
    conn: &mut AnyConnection,
    tenant: &str,
    id: &str,
    now: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE units SET state = 'failed', parked_at = COALESCE(parked_at, $3), \
         resume_started_at = NULL WHERE tenant_id = $1 AND id = $2 AND state = 'running'",
    )
    .bind(tenant.to_owned())
    .bind(id.to_owned())
    .bind(now)
    .execute(conn)
    .await?;
    Ok(())
}

/// The failed unit `id` runs again, parked, in the caller's transaction.
pub(super) async fn revive_in(
    conn: &mut AnyConnection,
    tenant: &str,
    id: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE units SET state = 'running', resume_started_at = NULL, resume_failures = 0, \
         replace_known = NULL WHERE tenant_id = $1 AND id = $2 AND state = 'failed'",
    )
    .bind(tenant.to_owned())
    .bind(id.to_owned())
    .execute(conn)
    .await?;
    Ok(())
}

/// Close the unit `id` in the caller's transaction, whatever its state.
pub(super) async fn close_in(
    conn: &mut AnyConnection,
    tenant: &str,
    id: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE units SET state = 'done' WHERE tenant_id = $1 AND id = $2")
        .bind(tenant.to_owned())
        .bind(id.to_owned())
        .execute(conn)
        .await?;
    Ok(())
}

/// Insert `new` as the running unit `id`, in the caller's transaction.
pub(super) async fn insert_in(
    conn: &mut AnyConnection,
    tenant: &str,
    id: &str,
    new: &NewUnit,
    now: i64,
) -> Result<(), sqlx::Error> {
    insert_coordinator(&mut *conn, tenant).await?;
    sqlx::query(&format!(
        "INSERT INTO units (tenant_id, {COLUMNS}, created_at) \
         VALUES ($1, $2, $3, $4, $5, 1, 'running', NULL, $6, $7, $8, $9)"
    ))
    .bind(tenant.to_owned())
    .bind(id.to_owned())
    .bind(new.project().to_owned())
    .bind(new.worktree().to_owned())
    .bind(new.coordinator().as_str().to_owned())
    .bind(new.daemon().to_owned())
    .bind(new.session_id().map(str::to_owned))
    .bind(new.workspace().and_then(|w| serde_json::to_string(w).ok()))
    .bind(now)
    .execute(conn)
    .await
    .map(|_| ())
}

impl UnitStore for SqlUnitStore {
    fn ensure_coordinator(&self) -> Result<CoordinatorId, UnitError> {
        self.run(async {
            let mut tx = self.db.begin_write().await?;
            insert_coordinator(&mut tx, self.tenant.as_str()).await?;
            tx.commit().await
        })?;
        Ok(CoordinatorId::implicit())
    }

    fn start_unit(&self, new: NewUnit) -> Result<StoredUnit, UnitError> {
        let id = uuid::Uuid::new_v4().to_string();
        let now = micold_core::fleet::startup_result::now_secs();
        self.run(async {
            let mut tx = self.db.begin_write().await?;
            insert_in(&mut tx, self.tenant.as_str(), &id, &new, to_i64(now)).await?;
            tx.commit().await
        })?;
        Ok(StoredUnit {
            record: UnitRecord {
                id: UnitId::new(id),
                project: new.project().to_owned(),
                worktree: new.worktree().to_owned(),
                coordinator: new.coordinator(),
                attempt: 1,
                state: UnitState::Running,
                pr: None,
            },
            daemon: new.daemon().to_owned(),
            session_id: new.session_id().map(str::to_owned),
            workspace: new.workspace().cloned(),
            parking: Parking::default(),
            person_since: None,
        })
    }

    fn live_unit(&self, project: &str, worktree: &str) -> Result<Option<StoredUnit>, UnitError> {
        let row = self.run(
            sqlx::query(&format!(
                "SELECT {COLUMNS}, {PARKING} FROM units \
                 WHERE tenant_id = $1 AND project = $2 AND worktree = $3 AND state = 'running'"
            ))
            .bind(self.tenant())
            .bind(project.to_owned())
            .bind(worktree.to_owned())
            .fetch_optional(self.db.pool()),
        )?;
        match row {
            Some(row) => self.decode(&row).map_err(|e| self.unit_error(&e)),
            None => Ok(None),
        }
    }

    fn units(&self) -> Result<Vec<StoredUnit>, UnitError> {
        let sql =
            format!("SELECT {COLUMNS}, {PARKING}, created_at FROM units WHERE tenant_id = $1");
        let query = Keyed {
            select: &sql,
            key: "id",
            column: "id",
            group: "",
            order: &["created_at", "id"],
        };
        let rows = self.run(self.db.select_keyed(&query, &[&self.tenant()]))?;
        self.decode_all(&rows)
    }

    fn set_state(&self, id: &UnitId, state: UnitState) -> Result<(), UnitError> {
        let found: Result<Result<(), UnitError>, UnitError> = self.run(async {
            let mut tx = self.db.begin_write().await?;
            let at: Option<(String, String)> = sqlx::query_as(
                "SELECT project, worktree FROM units WHERE tenant_id = $1 AND id = $2",
            )
            .bind(self.tenant())
            .bind(id.as_str().to_owned())
            .fetch_optional(&mut *tx)
            .await?;
            let Some((project, worktree)) = at else {
                return Ok(Err(UnitError::NotFound));
            };
            if state == UnitState::Running {
                let other: Option<String> = sqlx::query_scalar(
                    "SELECT id FROM units WHERE tenant_id = $1 AND project = $2 \
                     AND worktree = $3 AND state = 'running' AND id <> $4",
                )
                .bind(self.tenant())
                .bind(project)
                .bind(worktree)
                .bind(id.as_str().to_owned())
                .fetch_optional(&mut *tx)
                .await?;
                if other.is_some() {
                    return Ok(Err(UnitError::LiveUnitExists));
                }
            }
            sqlx::query("UPDATE units SET state = $1 WHERE tenant_id = $2 AND id = $3")
                .bind(state.as_str().to_owned())
                .bind(self.tenant())
                .bind(id.as_str().to_owned())
                .execute(&mut *tx)
                .await?;
            tx.commit().await?;
            Ok(Ok(()))
        });
        found?
    }

    fn set_pr(&self, id: &UnitId, pr: u64) -> Result<(), UnitError> {
        if pr < 1 {
            return Err(UnitError::Invalid("the PR number is below 1"));
        }
        let done = self.run(
            sqlx::query("UPDATE units SET pr = $1 WHERE tenant_id = $2 AND id = $3")
                .bind(to_i64(pr))
                .bind(self.tenant())
                .bind(id.as_str().to_owned())
                .execute(self.db.pool()),
        )?;
        if done.rows_affected() == 0 {
            return Err(UnitError::NotFound);
        }
        Ok(())
    }

    fn raise_attempt(&self, id: &UnitId) -> Result<u32, UnitError> {
        let attempt = self.run(async {
            let mut tx = self.db.begin_write().await?;
            let done = sqlx::query(
                "UPDATE units SET attempt = attempt + 1 WHERE tenant_id = $1 AND id = $2",
            )
            .bind(self.tenant())
            .bind(id.as_str().to_owned())
            .execute(&mut *tx)
            .await?;
            if done.rows_affected() == 0 {
                return Ok(None);
            }
            let attempt: i64 =
                sqlx::query_scalar("SELECT attempt FROM units WHERE tenant_id = $1 AND id = $2")
                    .bind(self.tenant())
                    .bind(id.as_str().to_owned())
                    .fetch_one(&mut *tx)
                    .await?;
            tx.commit().await?;
            Ok(Some(attempt))
        })?;
        let attempt = attempt.ok_or(UnitError::NotFound)?;
        Ok(u32::try_from(attempt).unwrap_or(u32::MAX))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROJECT: &str = "remote:github.com/acme/tool";

    fn store(dir: &std::path::Path) -> SqlUnitStore {
        SqlUnitStore::new(StoreHandle::open_sqlite(dir).unwrap(), TenantId::default())
    }

    fn new(worktree: &str) -> NewUnit {
        NewUnit::new(PROJECT, worktree, "d1").unwrap()
    }

    fn exec(store: &SqlUnitStore, sql: &'static str) {
        store
            .db
            .run(async { sqlx::query(sql).execute(store.db.pool()).await.map(|_| ()) })
            .unwrap();
    }

    fn count(store: &SqlUnitStore, table: &'static str) -> i64 {
        let row: (i64,) = store
            .db
            .run(async {
                sqlx::query_as(&format!("SELECT count(*) FROM {table}"))
                    .fetch_one(store.db.pool())
                    .await
            })
            .unwrap();
        row.0
    }

    /// #3513: the kept rows are ordered in Rust, as the database ordered them: by their age.
    #[test]
    fn units_are_listed_oldest_first_whatever_their_ids() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let ids: Vec<UnitId> = (0..8)
            .map(|i| store.start_unit(new(&format!("w{i}"))).unwrap().record.id)
            .collect();
        for (age, id) in ids.iter().rev().enumerate() {
            let sql = format!("UPDATE units SET created_at = {age} WHERE id = '{id}'");
            let written = store
                .db
                .block_on(sqlx::query(&sql).execute(store.db.pool()));
            written.unwrap().unwrap();
        }
        let listed: Vec<UnitId> = store
            .units()
            .unwrap()
            .into_iter()
            .map(|u| u.record.id)
            .collect();
        assert_eq!(listed, ids.into_iter().rev().collect::<Vec<_>>());
    }

    #[test]
    fn a_started_unit_is_stored_with_one_implicit_coordinator() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let a = store.start_unit(new("w1")).unwrap();
        store.start_unit(new("w2")).unwrap();
        assert_eq!(
            (
                a.record.attempt,
                a.record.state,
                a.record.pr,
                a.daemon.as_str()
            ),
            (1, UnitState::Running, None, "d1")
        );
        assert_eq!(a.record.coordinator, CoordinatorId::implicit());
        assert_eq!(count(&store, "coordinators"), 1);
        assert_eq!(store.units().unwrap().len(), 2);
        assert_eq!(store.live_unit(PROJECT, "w1").unwrap(), Some(a));
        assert_eq!(store.live_unit(PROJECT, "w3").unwrap(), None);
    }

    #[test]
    fn rows_survive_a_reopen_with_attempt_state_and_pr() {
        let dir = tempfile::tempdir().unwrap();
        let id = {
            let kept = store(dir.path());
            let unit = kept.start_unit(new("w1")).unwrap();
            kept.raise_attempt(&unit.record.id).unwrap();
            kept.set_pr(&unit.record.id, 12).unwrap();
            unit.record.id
        };
        let read = store(dir.path()).units().unwrap();
        assert_eq!(read.len(), 1);
        let unit = &read[0];
        assert_eq!(unit.record.id, id);
        assert_eq!(
            (unit.record.attempt, unit.record.state, unit.record.pr),
            (2, UnitState::Running, Some(12))
        );
    }

    #[test]
    fn a_second_live_unit_on_a_worktree_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        store.start_unit(new("w1")).unwrap();
        assert_eq!(
            store.start_unit(new("w1")).unwrap_err(),
            UnitError::LiveUnitExists
        );
        assert_eq!(count(&store, "units"), 1);
    }

    #[test]
    fn setting_running_beside_a_live_unit_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let old = store.start_unit(new("w1")).unwrap();
        store.set_state(&old.record.id, UnitState::Done).unwrap();
        store.start_unit(new("w1")).unwrap();
        assert_eq!(
            store.set_state(&old.record.id, UnitState::Running),
            Err(UnitError::LiveUnitExists)
        );
    }

    #[test]
    fn setting_a_live_unit_to_running_again_succeeds() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let unit = store.start_unit(new("w1")).unwrap();
        store
            .set_state(&unit.record.id, UnitState::Running)
            .unwrap();
        assert_eq!(store.live_unit(PROJECT, "w1").unwrap(), Some(unit));
    }

    #[test]
    fn an_ended_unit_is_not_the_live_unit() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let unit = store.start_unit(new("w1")).unwrap();
        for ended in [UnitState::Stopped, UnitState::Done, UnitState::Failed] {
            store.set_state(&unit.record.id, ended).unwrap();
            assert_eq!(store.live_unit(PROJECT, "w1").unwrap(), None, "{ended:?}");
        }
    }

    #[test]
    fn an_ended_unit_makes_room_for_a_new_row_and_stays_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let old = store.start_unit(new("w1")).unwrap();
        store.raise_attempt(&old.record.id).unwrap();
        store.set_state(&old.record.id, UnitState::Done).unwrap();
        let fresh = store.start_unit(new("w1")).unwrap();
        assert_eq!(fresh.record.attempt, 1);
        let all = store.units().unwrap();
        let kept = all.iter().find(|u| u.record.id == old.record.id).unwrap();
        assert_eq!(
            (kept.record.attempt, kept.record.state),
            (2, UnitState::Done)
        );
    }

    #[test]
    fn a_row_with_an_unknown_state_is_skipped_and_the_others_load() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        store.start_unit(new("w1")).unwrap();
        store.start_unit(new("w2")).unwrap();
        exec(
            &store,
            "UPDATE units SET state = 'wat' WHERE worktree = 'w2'",
        );
        let read = store.units().unwrap();
        assert_eq!(read.len(), 1);
        assert_eq!(read[0].record.worktree, "w1");
        assert_eq!(count(&store, "units"), 2, "the bad row is kept in place");
    }

    #[test]
    fn two_concurrent_raises_both_count() {
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(store(dir.path()));
        let id = store.start_unit(new("w1")).unwrap().record.id;
        let threads: Vec<_> = (0..2)
            .map(|_| {
                let (store, id) = (Arc::clone(&store), id.clone());
                std::thread::spawn(move || {
                    for _ in 0..5 {
                        store.raise_attempt(&id).unwrap();
                    }
                })
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }
        assert_eq!(store.units().unwrap()[0].record.attempt, 11);
    }

    #[test]
    fn removing_the_daemon_keeps_the_row() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        exec(
            &store,
            "INSERT INTO daemons VALUES ('default','d1','host','alpha',81,'[]','online',100,'u1')",
        );
        store.start_unit(new("w1")).unwrap();
        exec(&store, "DELETE FROM daemons WHERE id = 'd1'");
        let read = store.units().unwrap();
        assert_eq!((read.len(), read[0].daemon.as_str()), (1, "d1"));
    }

    #[test]
    fn an_unknown_unit_is_not_found() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let ghost = UnitId::new("ghost");
        assert_eq!(
            store.set_state(&ghost, UnitState::Done),
            Err(UnitError::NotFound)
        );
        assert_eq!(store.set_pr(&ghost, 1), Err(UnitError::NotFound));
        assert_eq!(store.raise_attempt(&ghost), Err(UnitError::NotFound));
    }

    #[test]
    fn empty_names_and_a_pr_below_one_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        assert!(matches!(
            NewUnit::new("", "w1", "d1"),
            Err(UnitError::Invalid(_))
        ));
        assert!(matches!(
            NewUnit::new(PROJECT, "", "d1"),
            Err(UnitError::Invalid(_))
        ));
        let unit = store.start_unit(new("w1")).unwrap();
        assert!(matches!(
            store.set_pr(&unit.record.id, 0),
            Err(UnitError::Invalid(_))
        ));
        assert_eq!(store.units().unwrap()[0].record.pr, None);
    }
}
