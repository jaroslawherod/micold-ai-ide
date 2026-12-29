//! What the store says about a session whose token use arrives (#3141, contracts/link.md *Storing*
//! 2 and *The part of a task's request*): whose it is, its task's moves, and the messages that
//! waited for its coordinator. Reads only, in the caller's transaction.

use micold_core::sessions::token_use::part::{Message, Move};
use sqlx::{AnyConnection, Row};

/// Whose a session is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionOwner {
    /// A unit's: a worker's, or a session on a shared machine.
    Unit {
        unit: String,
        task: Option<String>,
        project: String,
        handed_by: String,
    },
    Coordinator {
        coordinator: String,
    },
    /// On a worker's daemon, whose unit is not linked to it yet.
    Unlinked,
    /// Its project is the batch's.
    Other,
}

pub async fn session_owner(
    conn: &mut AnyConnection,
    tenant: &str,
    daemon: &str,
    session: &str,
) -> Result<SessionOwner, sqlx::Error> {
    let unit = sqlx::query(
        "SELECT u.id, u.project, u.coordinator_id, t.id AS task_id FROM units u \
         LEFT JOIN queue_tasks t ON t.tenant_id = u.tenant_id AND t.unit_id = u.id \
         WHERE u.tenant_id = $1 AND u.session_id = $2 ORDER BY u.created_at DESC, u.id",
    )
    .bind(tenant.to_owned())
    .bind(session.to_owned())
    .fetch_optional(&mut *conn)
    .await?;
    if let Some(row) = unit {
        return Ok(SessionOwner::Unit {
            unit: row.try_get("id")?,
            task: row.try_get("task_id")?,
            project: row.try_get("project")?,
            handed_by: row.try_get("coordinator_id")?,
        });
    }
    let coordinator: Option<String> = sqlx::query_scalar(
        "SELECT coordinator_id FROM coordinator_runtime WHERE tenant_id = $1 AND session_id = $2",
    )
    .bind(tenant.to_owned())
    .bind(session.to_owned())
    .fetch_optional(&mut *conn)
    .await?;
    if let Some(coordinator) = coordinator {
        return Ok(SessionOwner::Coordinator { coordinator });
    }
    let pods: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM worker_pods WHERE tenant_id = $1 AND instance = $2",
    )
    .bind(tenant.to_owned())
    .bind(daemon.to_owned())
    .fetch_one(&mut *conn)
    .await?;
    Ok(if pods > 0 {
        SessionOwner::Unlinked
    } else {
        SessionOwner::Other
    })
}

/// The moves of `task`, in the order of their `seq`.
pub async fn task_moves(
    conn: &mut AnyConnection,
    tenant: &str,
    task: &str,
) -> Result<Vec<Move>, sqlx::Error> {
    // A move of before #3141 has its time in seconds only.
    let rows = sqlx::query(
        "SELECT to_phase, cause, COALESCE(at_ms, at * 1000) AS at_ms FROM board_moves \
         WHERE tenant_id = $1 AND task_id = $2 ORDER BY seq",
    )
    .bind(tenant.to_owned())
    .bind(task.to_owned())
    .fetch_all(&mut *conn)
    .await?;
    rows.iter()
        .map(|row| {
            Ok(Move {
                at_ms: row.try_get("at_ms")?,
                to_phase: row.try_get("to_phase")?,
                cause: row.try_get("cause")?,
            })
        })
        .collect()
}

/// The messages to `coordinator` that waited at `at_ms`: made by then and, before that second,
/// neither acknowledged, answered, dismissed nor left by their asker.
pub async fn waiting_messages(
    conn: &mut AnyConnection,
    tenant: &str,
    coordinator: &str,
    at_ms: i64,
) -> Result<Vec<Message>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT m.kind, m.event_type, m.created_at, s.acked_at, a.created_at AS answered_at, \
         s.dismissed_at, s.asker_gone_at FROM messages m \
         LEFT JOIN message_state s ON s.tenant_id = m.tenant_id AND s.message_id = m.id \
         LEFT JOIN messages a ON a.tenant_id = s.tenant_id AND a.id = s.answer_id \
         WHERE m.tenant_id = $1 AND m.coordinator_id = $2 AND m.to_session IS NULL \
         AND m.created_at <= $3 \
         AND (s.acked_at IS NULL OR s.acked_at >= $3) \
         AND (a.created_at IS NULL OR a.created_at >= $3) \
         AND (s.dismissed_at IS NULL OR s.dismissed_at >= $3) \
         AND (s.asker_gone_at IS NULL OR s.asker_gone_at >= $3) ORDER BY m.seq",
    )
    .bind(tenant.to_owned())
    .bind(coordinator.to_owned())
    .bind(at_ms.div_euclid(1000))
    .fetch_all(&mut *conn)
    .await?;
    rows.iter()
        .map(|row| {
            Ok(Message {
                kind: row.try_get("kind")?,
                event_type: row.try_get("event_type")?,
                created_at: row.try_get("created_at")?,
                acknowledged_at: row.try_get("acked_at")?,
                answered_at: row.try_get("answered_at")?,
                dismissed_at: row.try_get("dismissed_at")?,
                left_at: row.try_get("asker_gone_at")?,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::store::StoreHandle;
    use std::sync::Arc;

    fn store(rows: &[&str]) -> (tempfile::TempDir, Arc<StoreHandle>) {
        let dir = tempfile::tempdir().unwrap();
        let handle = StoreHandle::open_sqlite(dir.path()).unwrap();
        for sql in rows {
            handle
                .block_on(async { sqlx::raw_sql(sql).execute(handle.pool()).await })
                .unwrap()
                .unwrap_or_else(|e| panic!("{sql}: {e}"));
        }
        (dir, handle)
    }

    fn read<T>(
        handle: &StoreHandle,
        work: impl AsyncFnOnce(&mut AnyConnection) -> Result<T, sqlx::Error>,
    ) -> T {
        handle
            .block_on(async {
                let mut conn = handle.pool().acquire().await?;
                work(&mut conn).await
            })
            .unwrap()
            .unwrap()
    }

    #[test]
    fn a_tasks_moves_come_in_order_with_their_times_in_milliseconds() {
        let (_dir, db) = store(&[
            "INSERT INTO board_moves (tenant_id, seq, task_id, from_phase, to_phase, cause, at, at_ms) \
             VALUES ('default',2,'t1','plan','implement','planned',9,9500)",
            // A move of before the time in milliseconds.
            "INSERT INTO board_moves (tenant_id, seq, task_id, from_phase, to_phase, cause, at) \
             VALUES ('default',1,'t1','todo','plan','started',7)",
            "INSERT INTO board_moves (tenant_id, seq, task_id, from_phase, to_phase, cause, at) \
             VALUES ('default',3,'t2','todo','plan','started',8)",
        ]);
        let moves = read(&db, async |c| task_moves(c, "default", "t1").await);
        let of = |at_ms, to: &str, cause: &str| Move {
            at_ms,
            to_phase: to.into(),
            cause: cause.into(),
        };
        assert_eq!(
            moves,
            [
                of(7_000, "plan", "started"),
                of(9_500, "implement", "planned")
            ]
        );
    }

    #[test]
    fn a_session_is_its_units_its_coordinators_unlinked_or_the_batchs() {
        let (_dir, db) = store(&[
            "INSERT INTO coordinators (tenant_id, id) VALUES ('default','c1')",
            "INSERT INTO units (tenant_id, id, project, worktree, coordinator_id, attempt, state, \
             daemon_id, created_at, session_id) \
             VALUES ('default','u1','p1','w','c1',1,'running','d1',1,'s-task')",
            "INSERT INTO units (tenant_id, id, project, worktree, coordinator_id, attempt, state, \
             daemon_id, created_at, session_id) \
             VALUES ('default','u2','p1','w2','c1',1,'running','d1',1,'s-bare')",
            "INSERT INTO queue_tasks (tenant_id, id, coordinator_id, project, title, brief, \
             position, state, version, unit_id, created_at, updated_at) \
             VALUES ('default','t1','c1','p1','x','',1,'started',1,'u1',1,1)",
            "INSERT INTO coordinator_runtime (tenant_id, coordinator_id, placement, state, \
             series_started_at, session_id, updated_at) \
             VALUES ('default','c1','local','running',1,'s-coord',1)",
            "INSERT INTO worker_pods (tenant_id, unit_id, coordinator, project, branch, worktree, \
             start_id, state, instance, created_at, updated_at) \
             VALUES ('default','u9','c1','p1','b','w','s1','starting','d-pod',1,1)",
        ]);
        let owner = |daemon: &str, session: &str| {
            read(&db, async |c| {
                session_owner(c, "default", daemon, session).await
            })
        };
        let unit = |unit: &str, task: Option<&str>| SessionOwner::Unit {
            unit: unit.into(),
            task: task.map(Into::into),
            project: "p1".into(),
            handed_by: "c1".into(),
        };
        assert_eq!(owner("d-pod", "s-task"), unit("u1", Some("t1")));
        assert_eq!(owner("d1", "s-bare"), unit("u2", None));
        assert_eq!(
            owner("d1", "s-coord"),
            SessionOwner::Coordinator {
                coordinator: "c1".into()
            }
        );
        assert_eq!(owner("d-pod", "s-new"), SessionOwner::Unlinked);
        assert_eq!(owner("d1", "s-new"), SessionOwner::Other);
    }

    #[test]
    fn the_messages_that_waited_at_a_time() {
        let message = |id: &str, at: i64, to: &str| {
            format!(
                "INSERT INTO messages (tenant_id, id, kind, seq, created_at, coordinator_id, \
                 from_session, to_session, request_id, subject, body, event_type) \
                 VALUES ('default','{id}','event',(SELECT count(*) FROM messages),{at},'c1','f',{to},\
                 '{id}','','','{id}')"
            )
        };
        let state = |id: &str, column: &str, value: &str| {
            format!(
                "INSERT INTO message_state (tenant_id, message_id, {column}) \
                 VALUES ('default','{id}',{value})"
            )
        };
        let rows = [
            message("waits", 10, "NULL"),
            message("acked", 10, "NULL"),
            state("acked", "acked_at", "19"),
            message("answered", 10, "NULL"),
            message("answer", 19, "'f'"),
            state("answered", "answer_id", "'answer'"),
            message("dismissed", 10, "NULL"),
            state("dismissed", "dismissed_at", "19"),
            message("left", 10, "NULL"),
            state("left", "asker_gone_at", "19"),
            // The same second as the turn: not before it.
            message("same", 20, "NULL"),
            state("same", "acked_at", "20"),
            message("later", 21, "NULL"),
        ];
        let (_dir, db) = store(&rows.each_ref().map(String::as_str));
        let got = read(&db, async |c| {
            waiting_messages(c, "default", "c1", 20_999).await
        });
        let mut ids: Vec<&str> = got.iter().filter_map(|m| m.event_type.as_deref()).collect();
        ids.sort_unstable();
        assert_eq!(ids, ["same", "waits"]);
        let same = got
            .iter()
            .find(|m| m.event_type.as_deref() == Some("same"))
            .unwrap();
        assert_eq!((same.created_at, same.acknowledged_at), (20, Some(20)));
        assert_eq!(same.kind, "event");
    }
}
