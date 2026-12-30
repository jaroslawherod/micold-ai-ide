//! The daemon's side of a work order (#2126 M5a/M5b, FR-007, FR-008, FR-011, FR-019;
//! contracts/work-order.md): check the order against what this daemon knows, hold its token for
//! the task, and turn it into the operation it asks for.
//!
//! The daemon does only git work on its own disk and only when an order says so: a worktree (with
//! or without a session) and a clone by URL. Every refusal is an `OperationError` naming its code
//! (`project_mismatch`, a malformed order), and a refused order holds no token.

use std::path::Path;
use std::sync::Arc;

use micold_core::coordination::work_order::{TaskId, WorkOrder, WorkOrderKind};
use micold_core::platform::protocol::messages::{ClientMsg, DaemonMsg, ErrorKind, OperationResult};
use micold_core::sessions::session::SessionLocation;

use crate::platform::state::{ClientId, DaemonState};

/// The code of an order whose project is not the one at the path it names.
pub const PROJECT_MISMATCH: &str = "project_mismatch";

fn refuse(state: &DaemonState, id: ClientId, req: u64, message: String) {
    state.send(
        id,
        DaemonMsg::OperationError {
            req,
            kind: ErrorKind::Refused,
            message,
            detail: None,
        },
    );
}

/// The end of a task this daemon holds a token for: dropped, the task's holding, socket and session
/// environment go (FR-009). Every way out of the work an order started (an early return, a failure,
/// a panic) ends the task unless [`TaskEnd::keep`] says a session lives on.
#[derive(Default)]
pub struct TaskEnd(Option<(Arc<DaemonState>, TaskId)>);

impl TaskEnd {
    fn of(state: &Arc<DaemonState>, task: &TaskId) -> Self {
        Self(Some((Arc::clone(state), task.clone())))
    }

    /// A session now keeps the task: it ends with the orchestrator's `EndTask`.
    pub fn keep(&mut self) {
        self.0 = None;
    }
}

impl Drop for TaskEnd {
    fn drop(&mut self) {
        if let Some((state, task)) = self.0.take() {
            state.end_task(&task);
        }
    }
}

/// Check `order` for `project` and start it. A worktree or session order returns the
/// `WorktreeCreate` the caller runs next, with the guard that ends its task; a clone order is run
/// here and answered as an add by URL, and so is a refusal: both return `None`.
pub async fn accept(
    state: &Arc<DaemonState>,
    id: ClientId,
    req: u64,
    project: &Path,
    order: WorkOrder,
    arrived: u64,
) -> Option<(ClientMsg, TaskEnd)> {
    if order.kind == WorkOrderKind::Clone {
        clone(state, id, req, order).await;
        return None;
    }
    // #2679: not work on the project, only its upstreams kept for later starts.
    if order.kind == WorkOrderKind::Upstreams {
        state.task_tokens().upstreams().set_project(
            project,
            order.task_id.as_str(),
            order.upstreams,
        );
        state.send(
            id,
            DaemonMsg::OperationOk {
                req,
                result: OperationResult::Ack,
            },
        );
        return None;
    }
    {
        let (state, project) = (Arc::clone(state), project.to_path_buf());
        let _ = tokio::task::spawn_blocking(move || state.adopt_ordered_project(&project)).await;
    }
    let listed = match same_project(state, project, &order.project_identity).await {
        Ok(listed) => listed,
        Err(message) => {
            refuse(state, id, req, message);
            return None;
        }
    };
    // The orchestrator refused a reserved name on save; the daemon refuses it again, so an older
    // or other orchestrator cannot start a session with one (#2175, FR-045).
    if let Some(refusal) = order
        .env_allowlist
        .iter()
        .find_map(|name| micold_core::sessions::session_env::check_name(name).err())
    {
        refuse(state, id, req, format!("{}: {refusal}", refusal.code()));
        return None;
    }
    // The project's author, for the sessions it starts with no order of their own (#2248). The
    // author of another project's work here is none for them (#2816).
    if !order.for_another_project {
        state.remember_project_identity(project, order.git_identity.as_ref());
    }
    if order.kind == WorkOrderKind::Location {
        hold_location(state, id, req, project, &order, listed, arrived).await;
        return None;
    }
    let create = match order.worktree_create(req, project.to_path_buf()) {
        Ok(create) => create,
        Err(message) => {
            refuse(state, id, req, message);
            return None;
        }
    };
    // The create's git, and a session's after it, ask this task's socket (FR-011); a worktree order
    // holds the token for the create alone (FR-009). A project with no token holds none, so git
    // names the missing token instead of reaching for another. A worktree order with no token
    // changes nothing: the daemon's own credentials apply, as before M5b. The task is held before
    // the Jira settings are applied, so an order refused for either leaves neither behind.
    let mut end = TaskEnd::default();
    if order.kind == WorkOrderKind::Session || order.token.is_some() || !order.upstreams.is_empty()
    {
        if let Some((repo, true)) = state.project_repo(project) {
            let cwd = repo.join(".claude/worktrees").join(&order.dir_name);
            // The identity probe runs git: off the async worker (#2248).
            let held = {
                let (state, order) = (Arc::clone(state), order.clone());
                tokio::task::spawn_blocking(move || {
                    state.begin_session_task(
                        &order.task_id,
                        &order.project_identity,
                        order.token.as_ref(),
                        &order.env_allowlist,
                        &order.upstreams,
                        order.git_identity.as_ref(),
                        &cwd,
                    )
                })
                .await
                .unwrap_or_else(|e| Err(std::io::Error::other(e)))
            };
            if let Err(e) = held {
                refuse(
                    state,
                    id,
                    req,
                    format!("could not hold the task's token: {e}"),
                );
                return None;
            }
            end = TaskEnd::of(state, &order.task_id);
            hold_with_task(state, project, &order);
        }
    }
    // A refusal here drops `end`, which ends the task just held.
    if let Err(message) = apply_jira(state, project, &order, listed).await {
        refuse(state, id, req, message);
        return None;
    }
    Some((create, end))
}

/// Hold the order's tracker (#2341), its worker's rule (#3072) and the project's implementation
/// rules (#3160) with its task, in memory:
/// `end_task` drops them.
fn hold_with_task(state: &Arc<DaemonState>, project: &Path, order: &WorkOrder) {
    if let Some(tracker) = order.tracker.clone() {
        state.held_trackers().hold(&order.task_id, project, tracker);
    }
    state.held_fix_rules().hold(&order.task_id, order.auto_fix);
    state.held_rules().hold(&order.task_id, order.rules.clone());
}

/// Hold a location order's token for the sessions there (#2126 M6, FR-008, FR-011): their AI CLI
/// and shells get the task's git environment, and the task lives until the location has no session
/// left (`DaemonState::begin_location_task`). A location this daemon does not have is refused,
/// holding nothing; a plain folder that is no git repository is acknowledged and holds nothing
/// either, as a worktree order there does (review A F3). So is an order with nothing to hold, unless
/// a task is there to take what it had from (#2816).
async fn hold_location(
    state: &Arc<DaemonState>,
    id: ClientId,
    req: u64,
    project: &Path,
    order: &WorkOrder,
    listed: bool,
    arrived: u64,
) {
    let dir = match order.location_dir() {
        Ok(dir) => dir,
        Err(message) => return refuse(state, id, req, message),
    };
    let Some((_, git)) = state.project_repo(project) else {
        return refuse(
            state,
            id,
            req,
            format!("work order refused: no project at {}", project.display()),
        );
    };
    let cwd = location_cwd(project, dir);
    if git && !cwd.is_dir() {
        return refuse(
            state,
            id,
            req,
            format!("work order refused: no location {}", cwd.display()),
        );
    }
    let nothing = order.token.is_none()
        && order.upstreams.is_empty()
        && order.git_identity.is_none()
        && order.tracker.is_none()
        && order.auto_fix.is_none()
        && order.rules.is_none();
    if !git || (nothing && !state.has_task_in(&cwd)) {
        return match apply_jira(state, project, order, listed).await {
            Ok(()) => ack(state, id, req),
            Err(message) => refuse(state, id, req, message),
        };
    }
    let held = {
        let (state, order) = (Arc::clone(state), order.clone());
        tokio::task::spawn_blocking(move || {
            crate::access::task_tokens::as_of(arrived, || {
                state.begin_location_task(
                    id,
                    &order.task_id,
                    &order.project_identity,
                    order.token.as_ref(),
                    &order.env_allowlist,
                    &order.upstreams,
                    order.git_identity.as_ref(),
                    &cwd,
                )
            })
        })
        .await
        .unwrap_or_else(|e| Err(std::io::Error::other(e)))
    };
    if let Err(e) = held {
        return refuse(
            state,
            id,
            req,
            format!("could not hold the task's token: {e}"),
        );
    }
    hold_with_task(state, project, order);
    match apply_jira(state, project, order, listed).await {
        Ok(()) => ack(state, id, req),
        Err(message) => {
            state.end_task(&order.task_id);
            refuse(state, id, req, message);
        }
    }
}

fn ack(state: &DaemonState, id: ClientId, req: u64) {
    state.send(
        id,
        DaemonMsg::OperationOk {
            req,
            result: OperationResult::Ack,
        },
    );
}

/// The working directory of the sessions in location `dir` of `project` (empty: its checkout).
pub fn location_cwd(project: &Path, dir: &str) -> std::path::PathBuf {
    let location = if dir.is_empty() {
        SessionLocation::Default
    } else {
        SessionLocation::Worktree(dir.to_owned())
    };
    location.cwd(project)
}

/// #2126 M8 (FR-023): the registry's Jira settings for the project, applied once the order passed
/// its own checks and its task is held, and only for a project the daemon `listed`, so a refused
/// order leaves none behind (review A F4, A2 F1); an order without them leaves the daemon's own.
async fn apply_jira(
    state: &Arc<DaemonState>,
    project: &Path,
    order: &WorkOrder,
    listed: bool,
) -> Result<(), String> {
    let Some(jira) = order.jira.clone().filter(|_| listed) else {
        return Ok(());
    };
    let (applying, path) = (Arc::clone(state), project.to_path_buf());
    tokio::task::spawn_blocking(move || applying.apply_project_jira(&path, &jira))
        .await
        .unwrap_or_else(|e| Err(e.to_string()))
}

/// The order's project must be the one this daemon derives for `project` (FR-023): the token a
/// task holds belongs to one project, so an order cannot point it at another's directory. A path
/// the catalog does not list is left to the operation, which says so: `Ok(false)`.
async fn same_project(
    state: &Arc<DaemonState>,
    project: &Path,
    identity: &str,
) -> Result<bool, String> {
    let (listed, path) = (Arc::clone(state), project.to_path_buf());
    let derived = tokio::task::spawn_blocking(move || {
        listed
            .catalog_snapshot()
            .projects
            .into_iter()
            .find(|p| p.path == path)
            .map(|p| p.identity)
    })
    .await
    .ok()
    .flatten();
    match derived {
        Some(derived) if derived.as_str() != identity => Err(format!(
            "{PROJECT_MISMATCH}: the work order is for {identity}, the project at {} is {}",
            project.display(),
            derived.as_str()
        )),
        derived => Ok(derived.is_some()),
    }
}

async fn clone(state: &Arc<DaemonState>, id: ClientId, req: u64, order: WorkOrder) {
    let url = match order.clone_url() {
        Ok(url) => url.to_owned(),
        Err(message) => return refuse(state, id, req, message),
    };
    let Ok(repo) = micold_core::trackers::github_url::parse_github_url(&url) else {
        return refuse(state, id, req, "not a GitHub repository URL".to_owned());
    };
    let expected = crate::workspaces::project_clone::identity_of(&repo);
    if expected.as_str() != order.project_identity {
        return refuse(
            state,
            id,
            req,
            format!(
                "{PROJECT_MISMATCH}: the work order is for {}, its URL is {}",
                order.project_identity,
                expected.as_str()
            ),
        );
    }
    // Held for the clone alone: its git asks this socket and nothing else (FR-011), and the
    // holding ends with the clone (FR-009). With no token the socket says so by project.
    if let Err(e) = state.task_tokens().hold(
        &order.task_id,
        &order.project_identity,
        order.token.as_ref(),
    ) {
        return refuse(
            state,
            id,
            req,
            format!("could not hold the task's token: {e}"),
        );
    }
    crate::platform::server::add_project_url(state, id, req, url, Some(order.task_id)).await;
}
