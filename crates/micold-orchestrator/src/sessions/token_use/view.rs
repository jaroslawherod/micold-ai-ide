//! What a view of token use is made of (contracts/client-api.md §1): the sessions of a task, a
//! session, a project or a coordinator with their days, and what they are called;
//! [`micold_core::sessions::token_use::view`] adds them up.

use std::collections::{BTreeMap, BTreeSet};

use micold_core::fleet::record::TenantId;
use micold_core::platform::client_api::token_use::{
    CoordinatorLink, Nothing, Period, Subject, SubjectKind, TokenUseView,
};
use micold_core::sessions::token_use::day::DayUse;
use micold_core::sessions::token_use::suggest::Marks;
use micold_core::sessions::token_use::view::{view, SessionUse, SubjectUse};
use micold_core::workspaces::project_identity::ProjectIdentity;
use micold_core::workspaces::project_registry::ProjectEntry;
use sqlx::{AnyConnection, Row};

use super::TokenUse;
use crate::coordination::board::wall_ms;

const DAY_MS: i64 = 86_400_000;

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

/// A session's row.
struct Recorded {
    session: String,
    task: Option<String>,
    first_at: i64,
    last_at: i64,
    at_least: bool,
    incomplete: Option<String>,
    incomplete_at: Option<i64>,
    handed_by: Option<String>,
    days: Vec<(i64, DayUse)>,
}

/// What the store holds of a subject.
#[derive(Default)]
struct Found {
    /// A task of the board, for a task.
    task: Option<Task>,
    /// The name of a project or coordinator that is still there.
    name: Option<String>,
    /// The board, the registry or a unit knows it.
    known: bool,
    /// The daemons of a task's or session's units.
    daemons: Vec<String>,
    sessions: Vec<Recorded>,
    beside: Vec<Recorded>,
    /// The titles of the tasks of `sessions` and `beside`.
    tasks: BTreeMap<String, String>,
    coordinators: Vec<CoordinatorLink>,
    /// The marks of a project or coordinator.
    marks: Marks,
    /// A project's ended tasks, with when each started, in Unix seconds.
    ended: BTreeMap<String, i64>,
}

impl TokenUse {
    /// The view of `subject` over `period`; `None` when nothing is known of it. `records_none` are
    /// the daemons of a release that records no token use, `names` what the daemons call the
    /// sessions they list. **Blocking.**
    pub(crate) fn view(
        &self,
        subject: &Subject,
        period: Period,
        listed: Option<Listed>,
        records_none: &BTreeSet<String>,
        names: &BTreeMap<String, String>,
    ) -> Result<Option<TokenUseView>, String> {
        let tenant = TenantId::default();
        let read = self.db.run(async {
            let mut conn = self.db.pool().acquire().await?;
            read(&mut conn, tenant.as_str(), subject).await
        });
        let found = read.map_err(|e| e.to_string())?;
        if !found.known && found.sessions.is_empty() && listed.is_none() {
            return Ok(None);
        }

        let ended = found.task.as_ref().is_some_and(|t| {
            matches!(t.phase.as_deref(), Some("done" | "failed" | "cancelled")) && t.started
        });
        let daemons = found
            .daemons
            .iter()
            .map(String::as_str)
            .chain(listed.iter().filter_map(|listed| listed.daemon.as_deref()));
        let empty = found.sessions.is_empty();
        let nothing = if found
            .sessions
            .iter()
            .any(|r| r.incomplete.as_deref() == Some("other_cli"))
        {
            Nothing::OtherCli
        } else if empty && ended {
            Nothing::BeforeRecording
        } else if empty && daemons.clone().any(|d| records_none.contains(d)) {
            Nothing::OldDaemon
        } else {
            Nothing::NotYet
        };

        let (name, removed) = match subject.kind {
            SubjectKind::Project => match found.name {
                Some(name) => (Some(name), false),
                None => (identity_name(&subject.id), true),
            },
            SubjectKind::Coordinator => {
                let removed = found.name.is_none();
                (found.name, removed)
            }
            SubjectKind::Task | SubjectKind::Session => {
                let name = match &found.task {
                    Some(task) => Some(task.title.clone()),
                    None => listed.map(|l| l.name),
                };
                let removed = name.is_none();
                (name, removed)
            }
        };
        let used = |recorded: Vec<Recorded>| {
            recorded
                .into_iter()
                .map(|r| SessionUse {
                    name: names.get(&r.session).cloned(),
                    id: r.session,
                    task: r.task,
                    first_at: r.first_at,
                    last_at: r.last_at,
                    incomplete: r.incomplete.map(|why| (why, r.incomplete_at)),
                    at_least: r.at_least,
                    days: r.days,
                })
                .collect()
        };
        Ok(Some(view(SubjectUse {
            subject: subject.clone(),
            name,
            removed,
            nothing_if_empty: nothing,
            period,
            today: wall_ms().div_euclid(DAY_MS),
            sessions: used(found.sessions),
            tasks: found.tasks,
            beside: used(found.beside),
            coordinators: found.coordinators,
            marks: found.marks,
            ended: found.ended,
        })))
    }
}

/// What a project that is no longer registered is called.
fn identity_name(identity: &str) -> Option<String> {
    let identity = ProjectIdentity::new(identity).ok()?;
    Some(ProjectEntry::new(identity).name)
}

/// The column of `token_use_sessions` that selects the sessions of a subject.
#[derive(Clone, Copy)]
enum By {
    Task,
    Session,
    Project,
    /// The coordinator's own.
    Coordinator,
    /// Those of the tasks a coordinator handed out.
    Handed,
}

impl By {
    /// The statements that read these sessions, their days and the titles of their tasks.
    fn statements(self) -> Statements {
        match self {
            By::Task => statements!("s.task_id = $2"),
            By::Session => statements!("s.session_id = $2"),
            By::Project => statements!("s.project = $2 AND s.coordinator_id IS NULL"),
            By::Coordinator => statements!("s.coordinator_id = $2"),
            By::Handed => statements!(
                "s.handed_by = $2 AND s.coordinator_id IS NULL AND s.task_id IS NOT NULL"
            ),
        }
    }
}

struct Statements {
    sessions: &'static str,
    days: &'static str,
    titles: &'static str,
}

/// Built at compile time: a view is read often, and SQL made at run time would have to be leaked.
macro_rules! statements {
    ($of:literal) => {
        Statements {
            sessions: concat!(
                "SELECT s.session_id, s.task_id, s.first_at, s.last_at, s.at_least, \
                 s.incomplete, s.incomplete_at, s.handed_by FROM token_use_sessions s \
                 WHERE s.tenant_id = $1 AND ",
                $of,
                " ORDER BY s.first_at, s.session_id"
            ),
            days: concat!(
                "SELECT d.session_id, d.day, d.body FROM token_use_days d \
                 JOIN token_use_sessions s \
                 ON s.tenant_id = d.tenant_id AND s.session_id = d.session_id \
                 WHERE s.tenant_id = $1 AND ",
                $of,
                " ORDER BY d.session_id, d.day"
            ),
            titles: concat!(
                "SELECT t.id, t.title FROM queue_tasks t WHERE t.tenant_id = $1 AND t.id IN \
                 (SELECT s.task_id FROM token_use_sessions s WHERE s.tenant_id = $1 AND ",
                $of,
                ")"
            ),
        }
    };
}
use statements;

/// The sessions selected `by`, with their days and the titles of their tasks.
async fn sessions(
    conn: &mut AnyConnection,
    tenant: &str,
    by: By,
    id: &str,
    tasks: &mut BTreeMap<String, String>,
) -> Result<Vec<Recorded>, sqlx::Error> {
    let sql = by.statements();
    let rows = sqlx::query(sql.sessions)
        .bind(tenant.to_owned())
        .bind(id.to_owned())
        .fetch_all(&mut *conn)
        .await?;
    let mut days: BTreeMap<String, Vec<(i64, DayUse)>> = BTreeMap::new();
    for row in sqlx::query(sql.days)
        .bind(tenant.to_owned())
        .bind(id.to_owned())
        .fetch_all(&mut *conn)
        .await?
    {
        let body: String = row.try_get("body")?;
        if body.is_empty() {
            continue;
        }
        let day = DayUse::from_json(&body).map_err(|e| sqlx::Error::Decode(Box::new(e)))?;
        days.entry(row.try_get("session_id")?)
            .or_default()
            .push((row.try_get("day")?, day));
    }
    for row in sqlx::query(sql.titles)
        .bind(tenant.to_owned())
        .bind(id.to_owned())
        .fetch_all(&mut *conn)
        .await?
    {
        tasks.insert(row.try_get("id")?, row.try_get("title")?);
    }
    rows.into_iter()
        .map(|row| {
            let session: String = row.try_get("session_id")?;
            Ok(Recorded {
                days: days.remove(&session).unwrap_or_default(),
                session,
                task: row.try_get("task_id")?,
                first_at: row.try_get("first_at")?,
                last_at: row.try_get("last_at")?,
                at_least: row.try_get::<i64, _>("at_least")? != 0,
                incomplete: row.try_get("incomplete")?,
                incomplete_at: row.try_get("incomplete_at")?,
                handed_by: row.try_get("handed_by")?,
            })
        })
        .collect()
}

/// The ended tasks of `project` that started, with when, in Unix seconds.
async fn ended(
    conn: &mut AnyConnection,
    tenant: &str,
    project: &str,
) -> Result<BTreeMap<String, i64>, sqlx::Error> {
    sqlx::query(
        "SELECT id, started_at FROM queue_tasks WHERE tenant_id = $1 AND project = $2 \
         AND phase IN ('done', 'failed', 'cancelled') AND started_at IS NOT NULL",
    )
    .bind(tenant.to_owned())
    .bind(project.to_owned())
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|row| Ok((row.try_get("id")?, row.try_get("started_at")?)))
    .collect()
}

/// The name of coordinator `id`; `None` once it was removed. The flag: a row of it is left.
async fn coordinator_name(
    conn: &mut AnyConnection,
    tenant: &str,
    id: &str,
) -> Result<(Option<String>, bool), sqlx::Error> {
    let row = sqlx::query(
        "SELECT c.name, r.state FROM coordinators c LEFT JOIN coordinator_runtime r \
         ON r.tenant_id = c.tenant_id AND r.coordinator_id = c.id \
         WHERE c.tenant_id = $1 AND c.id = $2",
    )
    .bind(tenant.to_owned())
    .bind(id.to_owned())
    .fetch_optional(&mut *conn)
    .await?;
    let Some(row) = row else {
        return Ok((None, false));
    };
    let state: Option<String> = row.try_get("state")?;
    let name = (state.as_deref() != Some("removed")).then_some(row.try_get("name")?);
    Ok((name, true))
}

/// The coordinators that handed out the tasks of `sessions`.
async fn handing(
    conn: &mut AnyConnection,
    tenant: &str,
    sessions: &[Recorded],
) -> Result<Vec<CoordinatorLink>, sqlx::Error> {
    let ids: BTreeSet<&str> = sessions
        .iter()
        .filter_map(|s| s.handed_by.as_deref())
        .collect();
    let mut links = Vec::new();
    for id in ids {
        let (name, _) = coordinator_name(conn, tenant, id).await?;
        links.push(CoordinatorLink {
            id: id.to_owned(),
            name,
        });
    }
    Ok(links)
}

async fn read(
    conn: &mut AnyConnection,
    tenant: &str,
    subject: &Subject,
) -> Result<Found, sqlx::Error> {
    let id = subject.id.as_str();
    let mut found = Found::default();
    let mut tasks = BTreeMap::new();
    match subject.kind {
        SubjectKind::Task => {
            found.task = sqlx::query(
                "SELECT title, phase, started_at FROM queue_tasks \
                 WHERE tenant_id = $1 AND id = $2",
            )
            .bind(tenant.to_owned())
            .bind(id.to_owned())
            .fetch_optional(&mut *conn)
            .await?
            .map(|row| {
                Ok::<_, sqlx::Error>(Task {
                    title: row.try_get("title")?,
                    phase: row.try_get("phase")?,
                    started: row.try_get::<Option<i64>, _>("started_at")?.is_some(),
                })
            })
            .transpose()?;
            found.daemons = sqlx::query_scalar(
                "SELECT u.daemon_id FROM queue_tasks t JOIN units u \
                 ON u.tenant_id = t.tenant_id AND u.id = t.unit_id \
                 WHERE t.tenant_id = $1 AND t.id = $2 AND u.session_id IS NOT NULL",
            )
            .bind(tenant.to_owned())
            .bind(id.to_owned())
            .fetch_all(&mut *conn)
            .await?;
            found.sessions = sessions(conn, tenant, By::Task, id, &mut tasks).await?;
            found.coordinators = handing(conn, tenant, &found.sessions).await?;
            found.known = found.task.is_some() || !found.daemons.is_empty();
        }
        SubjectKind::Session => {
            found.daemons = sqlx::query_scalar(
                "SELECT daemon_id FROM units WHERE tenant_id = $1 AND session_id = $2",
            )
            .bind(tenant.to_owned())
            .bind(id.to_owned())
            .fetch_all(&mut *conn)
            .await?;
            found.sessions = sessions(conn, tenant, By::Session, id, &mut tasks).await?;
            found.known = !found.daemons.is_empty();
        }
        SubjectKind::Project => {
            let name: Option<String> = sqlx::query_scalar(
                "SELECT name FROM project_registry WHERE tenant_id = $1 AND identity = $2",
            )
            .bind(tenant.to_owned())
            .bind(id.to_owned())
            .fetch_optional(&mut *conn)
            .await?;
            found.known = name.is_some();
            // An empty name is the identity's own.
            found.name = name.and_then(|name| match name.is_empty() {
                true => identity_name(id),
                false => Some(name),
            });
            found.sessions = sessions(conn, tenant, By::Project, id, &mut tasks).await?;
            found.coordinators = handing(conn, tenant, &found.sessions).await?;
            found.ended = ended(conn, tenant, id).await?;
            for link in &found.coordinators {
                let own = sessions(conn, tenant, By::Coordinator, &link.id, &mut tasks).await?;
                found.beside.extend(own);
            }
        }
        SubjectKind::Coordinator => {
            (found.name, found.known) = coordinator_name(conn, tenant, id).await?;
            found.sessions = sessions(conn, tenant, By::Coordinator, id, &mut tasks).await?;
            found.beside = sessions(conn, tenant, By::Handed, id, &mut tasks).await?;
        }
    }
    found.tasks = tasks;
    found.marks = super::marks::read(conn, tenant, subject).await?;
    Ok(found)
}
