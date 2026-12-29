//! The rows of the token-use tables (migration 0048), each in the caller's transaction.

use micold_core::sessions::token_use::day::DayUse;
use sqlx::{AnyConnection, Row};

/// A session's row, as far as it says whose the session is. What it says first stays.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct SessionRow {
    pub project: Option<String>,
    pub coordinator: Option<String>,
    pub handed_by: Option<String>,
    pub task: Option<String>,
    pub unit: Option<String>,
}

pub(super) async fn session_row(
    conn: &mut AnyConnection,
    tenant: &str,
    session: &str,
) -> Result<Option<SessionRow>, sqlx::Error> {
    let row = sqlx::query(
        "SELECT project, coordinator_id, handed_by, task_id, unit_id FROM token_use_sessions \
         WHERE tenant_id = $1 AND session_id = $2",
    )
    .bind(tenant.to_owned())
    .bind(session.to_owned())
    .fetch_optional(&mut *conn)
    .await?;
    row.map(|row| {
        Ok(SessionRow {
            project: row.try_get("project")?,
            coordinator: row.try_get("coordinator_id")?,
            handed_by: row.try_get("handed_by")?,
            task: row.try_get("task_id")?,
            unit: row.try_get("unit_id")?,
        })
    })
    .transpose()
}

/// What a batch says of its session.
pub(super) struct Seen<'a> {
    pub daemon: &'a str,
    pub terminal: bool,
    pub first_at: i64,
    pub last_at: i64,
    /// The two times are of requests; without one an existing row keeps its own.
    pub timed: bool,
    pub at_least: bool,
    pub incomplete: Option<&'a str>,
}

pub(super) async fn put_session(
    conn: &mut AnyConnection,
    tenant: &str,
    session: &str,
    owner: &SessionRow,
    seen: Seen<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO token_use_sessions (tenant_id, session_id, daemon_id, project, \
         coordinator_id, handed_by, task_id, unit_id, terminal, first_at, last_at, at_least, \
         incomplete, incomplete_at) \
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14) \
         ON CONFLICT (tenant_id, session_id) DO UPDATE SET \
         first_at = CASE WHEN $15 = 1 AND excluded.first_at < token_use_sessions.first_at \
             THEN excluded.first_at ELSE token_use_sessions.first_at END, \
         last_at = CASE WHEN $15 = 1 AND excluded.last_at > token_use_sessions.last_at \
             THEN excluded.last_at ELSE token_use_sessions.last_at END, \
         at_least = excluded.at_least, \
         incomplete = COALESCE(excluded.incomplete, token_use_sessions.incomplete), \
         incomplete_at = COALESCE(excluded.incomplete_at, token_use_sessions.incomplete_at)",
    )
    .bind(tenant.to_owned())
    .bind(session.to_owned())
    .bind(seen.daemon.to_owned())
    .bind(owner.project.clone())
    .bind(owner.coordinator.clone())
    .bind(owner.handed_by.clone())
    .bind(owner.task.clone())
    .bind(owner.unit.clone())
    .bind(i64::from(seen.terminal))
    .bind(seen.first_at)
    .bind(seen.last_at)
    .bind(i64::from(seen.at_least))
    .bind(seen.incomplete.map(str::to_owned))
    .bind(seen.incomplete.map(|_| seen.last_at))
    .bind(i64::from(seen.timed))
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Note request `id` as the session's; `false` when it is stored already.
pub(super) async fn new_request(
    conn: &mut AnyConnection,
    tenant: &str,
    id: &str,
    session: &str,
) -> Result<bool, sqlx::Error> {
    let done = sqlx::query(
        "INSERT INTO token_use_requests (tenant_id, request_id, session_id) VALUES ($1,$2,$3) \
         ON CONFLICT DO NOTHING",
    )
    .bind(tenant.to_owned())
    .bind(id.to_owned())
    .bind(session.to_owned())
    .execute(&mut *conn)
    .await?;
    Ok(done.rows_affected() > 0)
}

/// The session that request `id` is stored for.
pub(super) async fn request_session(
    conn: &mut AnyConnection,
    tenant: &str,
    id: &str,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT session_id FROM token_use_requests WHERE tenant_id = $1 AND request_id = $2",
    )
    .bind(tenant.to_owned())
    .bind(id.to_owned())
    .fetch_optional(&mut *conn)
    .await
}

/// The day of the session, locked until the transaction ends. The row is made first: two
/// writers on PostgreSQL then wait for one another also on a new day.
pub(super) async fn day(
    conn: &mut AnyConnection,
    postgres: bool,
    tenant: &str,
    session: &str,
    day: i64,
) -> Result<DayUse, sqlx::Error> {
    sqlx::query(
        "INSERT INTO token_use_days (tenant_id, session_id, day, body) VALUES ($1,$2,$3,'') \
         ON CONFLICT DO NOTHING",
    )
    .bind(tenant.to_owned())
    .bind(session.to_owned())
    .bind(day)
    .execute(&mut *conn)
    .await?;
    let lock = if postgres { " FOR UPDATE" } else { "" };
    let sql: &'static str = match lock {
        "" => {
            "SELECT body FROM token_use_days WHERE tenant_id = $1 AND session_id = $2 AND day = $3"
        }
        _ => {
            "SELECT body FROM token_use_days WHERE tenant_id = $1 AND session_id = $2 AND day = $3 \
             FOR UPDATE"
        }
    };
    let body: String = sqlx::query_scalar(sql)
        .bind(tenant.to_owned())
        .bind(session.to_owned())
        .bind(day)
        .fetch_one(&mut *conn)
        .await?;
    if body.is_empty() {
        return Ok(DayUse::default());
    }
    DayUse::from_json(&body).map_err(|e| sqlx::Error::Decode(Box::new(e)))
}

pub(super) async fn put_day(
    conn: &mut AnyConnection,
    tenant: &str,
    session: &str,
    day: i64,
    body: &DayUse,
) -> Result<(), sqlx::Error> {
    let body = body
        .to_json()
        .map_err(|e| sqlx::Error::Encode(Box::new(e)))?;
    sqlx::query(
        "UPDATE token_use_days SET body = $4 \
         WHERE tenant_id = $1 AND session_id = $2 AND day = $3",
    )
    .bind(tenant.to_owned())
    .bind(session.to_owned())
    .bind(day)
    .bind(body)
    .execute(&mut *conn)
    .await?;
    Ok(())
}
