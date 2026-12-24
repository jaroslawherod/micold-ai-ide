//! A location's setup run on `/api/ws` (#2061 M6a2, contracts/setup-ws.md): one socket's followed
//! run, relayed from a conversation of the orchestrator's own with the owning daemon
//! (`SetupOutputWatch`). The daemon answers a watch with the run's state (`SetupChanged`) and its
//! backlog (`SetupOutput`), then pushes every change and batch of that location; the open reply
//! carries the first two, the relay forwards the rest as `setup_changed` and `setup_output`. A
//! lost daemon (or a socket too slow to read) ends the relay with one `setup_reset`; the client
//! opens the run again.

use std::path::{Path, PathBuf};

use micold_core::platform::client_api::messages::{
    ServerBody, ServerMessage, SetupRunState, SetupRunView,
};
use micold_core::platform::protocol::messages::DaemonMsg;
use micold_core::platform::protocol::routing::MissingReason;
use micold_core::sessions::session::SessionLocation;
use micold_core::workspaces::setup::{SetupRunSummary, SetupState};
use tokio::sync::mpsc;
use tokio::sync::mpsc::error::SendTimeoutError;
use tokio::task::JoinHandle;

use crate::fleet::list::Conversation;

/// How long a relay waits for room on its socket before it gives up (as the transcript's).
const SEND_PATIENCE: std::time::Duration = std::time::Duration::from_secs(10);

/// A socket's followed setup run: its relay runs until this is dropped.
#[derive(Debug)]
pub struct SetupHandle(JoinHandle<()>);

impl Drop for SetupHandle {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// A location id's worktree: after the project's id and `#`, the worktree's directory, none for the
/// project folder. `None` when `location` is not of `project`.
pub fn location_of(project: &str, location: &str) -> Option<SessionLocation> {
    let dir = location.strip_prefix(project)?.strip_prefix('#')?;
    Some(if dir.is_empty() {
        SessionLocation::Default
    } else {
        SessionLocation::Worktree(dir.to_owned())
    })
}

/// The run as the client sees it.
pub fn view(summary: &SetupRunSummary) -> SetupRunView {
    let run = &summary.run;
    SetupRunView {
        id: run.id().0,
        command: run.command().as_str().to_owned(),
        state: match run.state() {
            SetupState::Running => SetupRunState::Running,
            SetupState::Succeeded => SetupRunState::Succeeded,
            SetupState::Failed(_) => SetupRunState::Failed,
            SetupState::Stopped => SetupRunState::Stopped,
            SetupState::Interrupted => SetupRunState::Interrupted,
        },
        reason: run.state().reason_line(),
        started_at: run.started_at(),
        ended_at: run.ended_at(),
        output_lines: summary.output_lines,
    }
}

/// What a watch answered first: the run and the output it keeps.
pub struct Opening {
    /// The latest run, none without a record.
    pub run: Option<SetupRunView>,
    /// The index of `lines[0]`.
    pub first_line: u64,
    /// The lines kept.
    pub lines: Vec<String>,
    /// How many of the earliest lines the daemon no longer keeps.
    pub dropped: u64,
}

/// Read a watch's first answer on `conversation`: the state, and the backlog up to the index the
/// state names (the daemon takes both under one lock).
pub(crate) async fn opening(
    conversation: &mut Conversation,
    project: &Path,
    location: &SessionLocation,
) -> Result<Opening, MissingReason> {
    let summary = loop {
        match conversation.recv().await? {
            DaemonMsg::SetupChanged {
                project: p,
                location: l,
                run,
            } if p == project && l == *location => break run,
            _ => {}
        }
    };
    let Some(summary) = summary else {
        return Ok(Opening {
            run: None,
            first_line: 0,
            lines: Vec::new(),
            dropped: 0,
        });
    };
    let mut opening = Opening {
        run: Some(view(&summary)),
        first_line: 0,
        lines: Vec::new(),
        dropped: 0,
    };
    let mut first = true;
    loop {
        let DaemonMsg::SetupOutput {
            project: p,
            location: l,
            first_line,
            lines,
            dropped,
            ..
        } = conversation.recv().await?
        else {
            continue;
        };
        if p != project || l != *location {
            continue;
        }
        if first {
            opening.first_line = first_line;
            opening.dropped = dropped;
            first = false;
        }
        opening.lines.extend(lines);
        if opening.first_line + opening.lines.len() as u64 >= summary.output_lines {
            return Ok(opening);
        }
    }
}

/// The relay of one followed location.
pub(crate) struct Relay {
    /// The conversation the watch was sent on, its first answer read.
    pub conversation: Conversation,
    /// The project's path on the daemon.
    pub project: PathBuf,
    /// The location on the daemon.
    pub location: SessionLocation,
    /// The location's id, as the client names it.
    pub name: String,
    /// The socket's unsolicited messages.
    pub sink: mpsc::Sender<ServerMessage>,
}

impl Relay {
    /// Relay until the handle drops or the daemon is lost.
    pub(crate) fn spawn(self) -> SetupHandle {
        SetupHandle(tokio::spawn(self.run()))
    }

    async fn run(mut self) {
        loop {
            let body = match self.conversation.recv().await {
                Ok(DaemonMsg::SetupChanged {
                    project,
                    location,
                    run,
                }) if project == self.project && location == self.location => {
                    ServerBody::SetupChanged {
                        location: self.name.clone(),
                        run: run.as_ref().map(view),
                    }
                }
                Ok(DaemonMsg::SetupOutput {
                    project,
                    location,
                    run,
                    first_line,
                    lines,
                    dropped,
                }) if project == self.project && location == self.location => {
                    ServerBody::SetupOutput {
                        location: self.name.clone(),
                        run: run.0,
                        first_line,
                        lines,
                        dropped,
                    }
                }
                Ok(_) => continue,
                Err(_) => break,
            };
            let message = ServerMessage { id: None, body };
            match self.sink.send_timeout(message, SEND_PATIENCE).await {
                Ok(()) => {}
                Err(SendTimeoutError::Timeout(_)) => break,
                Err(SendTimeoutError::Closed(_)) => return,
            }
        }
        let reset = ServerMessage {
            id: None,
            body: ServerBody::SetupReset {
                location: self.name,
            },
        };
        let _ = self.sink.send(reset).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use micold_core::workspaces::setup::{Failure, RunId, SetupCommand, SetupRun};

    #[test]
    fn a_location_id_names_the_worktree_after_the_hash() {
        assert_eq!(
            location_of("d:p", "d:p#feat-x"),
            Some(SessionLocation::Worktree("feat-x".into()))
        );
        assert_eq!(location_of("d:p", "d:p#"), Some(SessionLocation::Default));
        assert_eq!(location_of("d:p", "d:q#x"), None, "another project's");
        assert_eq!(location_of("d:p", "d:p"), None, "no hash");
    }

    #[test]
    fn a_run_is_viewed_with_its_state_and_reason() {
        let command = SetupCommand::parse("mise install").expect("a command");
        let running = SetupRun::start(RunId(4), command, 100);
        let view_running = view(&SetupRunSummary {
            run: running.clone(),
            output_lines: 2,
        });
        assert_eq!(view_running.state, SetupRunState::Running);
        assert_eq!(view_running.reason, None);
        assert_eq!(view_running.ended_at, None);
        let failed = running
            .finish(SetupState::Failed(Failure::Exit(3)), 107)
            .expect("ends");
        let view_failed = view(&SetupRunSummary {
            run: failed,
            output_lines: 5,
        });
        assert_eq!(view_failed.state, SetupRunState::Failed);
        assert_eq!(view_failed.reason.as_deref(), Some("Exited with status 3."));
        assert_eq!(view_failed.ended_at, Some(107));
        assert_eq!((view_failed.id, view_failed.output_lines), (4, 5));
        assert_eq!(view_failed.command, "mise install");
    }
}
