//! `CoordinatorCall` (#2778 M2, research R3 and R4, FR-010, FR-013, FR-014): the authorization
//! of a coordinator's project-qualified tool call before the orchestrator forwards it. Only a
//! coordinator's session may make one; a creation names a project of its selection, read when the
//! call is handled; any other call names one of its own units by `project / worktree`.

use std::sync::Arc;
use std::time::Instant;

use micold_core::coordination::board::Handoff;
use micold_core::coordination::coordinator::CoordinatorRecord;
use micold_core::coordination::unit::{CoordinatorId, StoredUnit};
use micold_core::coordination::wake::LineReason;
use micold_core::fleet::store::{CoordinatorStore, UnitStore};
use micold_core::platform::mcp::peer::split_project_ref;
use micold_core::platform::mcp::tools::LineCount;
use micold_core::platform::mcp::tools::ISSUE_TOOLS;
use micold_core::platform::protocol::messages::CoordinatorCallError;
use serde_json::{json, Value};
use tokio::runtime::Handle;

use super::coordinator_wakes::{self, Typing};
use super::daemons::{Daemons, ReportHost, SendPrompt, ToolHost};
use super::messages::{Caller, Pointer};
use super::operations::judge_report::{Judgement, STEPS_MISSING};
use super::operations::workers::{ProjectFacts, Workers};
use super::operations::{
    create_session, create_worktree, delete_worktree, get_session, list_sessions, neighbourhood,
    read_session_output, record_plan, report_done, report_hand_off, report_not_ready,
    report_plan_invalid, send_session_input, start_capacity, start_session, start_task,
};
use super::placing::{candidates_for, fresh_facts};
use super::pr_watch::{LiveFacts, PrEnv};
use super::queue::QueueEnv;
use super::service::CoordinationService;
use super::start_flow::INTERNAL_CAUSE;
use super::{messages, pr_watch, queue, worker_calls};
use crate::fleet::directory::InProcess;
use crate::platform::runtime::Shared;
use crate::workspaces::projects_store::ProjectRow;

/// Who made the call, as the daemon's tool server identified the caller session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallerRole {
    Coordinator(CoordinatorId),
    Worker,
}

/// Why a call was refused; each maps to an MCP refusal row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallRefusal {
    /// A worker made a coordinator call: the role row's code.
    Role(&'static str),
    /// The ref is not one of the caller's units, or the caller is unknown.
    NotFound,
    /// The project is not in the selection (its name).
    ProjectNotAssigned(String),
    Store(String),
}

impl CallRefusal {
    /// The MCP refusal code.
    pub fn code(&self) -> &'static str {
        match self {
            CallRefusal::Role(code) => code,
            CallRefusal::NotFound => "not_found",
            CallRefusal::ProjectNotAssigned(_) => "project_not_assigned",
            CallRefusal::Store(_) => "internal",
        }
    }
}

pub(super) fn store_error(error: impl std::fmt::Display) -> CallRefusal {
    CallRefusal::Store(error.to_string())
}

/// The refusal for an internal failure: the detail goes to the log, the coordinator reads a fixed
/// message that can name no daemon (FR-013).
pub(crate) fn internal(error: impl std::fmt::Display) -> CoordinatorCallError {
    tracing::warn!(%error, "coordinator call failed");
    refusal("internal", INTERNAL_CAUSE)
}

/// A project as a call names it: its stable identity, which units are stored under, and the name
/// the coordinator reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectKey {
    pub identity: String,
    pub name: String,
}

/// Whether a selection entry (an identity, a name or an identity's label) selects the project.
pub(crate) fn selects(entry: &str, key: &ProjectKey) -> bool {
    names_project(&key.identity, &key.name, entry)
}

fn coordinator_of<'a>(
    caller: &'a CallerRole,
    tool: &str,
) -> Result<&'a CoordinatorId, CallRefusal> {
    match caller {
        CallerRole::Coordinator(id) => Ok(id),
        CallerRole::Worker => Err(match tool {
            "create_worktree" => CallRefusal::Role("worker_create_worktree"),
            "create_session" => CallRefusal::Role("worker_create_session"),
            tool if micold_core::platform::mcp::tools::ISSUE_TOOLS.contains(&tool) => {
                CallRefusal::Role("worker_issues")
            }
            _ => CallRefusal::NotFound,
        }),
    }
}

/// Authorize a `create_worktree` naming `project`: the caller's coordinator record.
pub fn authorize_create(
    coordinators: &dyn CoordinatorStore,
    caller: &CallerRole,
    project: &ProjectKey,
) -> Result<CoordinatorRecord, CallRefusal> {
    authorize(coordinators, caller, "create_worktree", project)
}

/// Authorize a call of `tool` naming `project`: the caller's coordinator record. The one selection
/// rule is [`selects`], also `neighbourhood`'s.
pub(crate) fn authorize(
    coordinators: &dyn CoordinatorStore,
    caller: &CallerRole,
    tool: &str,
    project: &ProjectKey,
) -> Result<CoordinatorRecord, CallRefusal> {
    let id = coordinator_of(caller, tool)?;
    let record = coordinators
        .get(id)
        .map_err(store_error)?
        .ok_or(CallRefusal::NotFound)?;
    if !record.projects.iter().any(|entry| selects(entry, project)) {
        return Err(CallRefusal::ProjectNotAssigned(project.name.clone()));
    }
    Ok(record)
}

/// Resolve `reference` (`project / worktree`) of `tool` to one of the caller's own live units.
pub fn resolve_unit(
    units: &dyn UnitStore,
    caller: &CallerRole,
    tool: &str,
    reference: &str,
    project_of: &dyn Fn(&str) -> Option<ProjectKey>,
) -> Result<StoredUnit, CallRefusal> {
    let id = coordinator_of(caller, tool)?;
    let (project, worktree) = split_project_ref(reference).ok_or(CallRefusal::NotFound)?;
    // Units are stored under the project's identity, whatever spelling started them.
    let identity = project_of(project).map_or_else(|| project.to_owned(), |k| k.identity);
    let unit = units
        .live_unit(&identity, worktree)
        .map_err(store_error)?
        .ok_or(CallRefusal::NotFound)?;
    if &unit.record.coordinator != id {
        return Err(CallRefusal::NotFound);
    }
    Ok(unit)
}

fn refusal(code: &str, message: impl Into<String>) -> CoordinatorCallError {
    CoordinatorCallError::new(code, message)
}

impl From<CallRefusal> for CoordinatorCallError {
    fn from(r: CallRefusal) -> Self {
        let message = match &r {
            CallRefusal::ProjectNotAssigned(p) => {
                format!("project {p} is not in your selection; ask the user to add it")
            }
            CallRefusal::NotFound => "no such unit".to_owned(),
            CallRefusal::Role(_) => "a worker cannot make this call".to_owned(),
            CallRefusal::Store(e) => {
                tracing::warn!(error = %e, "coordinator call failed");
                INTERNAL_CAUSE.to_owned()
            }
        };
        refusal(r.code(), message)
    }
}

/// The name a coordinator reads for a project: its name, else its identity's label.
pub(crate) fn display_name(identity: &str, name: &str) -> String {
    if name.is_empty() {
        micold_core::workspaces::repository::identity_label(identity)
    } else {
        name.to_owned()
    }
}

/// `row` as a call names it.
pub(crate) fn key_of(row: &ProjectRow) -> ProjectKey {
    ProjectKey {
        identity: row.identity.clone(),
        name: display_name(&row.identity, &row.name),
    }
}

/// The project a call `named`: the one of `row`, or for want of one by the name it gave.
pub(crate) fn key_or_named(row: Option<&ProjectRow>, named: &str) -> ProjectKey {
    row.map_or_else(
        || ProjectKey {
            identity: named.to_owned(),
            name: named.to_owned(),
        },
        key_of,
    )
}

/// Whether a call's `project` names the project of `identity` and `name`: by either, or by the
/// label the client shows (the identity's last segment).
pub(crate) fn names_project(identity: &str, name: &str, project: &str) -> bool {
    identity == project
        || name == project
        || micold_core::workspaces::repository::identity_label(identity) == project
}

/// The coordinator whose runtime row holds `session`, or a worker.
pub(crate) fn role_of(coordination: &CoordinationService, session: &str) -> CallerRole {
    let row = coordination
        .coordinator_runtime
        .live()
        .ok()
        .and_then(|rows| {
            rows.into_iter()
                .find(|r| r.session.as_deref() == Some(session))
        });
    match row {
        Some(row) => coordination
            .coordinators
            .list()
            .ok()
            .and_then(|all| all.into_iter().find(|c| c.id.as_str() == row.coordinator))
            .map_or(CallerRole::Worker, |c| CallerRole::Coordinator(c.id)),
        None => CallerRole::Worker,
    }
}

/// Serve a `CoordinatorCall` from `caller`'s `session` (research R3, R4): the answer the link
/// sends back as `CoordinatorAnswer`.
pub async fn answer(
    shared: &Arc<Shared>,
    session: String,
    tool: String,
    args: String,
) -> Result<String, CoordinatorCallError> {
    let Some(services) = shared.services().map(Arc::clone) else {
        return Err(refusal("internal", "the orchestrator keeps no store"));
    };
    let directory: Arc<dyn Daemons> =
        Arc::new(InProcess::new(Arc::clone(shared)).with_services(Some(Arc::clone(&services))));
    let coordination = Arc::clone(&services.coordination);
    // The store blocks: never on the async runtime.
    let store = Arc::clone(&coordination);
    let who = session.clone();
    // A token an agent puts in a message, a plan or a brief is kept nowhere (#2816, FR-017).
    let asked_for = tool.clone();
    let (caller, rows, args) = tokio::task::spawn_blocking(move || {
        let kept = store.tokens().files.mask().apply(&args).into_owned();
        let whole = super::worker_proposals::is_whole(&asked_for, &args, &kept);
        (
            role_of(&store, &who),
            store.projects().rows.list(),
            whole.map(|()| kept),
        )
    })
    .await
    .map_err(internal)?;
    let args = args?;
    let rows = rows.map_err(store_error)?;
    if let CallerRole::Coordinator(id) = &caller {
        // A worker whose start is under way has no session and no unit yet (#2915).
        let store = Arc::clone(&coordination);
        let (named, id) = (rows.clone(), id.as_str().to_owned());
        let (asked, given) = (tool.clone(), args.clone());
        let dir = Arc::clone(&directory);
        let handle = Handle::current();
        let served = tokio::task::spawn_blocking(move || {
            let served = worker_calls::serve_starting(&store, &named, &id, &asked, &given);
            served.map(|served| {
                served.map(|(answer, pointers)| {
                    store.messages_changed();
                    let left = deliver_pointers(&store, &*dir, &handle, &pointers);
                    store.outbox.park(store.now(), left);
                    answer
                })
            })
        })
        .await
        .map_err(internal)??;
        if let Some(answer) = served {
            return Ok(answer);
        }
    }
    if messages::MESSAGE_TOOLS.contains(&tool.as_str()) || tool == messages::PARENT_INPUT {
        let now = i64::try_from(shared.wall_secs()).unwrap_or(i64::MAX);
        let closing = tool == "close_unit";
        // Found before the call: once its unit is over, its row may be gone at any moment.
        let in_pod = match (&caller, coordination.worker_service().cloned()) {
            (CallerRole::Coordinator(id), Some(pods)) if closing => {
                let id = id.as_str();
                let row = worker_calls::worker_named(&coordination, &rows, id, &args).await?;
                row.map(|row| (pods, row))
            }
            _ => None,
        };
        let args = match &in_pod {
            Some((_, row)) => worker_calls::naming_unit(args, row),
            None => args,
        };
        let served = serve_messages(
            Arc::clone(&coordination),
            Arc::clone(&directory) as _,
            caller,
            session,
            tool,
            args,
            now,
        )
        .await;
        if closing && served.is_ok() {
            // A closed unit frees a slot (FR-063): its task settles, `capacity_free` goes out.
            capacity_changed_in_background(Arc::clone(&coordination), directory);
        }
        let (Ok(answer), Some((pods, row))) = (&served, in_pod) else {
            return served;
        };
        let pod = worker_calls::outcome(&pods, &coordination, &row.unit).await?;
        let mut answer: Value = serde_json::from_str(answer).map_err(internal)?;
        answer["pod"] = pod["state"].clone();
        for field in ["unsaved", "lost"] {
            if let Some(said) = pod.get(field) {
                answer[field] = said.clone();
            }
        }
        return Ok(answer.to_string());
    }
    if pr_watch::PR_TOOLS.contains(&tool.as_str()) {
        let now = i64::try_from(shared.wall_secs()).unwrap_or(i64::MAX);
        return serve_prs(
            coordination,
            directory,
            caller,
            session,
            rows,
            tool,
            args,
            now,
        )
        .await;
    }
    if queue::QUEUE_TOOLS.contains(&tool.as_str()) {
        return serve_queue(shared, coordination, directory, caller, rows, tool, args).await;
    }
    if ISSUE_TOOLS.contains(&tool.as_str()) {
        let base = coordination.github_api();
        return tokio::task::spawn_blocking(move || {
            crate::trackers::issues::serve(&coordination, &base, &session, &tool, &args)
        })
        .await
        .map_err(internal)?;
    }
    if tool == "report_plan_invalid" {
        return serve_plan_invalid(coordination, directory, caller, session, args).await;
    }
    if tool == "report_not_ready" {
        return serve_not_ready(coordination, directory, caller, session, args).await;
    }
    if tool == "report_hand_off" {
        let handle = Handle::current();
        return tokio::task::spawn_blocking(move || {
            serve_hand_off(&coordination, &*directory, &handle, caller, session, &args)
        })
        .await
        .map_err(internal)?;
    }
    if tool == "record_plan" {
        return serve_plan(coordination, directory, caller, session, args).await;
    }
    if tool == "task_state" {
        let state = move || task_state_of(&coordination, caller, session);
        let served = tokio::task::spawn_blocking(state).await.map_err(internal)?;
        return served.map(|answer| answer.to_string());
    }
    if tool == "start_capacity" {
        let candidates = candidates_for(shared, &rows, &project_arg(&args));
        let facts = fresh_facts(shared);
        let room = match coordination.worker_service() {
            Some(pods) => Some(worker_calls::Room::read(pods, &coordination).await),
            None => None,
        };
        let shared = Arc::clone(shared);
        return tokio::task::spawn_blocking(move || {
            let own = room.as_ref().map(|room| (&*shared, room));
            start_capacity::run(
                &coordination,
                &rows,
                candidates,
                &facts,
                &caller,
                &args,
                own,
            )
        })
        .await
        .map_err(internal)?;
    }
    if super::worker_diagnostics::TOOLS.contains(&tool.as_str()) {
        let served = super::worker_diagnostics::answer(
            shared,
            coordination,
            directory,
            caller,
            rows,
            &tool,
            &args,
        );
        return served.await;
    }
    if super::worker_proposals::TOOLS.contains(&tool.as_str()) {
        let served = super::worker_proposals::answer(
            coordination,
            directory,
            caller,
            session,
            rows,
            &tool,
            &args,
        );
        return served.await;
    }
    if tool == "delete_worktree" {
        if let (CallerRole::Coordinator(id), Some(pods)) = (&caller, coordination.worker_service())
        {
            let id = id.as_str();
            let row = worker_calls::worker_named(&coordination, &rows, id, &args).await?;
            if let Some(row) = row {
                let answer = worker_calls::delete(pods, &coordination, row).await?;
                capacity_changed_in_background(Arc::clone(&coordination), directory);
                return Ok(answer.to_string());
            }
        }
    }
    if tool == "create_session" {
        create_session::keeps_project_value(&coordination, &rows, &caller, &args).await?;
    }
    if tool != "create_worktree" {
        let projects: Vec<ProjectFacts> = rows.iter().map(ProjectFacts::of).collect();
        let handle = Handle::current();
        return tokio::task::spawn_blocking(move || {
            let env = ToolEnv {
                outbox: Some(&coordination.outbox),
                coordinators: &*coordination.coordinators,
                units: &*coordination.units,
                directory: &*directory,
                projects: &projects,
                messages: Some(&*coordination.messages),
                lost: coordination.lost(),
                queue: Some(&coordination.queue),
            };
            let served = serve_tool(&env, &handle, &caller, &tool, &args);
            if tool == "delete_worktree" && served.is_ok() {
                queue::capacity_changed(&coordination, &*directory, &handle, false, true);
            }
            served
        })
        .await
        .map_err(internal)?;
    }
    if let Some(pods) = coordination.worker_service().cloned() {
        return create_worktree::in_own_pod(shared, &pods, coordination, rows, caller, args).await;
    }
    let started =
        create_worktree::on_a_daemon(shared, coordination, &*directory, rows, caller, args, None);
    started.await.map(|(answer, _)| answer)
}

/// Run [`queue::capacity_changed`] off the caller's path (no bump: a settled task bumps).
fn capacity_changed_in_background(
    coordination: Arc<CoordinationService>,
    directory: Arc<dyn Daemons>,
) {
    let handle = Handle::current();
    tokio::task::spawn_blocking(move || {
        queue::capacity_changed(&coordination, &*directory, &handle, false, true);
    });
}

/// The `project` of a call's arguments; empty when it names none.
pub(crate) fn project_arg(args: &str) -> String {
    serde_json::from_str::<serde_json::Value>(args)
        .ok()
        .and_then(|v| v.get("project").and_then(|p| p.as_str().map(str::to_owned)))
        .unwrap_or_default()
}

/// Serve a messaging tool (#2778 M3) for `session`: a coordinator by its runtime row, a worker
/// by the unit it runs as; then type the due pointers into their readers' sessions.
async fn serve_messages(
    coordination: Arc<CoordinationService>,
    directory: Arc<dyn ReportHost>,
    caller: CallerRole,
    session: String,
    tool: String,
    args: String,
    now: i64,
) -> Result<String, CoordinatorCallError> {
    let handle = Handle::current();
    tokio::task::spawn_blocking(move || {
        let who = caller_of(&coordination, caller, session)?;
        let env = QueueEnv {
            now,
            ..coordination.queue_env()
        };
        let until = Instant::now() + pr_watch::CALL_LIMIT;
        let facts = LiveFacts {
            coordination: &coordination,
            directory: &*directory,
            handle: &handle,
            until,
        };
        let prs = PrEnv {
            facts: &facts,
            ..coordination.pr_env(now)
        };
        // Judged before anything of the report is stored (#3061 FR-011).
        let judged = match (&who, tool.as_str()) {
            (Caller::Worker { unit, .. }, "report_done") => {
                let (outcome, named) = messages::done_prs(unit, &args)?;
                match named.is_empty() {
                    true => Judgement::default(),
                    false => report_done::judge(&prs, &env, unit, outcome, &named)?,
                }
            }
            _ => Judgement::default(),
        };
        let served = messages::serve(&env, &who, &tool, &args);
        coordination.messages_changed();
        let (mut value, pointers) = served?;
        let delivery = deliver_or_park(&coordination, &*directory, &handle, &pointers);
        mark_delivery(&mut value, &tool, delivery);
        if let (Caller::Worker { unit, .. }, "report_done") = (&who, tool.as_str()) {
            // FR-070: a done's PRs register their monitors and link the unit; never a failure.
            let id = value["id"].as_str().unwrap_or_default();
            let named = report_done::named_prs(env.messages, unit, id);
            if !named.is_empty() {
                let links = pr_watch::link_done(&prs, unit, &named, &judged);
                // One that was refused, or could not be judged, and one that is not the task's are no report of
                // it (#3061).
                let linked = links.iter().any(|one| one["pr_link"] == "linked");
                value["prs"] = Value::Array(links);
                let told = match linked || judged.refused.is_empty() && judged.unread.is_empty() {
                    true => {
                        let unit = unit.record.id.as_str();
                        let accepted = &judged.accepted;
                        pr_watch::reported_fresh(&coordination, &prs, unit, accepted, until)
                    }
                    false => Ok(vec![]),
                };
                // The `done` and its links are stored also when the report is refused.
                coordination.prs_wake.notify_one();
                coordination.messages_changed();
                deliver_or_park(&coordination, &*directory, &handle, &told?);
            }
        }
        if matches!(tool.as_str(), "report_done" | "answer_question") {
            queue::board_changed(&coordination, &*directory, &handle, false);
        }
        Ok(value.to_string())
    })
    .await
    .map_err(internal)?
}

/// The messaging caller `caller`'s `session` is: a coordinator, or a worker by its unit.
fn caller_of(
    coordination: &CoordinationService,
    caller: CallerRole,
    session: String,
) -> Result<Caller, CoordinatorCallError> {
    Ok(match caller {
        CallerRole::Coordinator(id) => Caller::Coordinator {
            id: id.as_str().to_owned(),
            session,
        },
        CallerRole::Worker => {
            let unit = coordination
                .units
                .units()
                .map_err(internal)?
                .into_iter()
                .rev()
                .find(|u| u.session_id.as_deref() == Some(session.as_str()))
                .ok_or_else(|| {
                    refusal(
                        "not_found",
                        "this session is not a coordinator's worker: it has no coordinator to message",
                    )
                })?;
            Caller::Worker {
                unit: Box::new(unit),
                session,
            }
        }
    })
}

/// `task_state`, which a daemon asks for `whoami` (#2903, contracts/mcp-tools.md *Internal*): the open
/// task of the worker of `session`, or null for a session that is no such worker. **Blocking.**
fn task_state_of(
    coordination: &CoordinationService,
    caller: CallerRole,
    session: String,
) -> Result<Value, CoordinatorCallError> {
    let task = match caller_of(coordination, caller, session) {
        Ok(Caller::Worker { unit, .. }) => {
            super::board::task_state(&coordination.queue_env(), unit.record.id.as_str())?
        }
        Ok(Caller::Coordinator { .. }) => None,
        Err(refused) if refused.code == "not_found" => None,
        Err(unread) => return Err(unread),
    };
    Ok(serde_json::json!({ "task": task }))
}

/// Serve a PR tool (#2778 M6, contracts/mcp-tools.md *PR tools*): `report_pr` from a worker, the
/// rest from a coordinator. A registration wakes the poller.
#[allow(clippy::too_many_arguments)]
async fn serve_prs(
    coordination: Arc<CoordinationService>,
    directory: Arc<dyn ReportHost>,
    caller: CallerRole,
    session: String,
    rows: Vec<ProjectRow>,
    tool: String,
    args: String,
    now: i64,
) -> Result<String, CoordinatorCallError> {
    let handle = Handle::current();
    tokio::task::spawn_blocking(move || {
        let who = caller_of(&coordination, caller, session)?;
        let project_of = |named: &str| pr_watch::project_repos(&rows, named);
        let selection = match &who {
            Caller::Coordinator { id, .. } => {
                selection_of(&coordination, &CoordinatorId::new(id), &rows)?.1
            }
            Caller::Worker { .. } => vec![],
        };
        let until = Instant::now() + pr_watch::CALL_LIMIT;
        let facts = LiveFacts {
            coordination: &coordination,
            directory: &*directory,
            handle: &handle,
            until,
        };
        let env = PrEnv {
            facts: &facts,
            ..coordination.pr_env(now)
        };
        let queue = coordination.queue_env();
        let served = pr_watch::serve(&env, &queue, &who, &selection, &project_of, &tool, &args);
        if matches!(&served, Err(refused) if refused.code == STEPS_MISSING) {
            // Its pull request is watched now, and its card says that it was refused.
            coordination.prs_wake.notify_one();
            coordination.messages_changed();
        }
        let (mut value, registered) = served?;
        let Some(registered) = registered else {
            return Ok(value.to_string());
        };
        if let Some(unit) = &registered.unit {
            let pointers =
                pr_watch::reported_fresh(&coordination, &env, unit, &registered.accepted, until)?;
            deliver_or_park(&coordination, &*directory, &handle, &pointers);
            if tool == "report_pr" {
                // The report is stored: without its board the answer is only shorter.
                let item = super::board::report_answer(&queue, unit).unwrap_or_else(|error| {
                    tracing::warn!(code = %error.code, "report_pr: the board was not read");
                    None
                });
                if let Some(Value::Object(item)) = item {
                    for (key, field) in item {
                        value[key.as_str()] = field;
                    }
                }
            }
        }
        coordination.prs_wake.notify_one();
        coordination.messages_changed();
        Ok(value.to_string())
    })
    .await
    .map_err(internal)?
}

/// The record of coordinator `id` and its selection, each entry by the identity of the project of
/// `rows` that it names.
pub(super) fn selection_of(
    coordination: &CoordinationService,
    id: &CoordinatorId,
    rows: &[ProjectRow],
) -> Result<(CoordinatorRecord, Vec<String>), CoordinatorCallError> {
    let record = coordination.coordinators.get(id).map_err(store_error)?;
    let record = record.ok_or(CallRefusal::NotFound)?;
    let entries = record.projects.iter();
    let selection = entries
        .map(|entry| {
            let row = super::placing::row_of(rows, entry);
            row.map_or_else(|| entry.clone(), |row| row.identity.clone())
        })
        .collect();
    Ok((record, selection))
}

/// Serve a queue tool (#2778 M5, contracts/mcp-tools.md *Queue tools*) for a coordinator; a
/// worker is refused `worker_queue`.
async fn serve_queue(
    shared: &Arc<Shared>,
    coordination: Arc<CoordinationService>,
    directory: Arc<dyn SendPrompt>,
    caller: CallerRole,
    rows: Vec<ProjectRow>,
    tool: String,
    args: String,
) -> Result<String, CoordinatorCallError> {
    let CallerRole::Coordinator(id) = caller else {
        return Err(CallRefusal::Role("worker_queue").into());
    };
    if tool == "start_task" {
        let task = args_of(&args)?;
        let task = text_arg(&task, "task")?.to_owned();
        // Whatever comes of it, what was offered is new to the coordinator again (#3230 FR-015).
        let (store, coordinator) = (Arc::clone(&coordination), id.as_str().to_owned());
        let dropped = tokio::task::spawn_blocking(move || store.queue.forget_offers(&coordinator));
        if let Ok(Err(error)) = dropped.await {
            tracing::warn!(%error, "start_task: offers of room not removed");
        }
        let by = start_task::StartedBy::Coordinator;
        let started = start_task::run(shared, coordination, directory, id, rows, task, by).await?;
        return Ok(started.to_string());
    }
    let now = coordination.now();
    let handle = Handle::current();
    tokio::task::spawn_blocking(move || {
        let (_, selection) = selection_of(&coordination, &id, &rows)?;
        let env = QueueEnv {
            now,
            ..coordination.queue_env()
        };
        let coordinator = id.as_str();
        let served = queue::serve(
            &env,
            coordinator,
            &selection,
            &|named| super::placing::row_of(&rows, named).map(|row| row.identity.clone()),
            &|identity| {
                pr_watch::project_repos(&rows, identity).map_or_else(Vec::new, |p| p.labels)
            },
            &tool,
            &args,
        );
        if matches!(&*tool, "hold_task" | "run_task_first") {
            coordination.release_starts();
        }
        coordination.messages_changed();
        let (mut value, pointers) = served?;
        if tool == "list_queue" {
            let snapshot = handle.block_on(directory.list());
            super::worker_state::add_workers(&env, coordinator, &snapshot, &mut value)?;
        }
        deliver_or_park(&coordination, &*directory, &handle, &pointers);
        Ok(value.to_string())
    })
    .await
    .map_err(internal)?
}

/// Serve `record_plan` (#2814 FR-021) of a worker: the plan is stored, the item moves when it may,
/// and its comment is posted off the caller's path.
async fn serve_plan(
    coordination: Arc<CoordinationService>,
    directory: Arc<dyn SendPrompt>,
    caller: CallerRole,
    session: String,
    args: String,
) -> Result<String, CoordinatorCallError> {
    let handle = Handle::current();
    let posting = Arc::clone(&coordination);
    let answer = tokio::task::spawn_blocking(move || {
        let Caller::Worker { unit, .. } = caller_of(&coordination, caller, session)? else {
            return Err(refusal(
                "coordinator_record_plan",
                "a coordinator has no plan to record; its workers do",
            ));
        };
        let args = args_of(&args)?;
        let plan = args.get("plan").and_then(Value::as_str).unwrap_or_default();
        let (value, pointers) =
            record_plan::run(&coordination.queue_env(), unit.record.id.as_str(), plan)?;
        coordination.messages_changed();
        deliver_or_park(&coordination, &*directory, &handle, &pointers);
        Ok(value.to_string())
    })
    .await
    .map_err(internal)??;
    tokio::task::spawn_blocking(move || queue::post_plans(&posting));
    Ok(answer)
}

/// Serve `report_not_ready` (#3060 FR-013) of a worker: its task is back in TODO and its unit closed, which
/// gives its place to the next one; the driver of its pod ends it.
async fn serve_not_ready(
    coordination: Arc<CoordinationService>,
    directory: Arc<dyn Daemons>,
    caller: CallerRole,
    session: String,
    args: String,
) -> Result<String, CoordinatorCallError> {
    let handle = Handle::current();
    let (served, daemons) = (Arc::clone(&coordination), Arc::clone(&directory));
    let (answer, unit) = tokio::task::spawn_blocking(move || {
        let Caller::Worker { unit, .. } = caller_of(&served, caller, session)? else {
            return Err(refusal(
                "coordinator_not_ready",
                "only the worker of a task says that the task is not ready",
            ));
        };
        let missing = missing_of(&args_of(&args)?)?;
        pr_watch::pull_steps(&served, &*daemons, &handle, &unit);
        let (value, pointers) = report_not_ready::run(&served.queue_env(), &unit, missing)?;
        served.messages_changed();
        deliver_or_park(&served, &*daemons, &handle, &pointers);
        Ok((value.to_string(), unit.record.id.as_str().to_owned()))
    })
    .await
    .map_err(internal)??;
    if let Some(pods) = coordination.worker_service() {
        pods.drive(&unit);
    }
    capacity_changed_in_background(coordination, directory);
    Ok(answer)
}

/// Serve `report_hand_off` (#3060 FR-029, #3159) of a worker: with the changes it names the task returns to
/// IMPLEMENT; else the board's next look reads the issue and closes the unit. **Blocking.**
fn serve_hand_off(
    coordination: &CoordinationService,
    directory: &dyn Daemons,
    handle: &Handle,
    caller: CallerRole,
    session: String,
    args: &str,
) -> Result<String, CoordinatorCallError> {
    let Caller::Worker { unit, .. } = caller_of(coordination, caller, session)? else {
        return Err(refusal(
            "coordinator_not_ready",
            "only the worker of a finished task reports its hand-off",
        ));
    };
    let args = args_of(args)?;
    pr_watch::pull_steps(coordination, directory, handle, &unit);
    let body = args["body"].as_str().unwrap_or_default().to_owned();
    let mut answers = args.clone();
    if let Some(answers) = answers.as_object_mut() {
        answers.remove("body");
    }
    let handoff: Handoff = serde_json::from_value(answers).map_err(|error| {
        refusal(
            "invalid_argument",
            format!("a hand-off says prs_merged, issue and body: {error}"),
        )
    })?;
    let (env, store) = (coordination.queue_env(), &coordination.hand_offs);
    let (said, pointers) = report_hand_off::run(&env, store, &unit, handoff, &body)?;
    deliver_or_park(coordination, directory, handle, &pointers);
    coordination.messages_changed();
    Ok(said.to_string())
}

/// The texts of `missing`.
fn missing_of(args: &Value) -> Result<Vec<String>, CoordinatorCallError> {
    let texts = args["missing"].as_array().map(|all| {
        let texts = all.iter().map(|one| one.as_str().map(str::to_owned));
        texts.collect::<Option<Vec<_>>>()
    });
    texts
        .flatten()
        .ok_or_else(|| refusal("invalid_argument", "missing must be a list of texts"))
}

/// Serve `report_plan_invalid` (#2814 FR-006) of a worker about its own item, or of a coordinator
/// about a task of its queue.
async fn serve_plan_invalid(
    coordination: Arc<CoordinationService>,
    directory: Arc<dyn SendPrompt>,
    caller: CallerRole,
    session: String,
    args: String,
) -> Result<String, CoordinatorCallError> {
    use super::board::PlanOf;
    let handle = Handle::current();
    tokio::task::spawn_blocking(move || {
        let who = caller_of(&coordination, caller, session)?;
        let args = args_of(&args)?;
        let item = match &who {
            Caller::Worker { unit, .. } => PlanOf::Unit(unit.record.id.as_str()),
            Caller::Coordinator { id, .. } => PlanOf::Task {
                coordinator: id,
                task: text_arg(&args, "task")?,
            },
        };
        let reason = text_arg(&args, "reason")?;
        let (value, pointers) = report_plan_invalid::run(&coordination.queue_env(), item, reason)?;
        coordination.messages_changed();
        deliver_or_park(&coordination, &*directory, &handle, &pointers);
        Ok(value.to_string())
    })
    .await
    .map_err(internal)?
}

/// How an answer reached its reader, as `answer_question` tells the coordinator.
pub const DELIVERED: &str = "typed";
/// The reader's session took nothing now; the runtime types it again on its next tick.
pub const DELIVERY_QUEUED: &str = "queued";
/// An earlier pointer to the reader is still outstanding, so none was typed for this answer.
pub const DELIVERY_OUTSTANDING: &str = "outstanding";

/// The reader is parked or on hold: nothing was typed.
pub const DELIVERY_PARKED: &str = "parked";

/// Adds how the answer reached its reader to the result of `answer_question`.
pub fn mark_delivery(value: &mut serde_json::Value, tool: &str, delivery: &str) {
    if tool == "answer_question" {
        value["delivery"] = delivery.into();
    }
}

/// [`deliver_pointers`], then parks the pointers that were not typed so the next tick of the
/// capacity watch types them again: a worker that was idle or not placed when its answer came
/// still gets it (#2899), and no pointer that nobody typed keeps the next one from its reader (#2995).
/// Says how it went. **Blocking.**
pub fn deliver_or_park(
    coordination: &CoordinationService,
    directory: &dyn SendPrompt,
    handle: &tokio::runtime::Handle,
    pointers: &[Pointer],
) -> &'static str {
    if pointers.is_empty() {
        return DELIVERY_OUTSTANDING;
    }
    let (left, skipped) = deliver_or_skip(coordination, directory, handle, pointers);
    if !left.is_empty() {
        coordination.outbox.park(coordination.now(), left);
        return DELIVERY_QUEUED;
    }
    if skipped {
        return DELIVERY_PARKED;
    }
    DELIVERED
}

/// Type each pointer into its reader's session (data-model.md, *Pointer rule*): a worker's
/// session, or the coordinator's from its runtime row, on whichever daemon the snapshot places
/// it. A failed delivery is logged; the message stays stored for the reader's next `read_inbox`. The
/// pointers that were not typed: their session is not placed now, or took none. **Blocking.**
pub(crate) fn deliver_pointers(
    coordination: &CoordinationService,
    directory: &dyn SendPrompt,
    handle: &tokio::runtime::Handle,
    pointers: &[Pointer],
) -> Vec<Pointer> {
    deliver_or_skip(coordination, directory, handle, pointers).0
}

/// [`deliver_pointers`], and whether a pointer was left out on purpose: its reader is parked or on
/// hold, and reads what is unread when it goes on.
fn deliver_or_skip(
    coordination: &CoordinationService,
    directory: &dyn SendPrompt,
    handle: &tokio::runtime::Handle,
    pointers: &[Pointer],
) -> (Vec<Pointer>, bool) {
    let (mut left, mut skipped) = (Vec::new(), false);
    if pointers.is_empty() {
        return (left, skipped);
    }
    let snapshot = handle.block_on(directory.list());
    let live = coordination.coordinator_runtime.live().unwrap_or_default();
    let parked: Vec<String> = coordination
        .units
        .units()
        .unwrap_or_default()
        .into_iter()
        .filter(StoredUnit::is_parked)
        .filter_map(|u| u.session_id)
        .collect();
    for pointer in pointers {
        let Some(session) = pointer.session.clone() else {
            let session = live
                .iter()
                .find(|r| r.coordinator == pointer.coordinator)
                .and_then(|r| r.session.as_deref());
            let typed = coordinator_wakes::type_line(
                coordination,
                directory,
                handle,
                &snapshot,
                (&pointer.coordinator, session),
                LineReason::First,
            );
            if typed == Typing::Left {
                left.push(pointer.clone());
            }
            continue;
        };
        // Typing would start a parked session; its resume types what is unread (#2814 FR-032).
        if parked.contains(&session) {
            skipped = true;
            continue;
        }
        // One on hold that was not stopped yet is told by its resume too (#2956).
        match coordination
            .queue
            .held_worker(super::holds::Named::Session(&session))
        {
            Ok(None) => {}
            Ok(Some(_)) => {
                skipped = true;
                continue;
            }
            Err(error) => {
                tracing::warn!(%error, "a pointer waits: its task was not read");
                left.push(pointer.clone());
                continue;
            }
        }
        let Some(daemon) = daemon_of_session(&snapshot, &session) else {
            tracing::debug!(coordinator = %pointer.coordinator, "a pointer's session is not placed");
            left.push(pointer.clone());
            continue;
        };
        if let Err(error) = handle.block_on(directory.send_prompt(&daemon, &session, &pointer.text))
        {
            tracing::warn!(coordinator = %pointer.coordinator, error = %error.message, "pointer not delivered");
            left.push(pointer.clone());
        }
    }
    (left, skipped)
}

/// The daemon whose snapshot rows hold `session`.
pub(super) fn daemon_of_session(
    snapshot: &micold_core::platform::client_api::messages::Snapshot,
    session: &str,
) -> Option<String> {
    let session = snapshot.sessions.iter().find(|s| s.id == session)?;
    let location = snapshot
        .locations
        .iter()
        .find(|l| l.id == session.location_id)?;
    snapshot
        .projects
        .iter()
        .find(|p| p.id == location.project_id)
        .map(|p| p.daemon_id.clone())
}

/// What the tools after `create_worktree` are served over.
pub struct ToolEnv<'a> {
    pub coordinators: &'a dyn CoordinatorStore,
    pub units: &'a dyn UnitStore,
    pub directory: &'a dyn ToolHost,
    pub projects: &'a [ProjectFacts],
    /// The messages, so a deleted worker's questions close `asker gone` (FR-036); `None` in
    /// tests that do not message.
    pub messages: Option<&'a dyn micold_core::coordination::message::MessageStore>,
    /// The sessions of `running` units the exit watch found lost (#2823): of a unit that reported
    /// done, which stays `running` for `close_unit`.
    pub lost: std::collections::BTreeSet<String>,
    /// The board: nobody starts, or puts input into, the worker of a task on hold (#2956). `None` in
    /// tests without one.
    pub queue: Option<&'a crate::coordination::queue_store::SqlQueueStore>,
    /// What waits to be typed, so `get_session` says that an answer is queued; `None` in tests
    /// without one.
    pub outbox: Option<&'a super::outbox::Outbox>,
}

pub(crate) fn args_of(args: &str) -> Result<serde_json::Value, CoordinatorCallError> {
    serde_json::from_str(args).map_err(|e| refusal("invalid_argument", e.to_string()))
}

pub(crate) fn text_arg<'a>(
    args: &'a serde_json::Value,
    name: &str,
) -> Result<&'a str, CoordinatorCallError> {
    args.get(name)
        .and_then(serde_json::Value::as_str)
        .filter(|v| !v.trim().is_empty())
        .ok_or_else(|| {
            refusal(
                "invalid_argument",
                format!("{name} must be one non-empty string"),
            )
        })
}

/// Serve `create_session`, `start_session`, `get_session`, `list_sessions`, `read_session_output`,
/// `send_session_input`, `delete_worktree` and `neighbourhood` for the caller's own units, over
/// the same authorization as `create_worktree` (contracts/mcp-tools.md).
pub fn serve_tool(
    env: &ToolEnv<'_>,
    handle: &Handle,
    caller: &CallerRole,
    tool: &str,
    args: &str,
) -> Result<String, CoordinatorCallError> {
    let args = args_of(args)?;
    let id = coordinator_of(caller, tool)?;
    let host = env.directory;
    let workers = Workers {
        units: env.units,
        projects: env.projects,
        lost: &env.lost,
        queue: env.queue,
    };
    let snapshot = || handle.block_on(host.list());
    // The tool schemas name the target `session` (a session id or a unit ref); `ref` is the unit
    // ref `list_sessions` returns. Either spelling reaches the same unit (#2815).
    let target = || {
        text_arg(&args, "ref").or_else(|_| text_arg(&args, "session")).map_err(|_| {
            refusal(
                "invalid_argument",
                "session must be one non-empty string: a session id or a unit ref from list_sessions",
            )
        })
    };
    let now = super::board::wall_ms() / 1000;
    let result = match tool {
        "neighbourhood" => {
            let record = env.coordinators.get(id).map_err(store_error)?;
            neighbourhood::run(&record.ok_or(CallRefusal::NotFound)?, env.projects)
        }
        "list_sessions" => {
            let (messages, snapshot) = (env.messages, snapshot());
            let rows = list_sessions::run(host, handle, workers, messages, &snapshot, id)?;
            json!({ "sessions": rows })
        }
        "get_session" => {
            let target = target()?;
            let mut row = get_session::run(workers, &snapshot(), id, target)?;
            if let (Some(messages), Some(outbox)) = (env.messages, env.outbox) {
                let unit = workers.named(id, target)?;
                row["answers"] = get_session::answers(messages, outbox, env.queue, &unit)?;
            }
            row
        }
        "read_session_output" => {
            // The default and the most are the tool schema's.
            let lines = args.get("lines").and_then(Value::as_u64);
            let lines = lines.map_or(LineCount::DEFAULT, |n| {
                LineCount::new(n.max(1)).unwrap_or(LineCount::DEFAULT)
            });
            let lines = usize::from(lines.get());
            let read = read_session_output::run(host, handle, workers, id, target()?, lines)?;
            json!(read)
        }
        "start_session" => {
            json!({ "lifecycle": start_session::run(host, handle, workers, id, target()?)? })
        }
        "send_session_input" => {
            let (target, text) = (target()?, text_arg(&args, "text")?);
            let messages = env.messages;
            send_session_input::run(host, handle, workers, messages, id, target, text, now)?
        }
        "create_session" => {
            let (target, prompt) = (target()?, text_arg(&args, "prompt")?);
            let (named, _) = create_session::named_picks(&args)?;
            create_session::run(host, handle, workers, id, target, prompt, named)?
        }
        "delete_worktree" => {
            let messages = env.messages.map(|messages| messages::MessageEnv {
                messages,
                units: env.units,
                now,
            });
            let deleted =
                delete_worktree::run(host, handle, workers, messages.as_ref(), id, target()?)?;
            // Its session ended, and its item keeps its place in its phase (#2958).
            if let Some(queue) = env.queue {
                queue.bump_capacity().map_err(internal)?;
            }
            deleted
        }
        _ => return Err(CallRefusal::NotFound.into()),
    };
    Ok(result.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coordination::task_flows_store::FixedFlow;

    #[test]
    fn a_call_names_a_project_by_identity_name_or_the_label_the_client_shows() {
        let identity = "local:local:/srv/seed/Demo";
        assert!(names_project(identity, "", identity));
        assert!(names_project(identity, "shop", "shop"));
        assert!(names_project(identity, "", "demo"));
        assert!(!names_project(identity, "", "other"));
    }

    #[test]
    fn one_rule_selects_a_project_for_a_create_and_for_the_neighbourhood() {
        let key = ProjectKey {
            identity: "remote:github.com/o/api".into(),
            name: "shop".into(),
        };
        for entry in ["remote:github.com/o/api", "shop", "api"] {
            assert!(selects(entry, &key), "{entry}");
        }
        assert!(!selects("other", &key));
    }

    #[test]
    fn an_answer_that_could_not_be_typed_is_parked_for_the_next_tick() {
        use micold_core::coordination::message::MessageStore;
        let dir = tempfile::tempdir().unwrap();
        let coordination = alone(dir.path());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let pointer = super::Pointer {
            coordinator: "c".into(),
            session: Some("s1".into()),
            text: "1 messages, call `read_inbox`".into(),
        };
        let message = micold_core::coordination::message::NewMessage {
            coordinator: "c".into(),
            kind: micold_core::coordination::message::MessageKind::Answer,
            from_session: "coord".into(),
            to_session: Some("s1".into()),
            unit: None,
            request_id: "r1".into(),
            reply_to: None,
            subject: String::new(),
            body: "go".into(),
            options: vec![],
            outcome: None,
            prs: vec![],
            event_type: None,
        };
        let id = match coordination.messages.insert(message, 1).unwrap() {
            micold_core::coordination::message::Insert::New(stored) => stored.id,
            _ => unreachable!(),
        };
        let pending = micold_core::coordination::message::StatePatch {
            pointer_pending: Some(true),
            ..Default::default()
        };
        coordination.messages.patch(&id, &pending).unwrap();
        let told = std::thread::scope(|s| {
            s.spawn(|| {
                deliver_or_park(
                    &coordination,
                    &ListOnly,
                    rt.handle(),
                    std::slice::from_ref(&pointer),
                )
            })
            .join()
            .unwrap()
        });
        assert_eq!(told, DELIVERY_QUEUED);
        let parked = coordination
            .outbox
            .take_parked(&*coordination.messages, coordination.now());
        assert_eq!(
            parked.len(),
            1,
            "the undelivered pointer waits for the next tick"
        );
        assert_eq!(
            deliver_or_park(&coordination, &ListOnly, rt.handle(), &[]),
            DELIVERY_OUTSTANDING
        );
        let mut value = serde_json::json!({});
        mark_delivery(&mut value, "report_done", told);
        assert!(value.get("delivery").is_none());
        mark_delivery(&mut value, "answer_question", told);
        assert_eq!(value["delivery"], DELIVERY_QUEUED);
    }

    #[test]
    fn an_answer_to_a_parked_worker_is_not_reported_typed() {
        use crate::coordination::operations::fixtures::{Board, Typist};
        let board = Board::new();
        board.worker("one", "s1");
        let id = board.unit("s1").record.id;
        board.coordination.queue.park_unit(&id, 1).unwrap();
        let pointer = super::Pointer {
            coordinator: "c1".into(),
            session: Some("s1".into()),
            text: "read_inbox".into(),
        };
        let rt = tokio::runtime::Runtime::new().unwrap();
        let typist = Typist::new("s1");
        let told = std::thread::scope(|s| {
            let told = || deliver_or_park(&board.coordination, &typist, rt.handle(), &[pointer]);
            s.spawn(told).join().unwrap()
        });
        assert_eq!(told, DELIVERY_PARKED);
        assert!(typist.typed().is_empty());
    }

    use futures_util::future::{BoxFuture, FutureExt};
    use micold_core::coordination::coordinator::NewCoordinator;
    use micold_core::coordination::unit::{CoordinatorId, NewUnit};

    use crate::coordination::daemons::{ListSessions, ReadSteps};
    use crate::coordination::service::alone;
    use crate::workspaces::projects_store::ProjectRow;
    use micold_core::platform::client_api::messages::Snapshot;

    /// A directory that serves only the required methods.
    struct ListOnly;

    impl ListSessions for ListOnly {
        fn list(&self) -> BoxFuture<'_, Snapshot> {
            async { Snapshot::default() }.boxed()
        }
    }

    impl SendPrompt for ListOnly {
        fn send_prompt<'a>(
            &'a self,
            _: &'a str,
            _: &'a str,
            _: &'a str,
        ) -> crate::coordination::daemons::Answer<'a, ()> {
            unreachable!("no session is listed")
        }
    }

    impl ReadSteps for ListOnly {
        fn read_steps<'a>(
            &'a self,
            _: &'a str,
            _: &'a micold_core::platform::protocol::messages::TaskFlowRef,
        ) -> crate::coordination::daemons::Answer<'a, crate::coordination::daemons::StepsAnswer>
        {
            unreachable!("its flow needs no step")
        }
    }

    /// A coordinator that selects `p` and `q`, with one task of project `p` whose worker has its
    /// plan recorded. The coordination, the coordinator's id and the task.
    fn board_with_a_planned_task(
        dir: &std::path::Path,
    ) -> (Arc<CoordinationService>, String, String) {
        let coordination = alone(dir);
        let new = NewCoordinator::new("me", vec!["p".into(), "q".into()]).unwrap();
        let id = coordination.coordinators.create(new, "t").unwrap().id;
        let env = coordination.queue_env();
        let args = serde_json::json!({"project": "p", "title": "one", "brief": "go"});
        let (made, _) = queue::serve(
            &env,
            id.as_str(),
            &["p".to_owned(), "q".to_owned()],
            &|p| Some(p.to_owned()),
            &|_| vec!["p".to_owned()],
            "enqueue_task",
            &args.to_string(),
        )
        .unwrap();
        let task = made["id"].as_str().unwrap().to_owned();
        let selection = ["p".to_owned(), "q".to_owned()];
        start_task::claim(
            &env,
            id.as_str(),
            &selection,
            &task,
            false,
            FixedFlow::of_a_test(),
        )
        .unwrap();
        let unit = NewUnit::new("p", queue::task_branch(&task), "d1")
            .unwrap()
            .for_coordinator(CoordinatorId::new(id.as_str()))
            .with_session("s1");
        let unit = coordination.units.start_unit(unit).unwrap();
        coordination
            .queue
            .link_unit(&task, unit.record.id.as_str())
            .unwrap();
        crate::coordination::board::record_plan(&env, unit.record.id.as_str(), "first this")
            .unwrap();
        (coordination, id.as_str().to_owned(), task)
    }

    fn watch(
        coordination: &Arc<CoordinationService>,
        coordinator: &str,
        args: serde_json::Value,
    ) -> Result<String, CoordinatorCallError> {
        let row = |identity: &str| ProjectRow {
            identity: identity.to_owned(),
            ..ProjectRow::default()
        };
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(serve_prs(
            Arc::clone(coordination),
            Arc::new(ListOnly),
            CallerRole::Coordinator(CoordinatorId::new(coordinator)),
            "session".to_owned(),
            vec![row("p"), row("q")],
            "watch_pr".to_owned(),
            args.to_string(),
            1_000,
        ))
    }

    #[test]
    fn watching_a_pull_request_of_another_project_than_the_tasks_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let (coordination, coordinator, task) = board_with_a_planned_task(dir.path());
        let named =
            |project: &str| serde_json::json!({"task": task, "project": project, "number": 5});
        let refused = watch(&coordination, &coordinator, named("q")).unwrap_err();
        assert_eq!(refused.code, "not_in_unit");
        assert!(
            coordination.prs.open().unwrap().is_empty(),
            "nothing registered"
        );
        watch(&coordination, &coordinator, named("p")).expect("its own project is watched");
        assert_eq!(coordination.prs.open().unwrap().len(), 1);
    }

    /// #2903 FR-007, FR-008: the task of a worker; null for a coordinator, a session without a unit
    /// and a worker whose task is over; and an error, not null, when the store cannot be read.
    #[test]
    fn the_task_of_a_session_is_read_for_a_worker_only_and_a_store_error_is_none() {
        let board = crate::coordination::operations::fixtures::Board::new();
        let coordination = &board.coordination;
        let (task, unit) = board.worker("one", "s1");
        let state = |caller, session: &str| task_state_of(coordination, caller, session.to_owned());
        let shown = board.shown(&task);
        assert_eq!(
            state(CallerRole::Worker, "s1").unwrap(),
            serde_json::json!({"task": {"id": task, "phase": "plan", "waiting": shown["waiting"]}})
        );
        let none = serde_json::json!({ "task": null });
        let coordinator = CallerRole::Coordinator(CoordinatorId::new("c1"));
        assert_eq!(state(coordinator, "s1").unwrap(), none);
        assert_eq!(state(CallerRole::Worker, "s2").unwrap(), none);

        let db = &coordination.reservations_db;
        let run = |sql: &'static str| db.run(sqlx::query(sql).execute(db.pool())).unwrap();
        run("ALTER TABLE queue_tasks RENAME TO away");
        assert_eq!(
            state(CallerRole::Worker, "s1").unwrap_err().code,
            "internal"
        );
        run("ALTER TABLE away RENAME TO queue_tasks");

        let over = micold_core::coordination::unit::UnitState::Done;
        let id = micold_core::coordination::unit::UnitId::new(unit);
        coordination.units.set_state(&id, over).unwrap();
        queue::settle(&coordination.queue_env()).unwrap();
        assert_eq!(state(CallerRole::Worker, "s1").unwrap(), none);
    }
}
