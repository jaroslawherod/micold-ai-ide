//! The worktree and session operations, callable without a client (feature 034, research R9).
//!
//! The sidebar reaches these through protocol messages (`WorktreeCreate`, `WorktreeDelete`,
//! `WorktreeRename`, `SessionCreate`, `SessionStart`), and the tool server reaches the same
//! functions, so an agent's create is the dialog's create: the same validation, the same naming and
//! placement, the same provenance record, the same safeguards and the same catalog broadcast
//! (FR-009, FR-011). `server::route` wraps each one and keeps its protocol replies.

use std::future::Future;
use std::io;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll, Waker};

use alacritty_terminal::term::TermMode;
use micold_core::platform::mcp::submission::encode_submission;
use micold_core::sessions::cli_reason::{self, AttemptDir, Explanation};
use micold_core::sessions::prompt_template::WorktreeFacts;
use micold_core::sessions::session::{AiCli, SessionId, SessionKind, SessionLocation};
use micold_core::sessions::terminal::LaunchMode;
use micold_core::trackers::github::{choose_remote, RemoteChoice};
use micold_core::workspaces::git::parse_remote_list;
use micold_core::workspaces::git::{Git, GitCli};
use micold_core::workspaces::naming::DerivedNames;
use micold_core::workspaces::project::{validate_rename, RenameError};
use micold_core::workspaces::setup::SetupStart;
use micold_core::workspaces::worktree::{
    create_worktree as git_create_worktree, preflight, remove_worktree, remove_worktree_dir,
    BranchSituation, CreateError, CreateMode, CreateProgressEvent, Leftover,
};

use crate::platform::server::refresh_worktrees_and_broadcast;
use crate::platform::state::DaemonState;
use crate::sessions::supervisor::PtySession;

/// Where a create's progress goes: the requesting window's `OperationProgress` frames, or nowhere
/// (the tool server passes none).
pub type ProgressSink = Box<dyn FnMut(CreateProgressEvent) + Send>;

/// Why a worktree create did not happen.
#[derive(Debug)]
pub enum CreateFailure {
    /// The project is unknown, or not a git repository.
    NotARepository,
    /// Refused before anything was created, or rolled back (FR-034).
    Create(CreateError),
    /// The blocking task itself failed (panicked or was cancelled).
    Task(String),
}

/// A delete that git carried out: whether the branch delete failed, and what could not be removed.
#[derive(Debug)]
pub struct Deleted {
    pub branch_delete_failed: bool,
    pub leftovers: Vec<Leftover>,
}

/// Why a worktree delete did not happen.
#[derive(Debug)]
pub enum DeleteFailure {
    /// The project is unknown, or not a git repository.
    NotARepository,
    /// The worktree hosts live sessions and stopping them was not requested (W2, T052).
    LiveSessions(Vec<SessionId>),
    /// git failed; the sessions are stopped, not archived (FR-023, #2763).
    Git(io::Error),
    /// The blocking task itself failed (panicked or was cancelled).
    Task(String),
}

/// Why a rename did not happen.
#[derive(Debug)]
pub enum RenameFailure {
    Invalid(RenameError),
    Io(io::Error),
}

/// What the create dialog's pre-flight finds for `names` (feature 016): whether the branch is
/// free, exists locally or on a remote, is checked out somewhere, or the directory is taken.
/// Never mutates; `None` when the project is not a git repository.
pub async fn branch_situation(
    state: &Arc<DaemonState>,
    project: &Path,
    names: &DerivedNames,
) -> Option<io::Result<BranchSituation>> {
    let Some((repo, true)) = state.project_repo(project) else {
        return None;
    };
    let included = state.included_worktrees(project);
    let names = names.clone();
    let situation = tokio::task::spawn_blocking(move || {
        let target = repo.join(".claude/worktrees").join(&names.dir_name);
        let target_exists = target.exists()
            && std::fs::read_dir(&target)
                .map(|mut d| d.next().is_some())
                .unwrap_or(false);
        preflight(
            &GitCli::new(),
            &repo,
            &target,
            &names.branch,
            target_exists,
            &included,
        )
    })
    .await
    .unwrap_or_else(|join| Err(io::Error::other(join.to_string())));
    Some(situation)
}

/// Create worktree `names.dir_name` on `names.branch` under `<project>/.claude/worktrees/`, record
/// and broadcast the refreshed catalog, then start the project's setup command in it (feature 1289,
/// FR-010). The setup is only recorded and spawned: nothing here waits for it, and a setup that
/// fails or cannot start never fails the create (FR-013). What it got is returned for
/// `create_worktree`'s result (contract C4).
///
/// Serialized per project by `worktree_gate`, so two creates cannot interleave and a rolled-back
/// one cannot remove the directory a racing one just populated (T120). `git worktree add` runs on
/// the blocking pool and never under the state lock.
pub async fn create_worktree(
    state: &Arc<DaemonState>,
    project: PathBuf,
    names: DerivedNames,
    mode: CreateMode,
    progress: Option<ProgressSink>,
) -> Result<SetupStart, CreateFailure> {
    let Some((repo, true)) = state.project_repo(&project) else {
        return Err(CreateFailure::NotARepository);
    };
    let location = SessionLocation::Worktree(names.dir_name.clone());
    // Read before the blocking task: the included set decides how a blocked holder is described
    // (016 BUG-002, FR-032), and the lock must not be held across the git work.
    let included = state.included_worktrees(&project);
    let gate = state.worktree_gate(&project);
    let _serialized = gate.lock().await;
    // A work order's task credential, for the commands of this create that reach a remote: the
    // worktree add and the submodule fetch (#2126 M5b, FR-011). Plain git for any other create.
    let git = state.git_for_create(&repo.join(".claude/worktrees").join(&names.dir_name));
    let result = tokio::task::spawn_blocking(move || {
        let root = repo.join(".claude/worktrees");
        let target = root.join(&names.dir_name);
        let _ = std::fs::create_dir_all(&root);
        let target_exists = target.exists()
            && std::fs::read_dir(&target)
                .map(|mut d| d.next().is_some())
                .unwrap_or(false);
        let mut progress = progress;
        let mut on_progress = |event: CreateProgressEvent| {
            if let Some(sink) = progress.as_mut() {
                sink(event);
            }
        };
        let r = git_create_worktree(
            &git,
            &repo,
            &target,
            &names,
            target_exists,
            &mode,
            &included,
            &mut on_progress,
        );
        // `RolledBack` is the only outcome in which this attempt created anything at `target`.
        // `DuplicateDir` in particular means the directory was already there — removing it would
        // destroy the user's files (feature 016).
        if matches!(r, Err(CreateError::RolledBack(_))) {
            let _ = std::fs::remove_dir_all(&target);
        }
        r
    })
    .await;
    match result {
        Ok(Ok(worktree)) => {
            refresh_worktrees_and_broadcast(state, project.clone()).await;
            // In the folder just made, not looked up again in the refreshed list (review A-F4).
            Ok(crate::workspaces::setup::start_in(
                state,
                &project,
                location,
                worktree.path,
            ))
        }
        Ok(Err(e)) => Err(CreateFailure::Create(e)),
        Err(join) => Err(CreateFailure::Task(join.to_string())),
    }
}

/// [`create_worktree`] for a worktree created with no parent: it also retires the id and link a
/// reused directory name still held and mints the worktree its own id (spec 1857, FR-001), as the
/// creates that name a parent do. A failed write is logged; the worktree exists either way.
pub async fn create_unparented_worktree(
    state: &Arc<DaemonState>,
    project: PathBuf,
    names: DerivedNames,
    mode: CreateMode,
    progress: Option<ProgressSink>,
) -> Result<SetupStart, CreateFailure> {
    let dir_name = names.dir_name.clone();
    let setup = create_worktree(state, project.clone(), names, mode, progress).await?;
    state.record_worktree_parent(&project, &dir_name, None);
    Ok(setup)
}

/// Delete worktree `dir_name`: refuse when it hosts live sessions and `stop_sessions` is false;
/// otherwise end every process of its sessions, remove it through git, archive its sessions, and
/// broadcast. `delete_branch` deletes the branch it had checked out.
pub async fn delete_worktree(
    state: &Arc<DaemonState>,
    project: PathBuf,
    dir_name: String,
    stop_sessions: bool,
    delete_branch: bool,
) -> Result<Deleted, DeleteFailure> {
    let Some((repo, true)) = state.project_repo(&project) else {
        return Err(DeleteFailure::NotARepository);
    };
    // FR-045: a worktree delete is destructive and often fails with a reason that lives entirely in
    // git's stderr, so the attempt, the refusal and the failure are all logged. Worktree and branch
    // names and git's own message are identity and error text, never terminal content (FR-047).
    tracing::info!(
        project = %project.display(),
        worktree = %dir_name,
        stop_sessions,
        delete_branch,
        "worktree delete requested"
    );
    // Never orphan a live process: a delete with a live session and `stop_sessions: false` fails
    // specifically instead (W2, T052). No mutation has happened yet.
    let live = state.worktree_live_sessions(&project, &dir_name);
    if !live.is_empty() && !stop_sessions {
        tracing::warn!(
            project = %project.display(),
            worktree = %dir_name,
            live_sessions = live.len(),
            "worktree delete refused: live sessions and stop_sessions not set"
        );
        return Err(DeleteFailure::LiveSessions(live));
    }
    // The same path a session in this worktree resolves as its `cwd`, so the env-include cache
    // entry for it can be dropped once the delete succeeds (BUG-003: a worktree recreated for the
    // same branch reuses this exact path).
    let cache_path = repo.join(".claude/worktrees").join(&dir_name);
    // Feature 013 (FR-011/FR-012): the keep/delete choice, resolved against the worktree's actual
    // bound branch from the discovery cache — `None` for an unbound worktree or a kept branch.
    let branch_to_delete = if delete_branch {
        state.worktree_branch(&project, &dir_name)
    } else {
        None
    };
    let dir2 = dir_name.clone();
    // Serialized with creates on the same project (T120/T124).
    let gate = state.worktree_gate(&project);
    let _serialized = gate.lock().await;
    // Feature 1289 (FR-024): a setup run in the worktree is stopped, and its end awaited, before
    // the worktree goes; no run starts there until the delete ends (M4 review A-F4).
    let location = SessionLocation::Worktree(dir_name.clone());
    let _setup_hold = crate::workspaces::setup::stop_and_wait(state, &project, &location).await;
    // #2763: no process of the worktree's sessions may outlive it, so they end before it goes. Each
    // session's gate is held until the delete ends: a start or respawn in flight is waited for, and
    // a later one finds the session archived.
    let sessions = state.worktree_session_ids(&project, &dir_name);
    let mut gates = Vec::with_capacity(sessions.len());
    for id in &sessions {
        gates.push(queue_for_gate(state, *id).await);
    }
    let live = state.worktree_live_sessions(&project, &dir_name);
    if !live.is_empty() && !stop_sessions {
        return Err(DeleteFailure::LiveSessions(live));
    }
    // A session created during that wait is stopped under its own gate too.
    for id in live.iter().filter(|id| !sessions.contains(id)) {
        gates.push(queue_for_gate(state, *id).await);
    }
    // FR-023c: a delete git refuses leaves the sessions running, and a lock is what it refuses
    // even with `--force`. Seen before anything is stopped.
    if locked(&cache_path) {
        tracing::warn!(project = %project.display(), worktree = %dir_name, "worktree delete refused: locked");
        return Err(DeleteFailure::Git(io::Error::other(
            "cannot remove a locked working tree; run `git worktree unlock` first",
        )));
    }
    let stopped_any = !live.is_empty();
    let procs = vec![
        cache_path.clone(),
        project.join(".claude/worktrees").join(&dir_name),
    ];
    end_worktree_processes(state, live, procs.clone()).await;
    let result = tokio::task::spawn_blocking(move || {
        let target = repo.join(".claude/worktrees").join(&dir2);
        let outcome = remove_worktree(&GitCli::new(), &repo, &target, branch_to_delete.as_deref())?;
        // Leftovers are NOT an error: git has already deregistered the worktree, so the delete
        // did partly succeed. Failing here skipped the session cleanup and left the directory to
        // come back as an unregistered orphan — the "I deleted it and it reappeared" report.
        let leftovers = remove_worktree_dir(&target);
        Ok::<(bool, Vec<Leftover>), io::Error>((outcome.branch_delete_failed, leftovers))
    })
    .await;
    match result {
        Ok(Ok((branch_delete_failed, mut leftovers))) => {
            // Gated on the git delete having succeeded (main `d88c7a1`): only now archive the
            // worktree's sessions durably and kill their live processes (outside the lock).
            let (archiving, at, dir) = (Arc::clone(state), project.clone(), dir_name.clone());
            let archived = tokio::task::spawn_blocking(move || {
                archiving.archive_and_remove_worktree_sessions(&at, &dir)
            });
            let archived = archived.await.unwrap_or_else(|e| Err(io::Error::other(e)));
            let killed_any = match archived {
                Ok(ptys) => stopped_any || !ptys.is_empty(),
                Err(e) => {
                    tracing::warn!(%e, "archiving deleted worktree's sessions failed");
                    false
                }
            };
            // A session created while git ran is archived above; its processes end here.
            end_worktree_processes(state, Vec::new(), procs).await;
            // Windows cannot delete a directory a running process has as its working directory,
            // and a kill returns before the job's processes have exited, so retry with a bounded
            // backoff (about 3 s in all) rather than once.
            if killed_any {
                let mut delay = std::time::Duration::from_millis(100);
                for _ in 0..5 {
                    if leftovers.is_empty() {
                        break;
                    }
                    tokio::time::sleep(delay).await;
                    delay *= 2;
                    let target = cache_path.clone();
                    match tokio::task::spawn_blocking(move || remove_worktree_dir(&target)).await {
                        Ok(retried) => leftovers = retried,
                        Err(_) => break,
                    }
                }
            }
            state.invalidate_env_include(&cache_path);
            // Spec 1857 (FR-006): its children keep their link, marked removed; its own go.
            state.forget_worktree_parent(&project, &dir_name);
            // A confirmation still waiting to delete this worktree has nothing left to delete
            // (FR-014, EC-4): it fails `not_found` instead of reaching git.
            state.confirmations_worktree_gone(&project, &dir_name);
            // Feature 482 (W11, FR-020): its review comments go with it, everywhere.
            state.forget_review_worktree(&project, &dir_name);
            // Feature 483 (W5, FR-008): its run leaves its group, and an emptied group goes.
            state.forget_run_worktree(&project, &dir_name);
            // Feature 1289 (FR-016, T038): its setup record and log go, so a worktree recreated
            // under the same name starts afresh (M3 review A-F3).
            crate::workspaces::setup::forget(state, &project, &location);
            if leftovers.is_empty() {
                tracing::info!(
                    project = %project.display(),
                    worktree = %dir_name,
                    branch_delete_failed,
                    "worktree deleted"
                );
            } else {
                // WARN, not ERROR: git released the worktree and the sessions are archived, so this
                // is a partial success. Naming the blockers and their owner is the point (FR-023).
                tracing::warn!(
                    project = %project.display(),
                    worktree = %dir_name,
                    branch_delete_failed,
                    leftovers = %describe_leftovers(&leftovers),
                    "worktree deregistered, but its directory could not be fully removed"
                );
            }
            refresh_worktrees_and_broadcast(state, project).await;
            Ok(Deleted {
                branch_delete_failed,
                leftovers,
            })
        }
        // Failed delete: the sessions were stopped (#2763) but are not archived, so a recoverable
        // failure never becomes permanent loss. Logged at ERROR so it also lands in the
        // recent-errors ring (FR-046).
        Ok(Err(e)) => {
            tracing::error!(
                project = %project.display(),
                worktree = %dir_name,
                error = %e,
                "worktree delete failed"
            );
            Err(DeleteFailure::Git(e))
        }
        Err(join) => {
            tracing::error!(
                project = %project.display(),
                worktree = %dir_name,
                error = %join,
                "worktree delete task failed"
            );
            Err(DeleteFailure::Task(join.to_string()))
        }
    }
}

/// Whether the worktree at `path` is locked (`git worktree lock`): its git directory, which its
/// `.git` file names, holds a `locked` file.
fn locked(path: &Path) -> bool {
    std::fs::read_to_string(path.join(".git")).is_ok_and(|link| {
        link.strip_prefix("gitdir:")
            .is_some_and(|dir| path.join(dir.trim()).join("locked").exists())
    })
}

/// Stop `live` sessions, whose gates the caller holds, then kill whatever else any session of the
/// worktree at `paths` left running (#2763).
async fn end_worktree_processes(
    state: &Arc<DaemonState>,
    live: Vec<SessionId>,
    paths: Vec<PathBuf>,
) {
    let state = Arc::clone(state);
    let ended = tokio::task::spawn_blocking(move || {
        for id in live {
            state.stop_session_gated(id);
        }
        crate::sessions::worktree_procs::end_in(&paths)
    })
    .await;
    if let Err(join) = ended {
        tracing::warn!(error = %join, "ending a worktree's processes failed");
    }
}

/// Give worktree `dir_name` the display name `display_name` and broadcast. A display-name override
/// is durable catalog state; no git is involved.
pub fn rename_worktree(
    state: &Arc<DaemonState>,
    project: &Path,
    dir_name: &str,
    display_name: &str,
) -> Result<(), RenameFailure> {
    let name = validate_rename(display_name).map_err(RenameFailure::Invalid)?;
    state
        .set_worktree_display_name(project, dir_name, &name)
        .map_err(RenameFailure::Io)?;
    state.broadcast_catalog();
    Ok(())
}

/// Start `session`'s process off the async runtime and report whether it is running (T125,
/// feature 034). The caller has already called [`DaemonState::begin_start`], so input typed while
/// this runs is held and replayed.
///
/// Serialized per session by its gate. A failed start moves the catalog and nothing else says so,
/// so it is announced here (feature 026, T087, FR-010): `start_session` records the reason, which
/// fills the wire's `Failed { reason, attempts: 0 }`. A resume has no reply to carry it, and the
/// catalog is the surface both launch modes share. The held input is replayed before the task
/// ends, so whoever acts on its result finds the session already caught up.
pub fn start_session(
    state: &Arc<DaemonState>,
    session: SessionId,
    launch: LaunchMode,
    additional: micold_core::sessions::occupancy::Additional,
) -> tokio::task::JoinHandle<bool> {
    let gate = queue_for_gate(state, session);
    let state = Arc::clone(state);
    tokio::spawn(async move {
        let _serialized = gate.await;
        // The user (or an agent) starting a session is an action that clears the resume budget
        // (#2383, research D7); the startup sweep starts through `start_holding_gate` instead.
        if state.resume_attempts_spent(session) {
            let reset = Arc::clone(&state);
            let _ = tokio::task::spawn_blocking(move || reset.reset_resume_attempts(session)).await;
        }
        start_holding_gate(&state, session, launch, additional)
            .await
            .is_ok()
    })
}

/// The body of [`start_session`], run while its caller holds `session`'s gate: the start's own
/// error when it did not start (BUG-2216: a resumed session's refused prompt says why).
pub(crate) async fn start_holding_gate(
    state: &Arc<DaemonState>,
    session: SessionId,
    launch: LaunchMode,
    additional: micold_core::sessions::occupancy::Additional,
) -> io::Result<()> {
    let worker = Arc::clone(state);
    let outcome = tokio::task::spawn_blocking(move || {
        worker.start_session_gated(session, launch, additional)?;
        // Watch this session's own event log, for a provider that reports one (feature 026,
        // T064). In the same blocking hop as the spawn, and **only** for a session the daemon
        // has just started — that is what keeps a merely discovered session unwatched.
        worker.open_event_log_tail(session);
        // A provider that mints its own conversation ids is bound once it has made one
        // (feature 488, T021); a no-op for the rest.
        worker.bind_minted_conversation(session);
        Ok::<(), io::Error>(())
    })
    .await;
    let result = match outcome {
        Ok(Ok(())) => Ok(()),
        Ok(Err(err)) => {
            tracing::warn!(session = %session.0, %err, "session start failed");
            Err(err)
        }
        Err(join) => {
            tracing::warn!(session = %session.0, error = %join, "session start task failed");
            Err(io::Error::other(join.to_string()))
        }
    };
    state.finish_start(session);
    // After `finish_start`: while the start is in flight the catalog shows the session
    // `Starting`, so the failure is announced once that has ended.
    if result.is_err() {
        state.broadcast_catalog();
    }
    // Every window's connection hears of it, whoever asked for the start: one already viewing
    // the session builds its stream now (an agent's `create_session` has no connection).
    state.announce_session_started(session);
    result
}

/// Stop `session` off the async runtime, as [`DaemonState::stop_session`] does, and report whether
/// the session is known (feature 041, R4).
///
/// Serialized per session by its gate, like a start: the stop waits for a start or a supervision
/// respawn in flight, and holds the gate until the processes have ended and the history is carried,
/// which can take up to `TEARDOWN_WAIT`. So it runs on a task of its own, and a connection's loop
/// that asks for it goes on to its next message at once.
pub fn stop_session(state: &Arc<DaemonState>, session: SessionId) -> tokio::task::JoinHandle<bool> {
    let gate = queue_for_gate(state, session);
    let state = Arc::clone(state);
    tokio::spawn(async move {
        let _serialized = gate.await;
        tokio::task::spawn_blocking(move || state.stop_session_gated(session))
            .await
            .unwrap_or_else(|join| {
                tracing::warn!(session = %session.0, error = %join, "session stop task failed");
                false
            })
    })
}

/// Take a place in the queue for `session`'s gate **now**, and return the wait for it.
///
/// The gate is fair, in the order its waiters were first polled, and a spawned task is first
/// polled whenever the runtime gets to it. Polling once here, on the caller, is what keeps a
/// window's `SessionStop` followed by its `SessionStart` in that order. The poll does not block:
/// it either takes the free gate or joins the queue. The waker it registers is replaced by the
/// task's at the task's first poll.
pub(crate) fn queue_for_gate(
    state: &DaemonState,
    session: SessionId,
) -> Pin<Box<dyn Future<Output = tokio::sync::OwnedMutexGuard<()>> + Send>> {
    let mut waiting = Box::pin(tokio::task::unconstrained(
        state.session_gate(session).lock_owned(),
    ));
    match waiting
        .as_mut()
        .poll(&mut Context::from_waker(Waker::noop()))
    {
        Poll::Ready(held) => Box::pin(std::future::ready(held)),
        Poll::Pending => waiting,
    }
}

/// Render leftover paths for one log field: `path (uid N)`, comma-separated.
///
/// The owner is what makes the line actionable — a foreign uid means the daemon cannot unlink the
/// entry no matter how often the user retries, and points straight at the cause (typically a
/// container that wrote build output through a bind mount as root).
pub fn describe_leftovers(leftovers: &[Leftover]) -> String {
    leftovers
        .iter()
        .map(|l| match l.foreign_uid {
            Some(uid) => format!("{} (uid {uid})", l.path.display()),
            None => l.path.display().to_string(),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Why a submission was not typed into a session (feature 482, W9). Nothing reached the terminal.
#[derive(Debug)]
pub enum Undelivered {
    /// The session has no running primary process.
    NotRunning,
    /// The CLI has no record that it trusts the session's folder, so it may be asking about it, and
    /// the submission's Enter would answer that question (research R12).
    AsksTrust(AiCli),
    /// The terminal has not asked for bracketed paste, so a multi-line text would arrive as several
    /// submissions.
    NoBracketedPaste,
    /// Writing to the terminal failed.
    WriteFailed(io::Error),
}

impl Undelivered {
    /// What to tell the user: why nothing was typed into `session`.
    pub fn message(&self, session: SessionId) -> String {
        match self {
            Self::NotRunning => format!("session {} is not running", session.0),
            Self::AsksTrust(cli) => {
                let display = cli.provider().display_name();
                format!(
                    "{display} has no record that it trusts the folder of session {}, and may be \
                     asking about it, so nothing was typed; trust the project in {display} first",
                    session.0
                )
            }
            Self::NoBracketedPaste => format!(
                "the terminal of session {} does not accept a pasted text (no bracketed paste), \
                 so nothing was typed",
                session.0
            ),
            Self::WriteFailed(err) => format!(
                "the text could not be typed into session {}: {err}",
                session.0
            ),
        }
    }
}

/// Type `text` into `pty` as one submission (research R12): bracketed when the terminal asked for
/// it, and refused when it did not and `require_bracketed` says a plain one will not do.
pub fn write_submission(
    pty: &PtySession,
    text: &str,
    require_bracketed: bool,
) -> Result<(), Undelivered> {
    let bracketed = pty.term().lock().mode().contains(TermMode::BRACKETED_PASTE);
    if require_bracketed && !bracketed {
        return Err(Undelivered::NoBracketedPaste);
    }
    pty.write_input(&encode_submission(text, bracketed))
        .map_err(Undelivered::WriteFailed)
}

/// Type `text` into `session`'s running AI CLI as one bracketed submission (feature 482, W8, W9):
/// its primary process must be alive, its CLI must trust the session's folder, and its terminal
/// must accept a paste. Nothing is typed otherwise. The text is never logged (W12).
pub async fn type_submission(
    state: &Arc<DaemonState>,
    session: SessionId,
    text: &str,
) -> Result<(), Undelivered> {
    let pty = state
        .primary_pty(session)
        .filter(|pty| pty.is_alive())
        .ok_or(Undelivered::NotRunning)?;
    let (cwd, cli) = state
        .session_cwd_and_cli(session)
        .ok_or(Undelivered::NotRunning)?;
    let st = Arc::clone(state);
    let asks = tokio::task::spawn_blocking(move || st.cli_would_ask_trust(&cwd, cli))
        .await
        .map_err(|join| Undelivered::WriteFailed(io::Error::other(join.to_string())))?;
    if asks {
        return Err(Undelivered::AsksTrust(cli));
    }
    if !pty.is_alive() {
        return Err(Undelivered::NotRunning);
    }
    write_submission(&pty, text, true)
}

/// Why the AI CLI a new session would run cannot run where it would (037, FR-012): the reason and
/// what to do, in `cli_reason`'s words. `None` when it is available.
///
/// What is available and the state of the environment it was looked for in come from one
/// resolution of `cwd`, so the reason describes the attempt that did not find the CLI. A refusal
/// drops the cached environment, so the next attempt looks again (D18).
pub async fn cli_unavailable(state: &Arc<DaemonState>, cwd: &Path, cli: AiCli) -> Option<String> {
    let st = Arc::clone(state);
    let place = cwd.to_path_buf();
    let (available, env) =
        match tokio::task::spawn_blocking(move || st.availability_in(&place)).await {
            Ok(found) => found,
            Err(join) => return Some(format!("the AI CLIs could not be looked for: {join}")),
        };
    if available.contains(&cli) {
        return None;
    }
    let image = crate::platform::state::image_reference();
    let Explanation { reason, action } = cli_reason::explain_one(
        cli,
        env,
        crate::platform::state::place(&image),
        AttemptDir::Dir(cwd),
    );
    state.invalidate_env_include(cwd);
    Some(format!("{reason} {action}"))
}

/// The facts the default prompt template renders against for the worktree `dir_name` on `branch`
/// (1161 FR-014, research R5). `{issue}` is the directory's ticket; the title and body are read
/// from GitHub only for a numeric ticket, with GitHub issues turned on, and stay empty on any
/// error or when the read outlasts the state's prompt lookup bound (FR-012). Jira keys are never
/// looked up. The wait runs on the blocking pool.
pub async fn prompt_facts(
    state: &Arc<DaemonState>,
    project: &Path,
    dir_name: &str,
    branch: &str,
) -> WorktreeFacts {
    let mut facts = WorktreeFacts::for_worktree(dir_name, branch);
    let Ok(number) = facts.issue.parse::<u32>() else {
        return facts;
    };
    // #2341 FR-010: a project's held tracker decides, then the daemon's own switch (FR-013).
    let Ok(held) = state.github_issues_for(project) else {
        return facts;
    };
    let (st, project) = (Arc::clone(state), project.to_path_buf());
    let cwd = crate::coordination::work_orders::location_cwd(&project, dir_name);
    let read = tokio::task::spawn_blocking(move || {
        let repo = match held {
            Some(repository) => repository,
            None => {
                let raw = GitCli::new().remote_list(&project).ok()?;
                match choose_remote(&st.resolve_ssh_aliases(parse_remote_list(&raw))) {
                    RemoteChoice::Github { repo, .. } => repo,
                    RemoteChoice::NoGithubRemote => return None,
                }
            }
        };
        // With the project token of the worktree's task, when one is held there (BUG-2222).
        st.issue_lookup_at(&project, &cwd)?
            .read_issue(&repo, number)
            .ok()
    });
    if let Ok(Ok(Some(snapshot))) = tokio::time::timeout(state.prompt_lookup_bound(), read).await {
        facts.issue_title = snapshot.title;
        facts.issue_body = snapshot.body_text;
    }
    facts
}

/// Where a new session goes and what it runs (see [`create_session_with_prompt`]).
#[derive(Debug, Clone, Copy)]
pub struct NewSession<'a> {
    /// The project it belongs to.
    pub project: &'a Path,
    /// Its entry: a worktree directory name, `""` for the project root.
    pub worktree_dir: &'a str,
    /// The directory it runs in (the entry's root).
    pub cwd: &'a Path,
    /// The AI CLI it runs.
    pub cli: AiCli,
    /// Whether it is structured; `None` lets the core decide (#2225: structured for Claude Code).
    pub structured: Option<bool>,
    /// An explicit request for a session beside the entry's existing one (feature 776, FR-015).
    pub additional: micold_core::sessions::occupancy::Additional,
    /// The model, effort and permission mode the caller picked (#2226); `None`, or none given,
    /// creates the session as before.
    pub parameters: Option<&'a micold_core::platform::mcp::tools::SessionParameters>,
    /// The role and depth stored with the session (spec 2414 FR-001). Built by the daemon, never
    /// from a tool argument: the MCP path passes the depth its limit check admitted.
    pub standing: micold_core::workspaces::depth::Standing,
}

/// A new session's first input (see [`create_session_with_prompt`]).
#[derive(Debug, Clone, Copy)]
pub struct FirstPrompt<'a> {
    /// What to type, as one submission.
    pub text: &'a str,
    /// When it was asked for: the first-prompt bound counts from here.
    pub asked: tokio::time::Instant,
    /// Refuse a terminal that has not asked for bracketed paste (see [`write_submission`]).
    pub require_bracketed: bool,
}

/// Why a new session's first prompt was not typed (034 FR-017, 482 W9). Nothing reached its
/// terminal; the session itself stays, as any session the user created would.
#[derive(Debug)]
pub enum FirstPromptUndelivered {
    /// The session's process did not start.
    NotStarted,
    /// The CLI would first ask whether to trust the folder; the prompt's Enter would answer it.
    AsksTrust(AiCli),
    /// The CLI was not ready for input within the first-prompt bound of the request.
    NotReady(AiCli, std::time::Duration),
    /// Typing it failed.
    Typing(Undelivered),
    /// A structured session refused it or could not be written to (feature 938, R8).
    Message(crate::sessions::structured::UserMessageUndelivered),
}

impl FirstPromptUndelivered {
    /// What to tell the user: why nothing was typed into `session`.
    pub fn message(&self, session: SessionId) -> String {
        match self {
            Self::NotStarted => "the session did not start, so the prompt was not typed".into(),
            Self::AsksTrust(cli) => {
                let display = cli.provider().display_name();
                format!(
                    "{display} would first ask whether to trust this folder, so the prompt was not \
                     typed; trust the project in {display} first"
                )
            }
            Self::NotReady(cli, bound) => format!(
                "{} was not ready for input within {} s of the request, so the prompt was not typed",
                cli.provider().display_name(),
                bound.as_secs()
            ),
            Self::Typing(why) => why.message(session),
            Self::Message(why) => why.to_string(),
        }
    }
}

/// Create a session in `new`'s entry, start it fresh (never a resume), and, given a `prompt`, type
/// it as the session's first input once its CLI is ready, if that happens within the first-prompt
/// bound of `prompt.asked` (034 FR-017, 482 W7). A ready signal after the bound types nothing: the
/// wait has ended, and nothing else writes the prompt.
///
/// `Err` when the session record could not be created, including because the location already
/// has a session (feature 776). Otherwise the session exists, whether or not it started, and the
/// inner result says whether the prompt was typed (`Ok` with no prompt). The prompt is never
/// logged.
pub async fn create_session_with_prompt(
    state: &Arc<DaemonState>,
    new: NewSession<'_>,
    prompt: Option<FirstPrompt<'_>>,
) -> Result<
    (SessionId, Result<(), FirstPromptUndelivered>),
    crate::platform::catalog::CreateSessionError,
> {
    let session = create_record(state, &new)?;
    // The record exists, so the creation's own check (FR-002) has passed or was waived: the
    // start is not asked again about another live session of the location.
    let additional = micold_core::sessions::occupancy::Additional::Yes;
    Ok(start_with_prompt(
        state,
        session,
        new.cwd,
        new.cli,
        LaunchMode::Fresh,
        additional,
        prompt,
    )
    .await)
}

/// The session record of `new`. A call that gave a model, an effort or a permission mode (#2226)
/// creates a structured one in the mode asked for (Auto when none, FR-011) and stores the picks
/// before anything starts, so the first launch carries them (FR-009); a pick the catalog cannot
/// store rolls the record back, leaving no session.
fn create_record(
    state: &Arc<DaemonState>,
    new: &NewSession<'_>,
) -> Result<SessionId, crate::platform::catalog::CreateSessionError> {
    use micold_core::sessions::session::{PermissionMode, SessionKind};
    let Some(picks) = new.parameters.filter(|p| p.forces_structured()) else {
        return state.create_session(
            new.project,
            new.worktree_dir,
            new.cli,
            new.structured,
            new.additional,
            new.standing,
        );
    };
    let session = state.create_session_in_mode(
        new.project,
        new.worktree_dir,
        new.cli,
        SessionKind::Structured,
        picks.permission_mode.unwrap_or(PermissionMode::Auto),
        new.additional,
        new.standing,
    )?;
    let stored = picks
        .model
        .as_ref()
        .map_or(Ok(()), |model| state.keep_model(session, model))
        .and_then(|()| {
            picks.effort.as_ref().map_or(Ok(()), |effort| {
                state.keep_effort(session, effort).map(drop)
            })
        });
    if let Err(why) = stored {
        // The record appeared in the catalog: archive it so clients see it go again.
        if let Err(err) = state.delete_session(session) {
            tracing::warn!(session = %session.0, %err, "could not roll back a session whose picks were not stored");
        }
        return Err(crate::platform::catalog::CreateSessionError::Io(
            std::io::Error::other(why),
        ));
    }
    Ok(session)
}

/// Start `session` (a fresh one, or an existing one resumed) and type `prompt` as its next input
/// once its CLI is ready (see [`create_session_with_prompt`]). A structured session gets it as its
/// first user message right after the spawn (feature 938, R8). Only a caller with a new prompt
/// passes one: supervision respawns, `SessionStart` and `SessionRestart` pass `None` (FR-007).
pub async fn start_with_prompt(
    state: &Arc<DaemonState>,
    session: SessionId,
    cwd: &Path,
    cli: AiCli,
    launch: LaunchMode,
    additional: micold_core::sessions::occupancy::Additional,
    prompt: Option<FirstPrompt<'_>>,
) -> (SessionId, Result<(), FirstPromptUndelivered>) {
    let started = start_announced(state, session, launch, additional).await;
    let Some(prompt) = prompt else {
        return (session, Ok(()));
    };
    if !started {
        return (session, Err(FirstPromptUndelivered::NotStarted));
    }
    (
        session,
        type_first_prompt(state, session, cwd, cli, prompt).await,
    )
}

/// Start `session` as [`start_session`] does, with every window told it is starting first; whether
/// it is running.
async fn start_announced(
    state: &Arc<DaemonState>,
    session: SessionId,
    launch: LaunchMode,
    additional: micold_core::sessions::occupancy::Additional,
) -> bool {
    state.begin_start(session);
    state.broadcast_catalog();
    start_session(state, session, launch, additional)
        .await
        .unwrap_or(false)
}

/// Type `prompt` into `session`, which has just started, as its next input once its CLI is ready
/// (see [`create_session_with_prompt`]); a structured session gets it as a user message at once.
async fn type_first_prompt(
    state: &Arc<DaemonState>,
    session: SessionId,
    cwd: &Path,
    cli: AiCli,
    prompt: FirstPrompt<'_>,
) -> Result<(), FirstPromptUndelivered> {
    // Stream-json input is read from the start: no trust or readiness wait (feature 938, R8).
    if state.session_kind(session) == Some(SessionKind::Structured) {
        let st = Arc::clone(state);
        let text = prompt.text.to_owned();
        let sent = tokio::task::spawn_blocking(move || st.send_user_message(session, &text))
            .await
            .unwrap_or_else(|e| {
                Err(
                    crate::sessions::structured::UserMessageUndelivered::WriteFailed(
                        io::Error::other(e),
                    ),
                )
            });
        return sent.map_err(FirstPromptUndelivered::Message);
    }
    let st = Arc::clone(state);
    let place = cwd.to_path_buf();
    // A failed check counts as asking: typing into a trust question would answer it.
    let asks = tokio::task::spawn_blocking(move || st.cli_would_ask_trust(&place, cli))
        .await
        .unwrap_or(true);
    if asks {
        return Err(FirstPromptUndelivered::AsksTrust(cli));
    }
    let bound = state.first_prompt_bound();
    if !state
        .wait_ready_for_input(session, prompt.asked + bound)
        .await
    {
        return Err(FirstPromptUndelivered::NotReady(cli, bound));
    }
    let Some(pty) = state.primary_pty(session) else {
        return Err(FirstPromptUndelivered::Typing(Undelivered::NotRunning));
    };
    write_submission(&pty, prompt.text, prompt.require_bracketed)
        .map_err(FirstPromptUndelivered::Typing)
}

/// Type `text` into `session`, which has just started, as its first input once its CLI is ready
/// (see [`type_first_prompt`]); a prompt that cannot be typed is logged by its reason, never by
/// its text (#2061 M6c3: a web client's new session with a first prompt).
pub async fn type_after_start(
    state: &Arc<DaemonState>,
    session: SessionId,
    text: &str,
    asked: tokio::time::Instant,
) {
    let Some((cwd, cli)) = state.session_cwd_and_cli(session) else {
        return;
    };
    // As the create-worktree dialog's first prompt (`WorktreeCreate.session`): a plain paste will do.
    let prompt = FirstPrompt {
        text,
        asked,
        require_bracketed: false,
    };
    if let Err(why) = type_first_prompt(state, session, &cwd, cli, prompt).await {
        tracing::warn!(
            session = %session.0,
            reason = %why.message(session),
            "a new session's first prompt was not typed"
        );
    }
}

/// Carry out a switch of kind [`DaemonState::begin_switch`] began (#943 R8 steps 4–5): the
/// session's processes end as `SessionStop` ends them, its history notes the switch after the
/// ended process's last event, and it starts in the new kind, resuming its conversation (a new
/// one when its CLI never recorded one, FR-020) with its model choice and, when structured, its
/// permission mode. A start that fails is reported as any failed start is, and the new kind stays
/// (US5 scenario 7). Messages sent meanwhile wait on hold (FR-025). The switch is over once the new
/// process started; a terminal-only command is then typed on a task of its own once the CLI is
/// ready (FR-022), so neither the answer nor the session waits for that.
pub async fn switch_kind(state: &Arc<DaemonState>, begun: crate::platform::state::BegunSwitch) {
    let crate::platform::state::BegunSwitch {
        session,
        to,
        command,
        cwd,
        cli,
    } = begun;
    let asked = tokio::time::Instant::now();
    let ending = SwitchEnding {
        state: Some(Arc::clone(state)),
        session,
    };
    let _ = stop_session(state, session).await;
    let st = Arc::clone(state);
    let launch = tokio::task::spawn_blocking(move || {
        st.note_kind_switched(session, to);
        st.switch_launch(session)
    })
    .await
    .unwrap_or(LaunchMode::Resume);
    // The session ran here before the switch: the location's other sessions do not stop it.
    let started = start_announced(
        state,
        session,
        launch,
        micold_core::sessions::occupancy::Additional::Yes,
    )
    .await;
    ending.end().await;
    tracing::info!(session = %session.0, ?to, started, "session switched kind");
    let Some(command) = command.filter(|_| started) else {
        return;
    };
    let state = Arc::clone(state);
    tokio::spawn(async move {
        let prompt = FirstPrompt {
            text: &command,
            asked,
            require_bracketed: false,
        };
        if let Err(why) = type_first_prompt(&state, session, &cwd, cli, prompt).await {
            tracing::warn!(
                session = %session.0,
                reason = %why.message(session),
                "the switch's command was not typed"
            );
        }
    });
}

/// Ends a switch of kind on every way out of [`switch_kind`], a panic included: a session left
/// switching would hold its messages for good (FR-025).
struct SwitchEnding {
    state: Option<Arc<DaemonState>>,
    session: SessionId,
}

impl SwitchEnding {
    /// End the switch now, and write the delivery that makes, if any.
    async fn end(mut self) {
        if let Some(state) = self.state.take() {
            let session = self.session;
            let _ = tokio::task::spawn_blocking(move || end_switch(&state, session)).await;
        }
    }
}

impl Drop for SwitchEnding {
    fn drop(&mut self) {
        if let Some(state) = self.state.take() {
            let session = self.session;
            drop(tokio::task::spawn_blocking(move || {
                end_switch(&state, session)
            }));
        }
    }
}

/// [`DaemonState::switch_ended`], and its delivery written. **Blocking**.
fn end_switch(state: &DaemonState, session: SessionId) {
    if let Some(delivery) = state.switch_ended(session) {
        let _ = state.deliver(delivery);
    }
}

/// Why [`create_worktree_with_session`] did not give a worktree with its session (feature 776).
#[derive(Debug)]
pub enum WorktreeStartFailure {
    /// The session's CLI is not available where it would run; nothing was created. The text is
    /// `cli_reason`'s.
    CliUnavailable(String),
    /// The worktree was not created.
    Create(CreateFailure),
    /// The worktree was created and the session record was not: the worktree stays, with no
    /// session, which FR-010 allows.
    Session {
        /// The worktree that was created.
        dir_name: String,
        /// Why there is no session.
        error: crate::platform::catalog::CreateSessionError,
    },
    /// The worktree was created and its parent link could not be written (spec 1945, FR-009):
    /// no session was started, so nothing runs unlinked.
    Link {
        /// The worktree that was created.
        dir_name: String,
        /// Why the link was not recorded.
        error: String,
    },
    /// The worktree was created and linked, but an adoption moved its parent meanwhile and it is
    /// past the maximum depth (spec 1857, FR-018): no session was started.
    TooDeep {
        /// The worktree that was created.
        dir_name: String,
        /// The depth it has and the maximum.
        refusal: micold_core::workspaces::depth::DepthRefusal,
    },
}

/// The session `create_worktree_with_session` defines: its CLI, optional first prompt and parent.
#[derive(Debug, Clone, Copy)]
pub struct StartDefinition<'a> {
    /// The AI CLI.
    pub cli: AiCli,
    /// The first input, typed once the CLI is ready.
    pub prompt: Option<FirstPrompt<'a>>,
    /// The parent to record before the session starts (spec 1945, D5), when the caller named one,
    /// at the depth the limit admitted (spec 2286, D4).
    pub parent: Option<&'a micold_core::workspaces::worktree_parent::Placement>,
    /// The model, effort and permission mode the session starts with (#2226).
    pub parameters: Option<&'a micold_core::platform::mcp::tools::SessionParameters>,
}

/// Create worktree `names.dir_name` and its one session together (feature 776, FR-006): the
/// CLI is checked in the project root first, so a missing CLI leaves nothing; then
/// the worktree is created ([`create_worktree`]); then the session through the same locked
/// create path as any other ([`create_session_with_prompt`]). A worktree created whose session
/// could not be stays, as [`WorktreeStartFailure::Session`] says.
pub async fn create_worktree_with_session(
    state: &Arc<DaemonState>,
    project: PathBuf,
    names: DerivedNames,
    mode: CreateMode,
    progress: Option<ProgressSink>,
    definition: StartDefinition<'_>,
) -> Result<(SessionId, Result<(), FirstPromptUndelivered>, SetupStart), WorktreeStartFailure> {
    let Some((repo, true)) = state.project_repo(&project) else {
        return Err(WorktreeStartFailure::Create(CreateFailure::NotARepository));
    };
    let cwd = repo.join(".claude/worktrees").join(&names.dir_name);
    // Looked for in the project root, which the new worktree is a checkout of: the worktree does
    // not exist yet, and no startup script can run in a directory that is not there (#2879). The
    // root's cached environment is shared with the sessions running there, so it is left as it is
    // unless the CLI is missing from it.
    let unavailable = cli_unavailable(state, &repo, definition.cli).await;
    // Whatever an earlier worktree of this name resolved is forgotten, so the session's own start
    // looks again.
    state.invalidate_env_include(&cwd);
    if let Some(why) = unavailable {
        return Err(WorktreeStartFailure::CliUnavailable(why));
    }
    let dir_name = names.dir_name.clone();
    let setup = match create_worktree(state, project.clone(), names, mode, progress).await {
        Ok(setup) => setup,
        Err(e) => return Err(WorktreeStartFailure::Create(e)),
    };
    // Before the session starts, so the agent never runs in a worktree without its link. Recorded
    // with no parent too, which retires the id and link a reused directory name still held and
    // mints the worktree its own id (spec 1857, FR-001); only a link the caller asked for must
    // succeed, a create that asked for none goes on when the write fails.
    match definition.parent {
        Some(_) => state
            .try_record_worktree_parent(&project, &dir_name, definition.parent)
            .map_err(|e| WorktreeStartFailure::Link {
                dir_name: dir_name.clone(),
                error: e.to_string(),
            })?
            .map_err(|refusal| WorktreeStartFailure::TooDeep {
                dir_name: dir_name.clone(),
                refusal,
            })?,
        None => state.record_worktree_parent(&project, &dir_name, None),
    }
    create_session_with_prompt(
        state,
        NewSession {
            project: &project,
            worktree_dir: &dir_name,
            cwd: &cwd,
            cli: definition.cli,
            // #2225 FR-002 (7)(8): omitted is structured for Claude Code; an MCP call's
            // `structured: false` asks for a terminal one. A work order passes no parameters.
            structured: definition.parameters.and_then(|p| p.structured),
            // A worktree this call just made is free: its session is the main one.
            additional: micold_core::sessions::occupancy::Additional::No,
            parameters: definition.parameters,
            // Read after the record above, so it is the standing that was just stored.
            standing: state.location_standing(&project, &dir_name),
        },
        definition.prompt,
    )
    .await
    .map(|(session, typed)| (session, typed, setup))
    .map_err(|error| WorktreeStartFailure::Session { dir_name, error })
}

/// Pick run `number` of `group`: integrate its branch into the group's base branch and record the
/// winner (feature 483, W3, contracts/integration.md). Taken under the project's worktree gate, so
/// two picks of one group run one after the other and the second finds the winner (FR-018). Each
/// refusal changes nothing; the winner is recorded only after the base branch moved. The caller
/// answers, then pushes the project's run groups.
pub async fn pick_run(
    state: &Arc<DaemonState>,
    project: PathBuf,
    group: micold_core::coordination::runs::GroupId,
    number: u8,
) -> Result<micold_core::coordination::runs::Integration, crate::review::comments::Refusal> {
    use crate::review::comments::Refusal;
    use micold_core::coordination::runs::RunStatus;
    use micold_core::platform::protocol::messages::ErrorKind;

    let Some((repo, true)) = state.project_repo(&project) else {
        return Err(Refusal::new(
            ErrorKind::InvalidInput,
            format!("{} is not a known git repository", project.display()),
        ));
    };
    let gate = state.worktree_gate(&project);
    let _serialized = gate.lock().await;
    let Some(held) = state.run_group(&project, group) else {
        return Err(Refusal::new(ErrorKind::NotFound, "no such run group"));
    };
    if held.winner.is_some() {
        return Err(Refusal::new(
            ErrorKind::Refused,
            "this group already has a winner",
        ));
    }
    if let Some(run) = held
        .runs
        .iter()
        .find(|run| matches!(run.status, RunStatus::Creating | RunStatus::Starting))
    {
        return Err(Refusal::new(
            ErrorKind::Busy,
            format!("run {} is still being created or started", run.number),
        ));
    }
    let Some(run) = held.runs.iter().find(|run| run.number == number) else {
        return Err(Refusal::new(ErrorKind::NotFound, "no such run"));
    };
    match &run.status {
        RunStatus::Failed { reason, .. } => {
            return Err(Refusal::new(
                ErrorKind::Refused,
                format!("run {number} failed and has nothing to pick: {reason}"),
            ))
        }
        RunStatus::Picked => {
            return Err(Refusal::new(
                ErrorKind::Refused,
                "this group already has a winner",
            ))
        }
        _ => {}
    }
    let job = PickJob {
        repo: repo.clone(),
        worktree: repo.join(".claude/worktrees").join(&run.names.dir_name),
        base: held.base_branch.clone(),
        branch: run.names.branch.clone(),
        number,
        group_name: held.name.clone(),
    };
    let integration = tokio::task::spawn_blocking(move || integrate_pick(&GitCli::new(), &job))
        .await
        .map_err(|err| {
            Refusal::new(
                ErrorKind::Refused,
                format!("the pick did not finish: {err}"),
            )
        })?
        .map_err(|refusal| pick_refusal(number, &held.base_branch, refusal))?;
    if !state.record_pick(&project, group, number) {
        tracing::warn!(project = %project.display(), %group, run = number, "pick not recorded: the group is gone");
    }
    tracing::info!(project = %project.display(), %group, run = number, "run picked");
    Ok(integration)
}

/// What [`integrate_pick`] needs, read before the blocking work starts.
struct PickJob {
    repo: PathBuf,
    worktree: PathBuf,
    base: String,
    branch: String,
    number: u8,
    group_name: String,
}

/// W3 steps 5 to 8 and the integration of contracts/integration.md. Changes nothing unless it
/// returns `Ok`.
fn integrate_pick(
    git: &dyn micold_core::workspaces::git::Git,
    job: &PickJob,
) -> Result<
    micold_core::coordination::runs::Integration,
    micold_core::coordination::runs::PickRefusal,
> {
    use micold_core::coordination::runs::integrate::{self, Plan};
    use micold_core::coordination::runs::{Integration, PickRefusal};
    use micold_core::workspaces::git::MergeTree;

    let git_err = |err: io::Error| PickRefusal::Git(err.to_string());
    let files = micold_core::coordination::runs::summary::read_uncommitted_files(
        git,
        &job.worktree,
        &job.base,
    )
    .map_err(git_err)?;
    if !files.is_empty() {
        return Err(PickRefusal::Uncommitted { files });
    }
    // I1: observed once.
    let base_tip = git
        .branch_tip(&job.repo, &job.base)
        .ok_or_else(|| PickRefusal::Git(format!("no local branch {}", job.base)))?;
    let run_tip = git
        .branch_tip(&job.repo, &job.branch)
        .ok_or_else(|| PickRefusal::RunUnavailable(format!("no branch {}", job.branch)))?;
    let records = git
        .worktree_list_porcelain(&job.repo)
        .map(|raw| micold_core::workspaces::worktree::parse_worktrees(&raw))
        .map_err(git_err)?;
    let checkout = records
        .iter()
        .find(|record| record.branch.as_deref() == Some(job.base.as_str()))
        .map(|record| record.path.clone());
    // I2: nothing is written by the pre-check.
    let tree = match git.merge_tree_write_tree(&job.repo, &base_tip, &run_tip) {
        Ok(MergeTree::Clean { tree }) => tree,
        Ok(MergeTree::Conflicts { files }) => return Err(PickRefusal::Conflicts { files }),
        Err(err) => return Err(integrate::classify_stderr(&err.to_string())),
    };
    // A run whose work the base branch already holds has nothing to integrate.
    if git.is_ancestor(&job.repo, &run_tip, &base_tip) == Some(true) {
        return Ok(Integration::FastForward { base_tip });
    }
    let is_ancestor = git
        .is_ancestor(&job.repo, &base_tip, &run_tip)
        .ok_or_else(|| PickRefusal::Git("git could not compare the two branches".into()))?;
    match integrate::plan(&run_tip, is_ancestor, checkout.as_deref()) {
        Plan::FastForward { run_tip } => {
            move_base(git, job, &run_tip, &base_tip)?;
            Ok(Integration::FastForward { base_tip: run_tip })
        }
        Plan::MergeCommit => {
            let message = integrate::merge_message(job.number, &job.group_name, &job.base);
            let commit = git
                .commit_tree_merge(&job.repo, &tree, &base_tip, &run_tip, &message)
                .map_err(git_err)?;
            move_base(git, job, &commit, &base_tip)?;
            Ok(Integration::MergeCommit { commit })
        }
        Plan::MergeInCheckout { path } => {
            if git.branch_tip(&job.repo, &job.base).as_deref() != Some(base_tip.as_str()) {
                return Err(PickRefusal::BaseMoved);
            }
            if let Err(err) = git.merge_in_checkout(&path, &job.branch) {
                return Err(PickRefusal::BaseBusy(err.to_string()));
            }
            let new_tip = git
                .branch_tip(&job.repo, &job.base)
                .ok_or_else(|| PickRefusal::Git(format!("no local branch {}", job.base)))?;
            Ok(if new_tip == run_tip {
                Integration::FastForward { base_tip: new_tip }
            } else {
                Integration::MergeCommit { commit: new_tip }
            })
        }
    }
}

/// I5 without a checkout: the compare-and-swap. A failure with the branch no longer at `old` is
/// `BaseMoved`; any other is git's.
fn move_base(
    git: &dyn micold_core::workspaces::git::Git,
    job: &PickJob,
    new: &str,
    old: &str,
) -> Result<(), micold_core::coordination::runs::PickRefusal> {
    use micold_core::coordination::runs::PickRefusal;
    match git.update_ref_cas(&job.repo, &job.base, new, old) {
        Ok(()) => Ok(()),
        Err(err) if git.branch_tip(&job.repo, &job.base).as_deref() != Some(old) => {
            tracing::debug!(%err, "base branch moved during a pick");
            Err(PickRefusal::BaseMoved)
        }
        Err(err) => Err(PickRefusal::Git(err.to_string())),
    }
}

/// A refusal in words the user can act on; every one says nothing changed or what to do.
fn pick_refusal(
    number: u8,
    base: &str,
    refusal: micold_core::coordination::runs::PickRefusal,
) -> crate::review::comments::Refusal {
    use micold_core::coordination::runs::PickRefusal as R;
    use micold_core::platform::protocol::messages::ErrorKind;
    fn list(files: &[micold_core::review::RelPath]) -> String {
        const SHOWN: usize = 20;
        let mut text = files
            .iter()
            .take(SHOWN)
            .map(|f| f.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        if files.len() > SHOWN {
            text.push_str(&format!(" and {} more", files.len() - SHOWN));
        }
        text
    }
    let message = match refusal {
        R::AlreadyPicked => "this group already has a winner".to_owned(),
        R::RunUnavailable(why) => format!("run {number} cannot be picked: {why}"),
        R::Uncommitted { files } => format!(
            "run {number} has uncommitted changes in {}. Commit them (for example in the run's session or terminal) and pick again.",
            list(&files)
        ),
        R::Conflicts { files } => format!(
            "run {number} conflicts with {base} in {}. Nothing was changed.",
            list(&files)
        ),
        R::BaseBusy(why) => format!(
            "{base} is checked out and git refused the merge, so nothing was changed: {why}"
        ),
        R::BaseMoved => format!("{base} moved while run {number} was being picked. Nothing was changed; pick again."),
        R::GitTooOld => "picking needs git 2.38 or newer. Nothing was changed.".to_owned(),
        R::Git(why) => format!("git failed, so nothing was changed: {why}"),
    };
    crate::review::comments::Refusal::new(ErrorKind::Refused, message)
}
