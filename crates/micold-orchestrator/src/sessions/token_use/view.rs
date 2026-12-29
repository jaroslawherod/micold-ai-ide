//! What a view of token use is made of (contracts/client-api.md §1): the sessions of a task, or one
//! session, with their days; [`micold_core::sessions::token_use::view`] adds them up.

use std::collections::{BTreeMap, BTreeSet};

use micold_core::fleet::record::TenantId;
use micold_core::platform::client_api::token_use::{
    Nothing, Period, Subject, SubjectKind, TokenUseView,
};
use micold_core::sessions::token_use::day::DayUse;
use micold_core::sessions::token_use::view::{view, SessionUse, SubjectUse};
use sqlx::{AnyConnection, Row};

use super::TokenUse;

/// A session as the list of sessions has it.
#[derive(Debug, Clone)]
pub struct Listed {
    pub name: String,
    pub daemon: Option<String>,
}

/// What the board says of a task.
struct Task {
    title: String,
    phase: Option<String>,
    started: bool,
}

/// A unit of the subject's sessions.
struct Unit {
    daemon: String,
}

/// A session's row.
struct Recorded {
    session: String,
    first_at: i64,
    last_at: i64,
    at_least: bool,
    incomplete: Option<String>,
    incomplete_at: Option<i64>,
}

impl TokenUse {
    /// The view of `subject`; `None` when nothing is known of it. `records_none` are the daemons
    /// of a release that records no token use, `names` what the daemons call the sessions they
    /// list. **Blocking.**
    pub(crate) fn view(
        &self,
        subject: &Subject,
        listed: Option<Listed>,
        records_none: &BTreeSet<String>,
        names: &BTreeMap<String, String>,
    ) -> Result<Option<TokenUseView>, String> {
        let tenant = TenantId::default();
        let read = self.db.run(async {
            let mut conn = self.db.pool().acquire().await?;
            read(&mut conn, tenant.as_str(), subject).await
        });
        let (task, units, recorded) = read.map_err(|e| e.to_string())?;
        if task.is_none() && units.is_empty() && recorded.is_empty() && listed.is_none() {
            return Ok(None);
        }

        let ended = task.as_ref().is_some_and(|t| {
            matches!(t.phase.as_deref(), Some("done" | "failed" | "cancelled")) && t.started
        });
        let daemons = units
            .iter()
            .map(|u| u.daemon.as_str())
            .chain(listed.iter().filter_map(|listed| listed.daemon.as_deref()));
        let nothing = if recorded
            .iter()
            .any(|r| r.0.incomplete.as_deref() == Some("other_cli"))
        {
            Nothing::OtherCli
        } else if recorded.is_empty() && ended {
            Nothing::BeforeRecording
        } else if recorded.is_empty() && daemons.clone().any(|d| records_none.contains(d)) {
            Nothing::OldDaemon
        } else {
            Nothing::NotYet
        };

        let name = match &task {
            Some(task) => Some(task.title.clone()),
            None => listed.map(|l| l.name),
        };
        let removed = name.is_none();
        let sessions = recorded
            .into_iter()
            .map(|(r, days)| SessionUse {
                name: names.get(&r.session).cloned(),
                id: r.session,
                first_at: r.first_at,
                last_at: r.last_at,
                incomplete: r.incomplete.map(|why| (why, r.incomplete_at)),
                at_least: r.at_least,
                task: None,
                days: days.into_iter().map(|day| (0, day)).collect(),
            })
            .collect();
        Ok(Some(view(SubjectUse {
            subject: subject.clone(),
            name,
            removed,
            nothing_if_empty: nothing,
            period: Period::All,
            today: 0,
            sessions,
            tasks: BTreeMap::new(),
            beside: Vec::new(),
            coordinators: Vec::new(),
        })))
    }
}

type Read = (Option<Task>, Vec<Unit>, Vec<(Recorded, Vec<DayUse>)>);

async fn read(
    conn: &mut AnyConnection,
    tenant: &str,
    subject: &Subject,
) -> Result<Read, sqlx::Error> {
    let task = match subject.kind {
        SubjectKind::Session | SubjectKind::Project | SubjectKind::Coordinator => None,
        SubjectKind::Task => sqlx::query(
            "SELECT title, phase, started_at FROM queue_tasks WHERE tenant_id = $1 AND id = $2",
        )
        .bind(tenant.to_owned())
        .bind(subject.id.clone())
        .fetch_optional(&mut *conn)
        .await?
        .map(|row| {
            Ok::<_, sqlx::Error>(Task {
                title: row.try_get("title")?,
                phase: row.try_get("phase")?,
                started: row.try_get::<Option<i64>, _>("started_at")?.is_some(),
            })
        })
        .transpose()?,
    };
    let (units, sessions) = match subject.kind {
        SubjectKind::Task => (
            "SELECT u.daemon_id FROM queue_tasks t JOIN units u \
             ON u.tenant_id = t.tenant_id AND u.id = t.unit_id \
             WHERE t.tenant_id = $1 AND t.id = $2 AND u.session_id IS NOT NULL",
            "SELECT session_id, first_at, last_at, at_least, incomplete, incomplete_at \
             FROM token_use_sessions WHERE tenant_id = $1 AND task_id = $2 \
             ORDER BY first_at, session_id",
        ),
        // T069 selects a project's and a coordinator's.
        SubjectKind::Project | SubjectKind::Coordinator => {
            return Ok((None, Vec::new(), Vec::new()))
        }
        SubjectKind::Session => (
            "SELECT daemon_id FROM units WHERE tenant_id = $1 AND session_id = $2",
            "SELECT session_id, first_at, last_at, at_least, incomplete, incomplete_at \
             FROM token_use_sessions WHERE tenant_id = $1 AND session_id = $2",
        ),
    };
    let units = sqlx::query(units)
        .bind(tenant.to_owned())
        .bind(subject.id.clone())
        .fetch_all(&mut *conn)
        .await?
        .into_iter()
        .map(|row| {
            Ok(Unit {
                daemon: row.try_get("daemon_id")?,
            })
        })
        .collect::<Result<Vec<_>, sqlx::Error>>()?;
    let rows = sqlx::query(sessions)
        .bind(tenant.to_owned())
        .bind(subject.id.clone())
        .fetch_all(&mut *conn)
        .await?;
    let mut recorded = Vec::new();
    for row in rows {
        let session = Recorded {
            session: row.try_get("session_id")?,
            first_at: row.try_get("first_at")?,
            last_at: row.try_get("last_at")?,
            at_least: row.try_get::<i64, _>("at_least")? != 0,
            incomplete: row.try_get("incomplete")?,
            incomplete_at: row.try_get("incomplete_at")?,
        };
        let bodies: Vec<String> = sqlx::query_scalar(
            "SELECT body FROM token_use_days WHERE tenant_id = $1 AND session_id = $2 ORDER BY day",
        )
        .bind(tenant.to_owned())
        .bind(session.session.clone())
        .fetch_all(&mut *conn)
        .await?;
        let days = bodies
            .iter()
            .filter(|b| !b.is_empty())
            .map(|b| DayUse::from_json(b).map_err(|e| sqlx::Error::Decode(Box::new(e))))
            .collect::<Result<Vec<_>, _>>()?;
        recorded.push((session, days));
    }
    Ok((task, units, recorded))
}
