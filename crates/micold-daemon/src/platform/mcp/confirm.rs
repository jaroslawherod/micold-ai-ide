//! Confirmations of agents' destructive requests (feature 034, FR-014; feature 2349).
//!
//! A destructive request an agent makes waits here for the user: every connected window is shown
//! the prompt and the first answer decides. When the first call's 60 s pass unanswered, the call
//! returns `pending` with the request's id and the prompt stays answerable for a retained period
//! of 10 minutes; the agent repeats the call with that id (a *follow-up*) to get the answer, and an
//! allow is used by that follow-up only (specs/2349-mcp-late-confirmation/data-model.md).
//!
//! [`Registry`] is the bookkeeping alone. It lives inside the daemon state's lock beside the
//! connected clients, so "is any window connected?", opening a prompt and broadcasting it, and a new
//! window's registration with its replay of the live prompts are each one atomic step: a window
//! can neither miss a prompt nor be shown one twice. Every transition runs under that lock, and one
//! from a phase the request already left is a no-op: the first transition wins.
//! `DaemonState::confirm` and `DaemonState::follow_up` are the waiting halves.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Weak;
use std::time::Duration;

use micold_core::platform::mcp::errors::{ErrorCategory, OpError};
use micold_core::platform::mcp::tools::Operation;
use micold_core::platform::protocol::messages::{
    ConfirmOperation, DaemonMsg, IssueDraft, LossSummary,
};
use micold_core::sessions::session::SessionId;
use micold_core::sessions::structured::TurnId;
use micold_core::workspaces::worktree_parent::AdoptionIds;
use sha2::{Digest, Sha256};
use tokio::sync::oneshot;
use tokio::time::Instant;

use crate::sessions::supervisor::PtySession;

/// How long a prompt waits for an answer before the request fails "needs confirmation" (FR-014),
/// and the longest a follow-up waits (FR-007).
pub const CONFIRM_TIMEOUT: Duration = Duration::from_secs(60);

/// How long a prompt stays answerable after its first [`CONFIRM_TIMEOUT`] (FR-002).
pub const RETAIN_PERIOD: Duration = Duration::from_secs(600);

/// The `conflict` a follow-up gets when its target is no longer the one the prompt was about
/// (FR-018).
pub const TARGET_CHANGED: &str =
    "the target changed since the prompt; make the call again without confirmation_id to ask again";

/// The `conflict` a `delete_worktree` follow-up gets when the worktree's loss changed (FR-017).
pub const WORKTREE_CHANGED: &str = "the worktree changed since the prompt (uncommitted files or \
     unpushed commits differ); make the call again without confirmation_id to ask again";

/// What a confirmation is about: the target the operation would change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfirmTarget {
    /// A worktree of the request's project, by directory name.
    Worktree { dir_name: String },
    /// A session.
    Session(SessionId),
    /// A GitHub issue to file (#2816).
    Issue {
        repository: String,
        title: String,
        body: String,
    },
    /// A comment on a GitHub issue (#2816).
    IssueComment {
        repository: String,
        number: u64,
        title: String,
        body: String,
    },
}

impl From<IssueDraft> for ConfirmTarget {
    fn from(draft: IssueDraft) -> Self {
        let IssueDraft {
            repository,
            number,
            title,
            body,
        } = draft;
        match number {
            None => Self::Issue {
                repository,
                title,
                body,
            },
            Some(number) => Self::IssueComment {
                repository,
                number,
                title,
                body,
            },
        }
    }
}

impl ConfirmTarget {
    /// What is written to GitHub, for a prompt about an issue.
    fn issue(&self) -> Option<IssueDraft> {
        let (repository, number, title, body) = match self {
            Self::Worktree { .. } | Self::Session(_) => return None,
            Self::Issue {
                repository,
                title,
                body,
            } => (repository, None, title, body),
            Self::IssueComment {
                repository,
                number,
                title,
                body,
            } => (repository, Some(*number), title, body),
        };
        Some(IssueDraft {
            repository: repository.clone(),
            number,
            title: title.clone(),
            body: body.clone(),
        })
    }
}

/// One request for the user's confirmation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfirmRequest {
    /// The project both the caller and the target belong to.
    pub project: PathBuf,
    /// The calling session.
    pub caller: SessionId,
    /// Its display label, named in the prompt.
    pub caller_label: String,
    /// What the agent asks to do.
    pub operation: ConfirmOperation,
    /// What it would change.
    pub target: ConfirmTarget,
    /// The target's display name, named in the prompt.
    pub target_label: String,
    /// What the delete would lose; `Some` for a worktree delete only.
    pub loss: Option<LossSummary>,
    /// The caller is one of the sessions the operation ends.
    pub self_targeted: bool,
}

/// The tool and its parsed arguments, hashed: a follow-up must repeat both (FR-011, research R4).
/// The encoding holds the full input text, so two texts of equal length differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CallKey([u8; 32]);

impl CallKey {
    /// The key of a call to `tool` with `operation`.
    pub fn of(tool: &str, operation: &Operation) -> Self {
        // `NonEmptyText`'s `Debug` hides the text; every other field's `Debug` shows its value.
        let encoded = match operation {
            Operation::SendSessionInput { session, text } => {
                format!("SendSessionInput\0{}\0{}", session.0, text.as_str())
            }
            Operation::SendParentInput { text } => format!("SendParentInput\0{}", text.as_str()),
            other => format!("{other:?}"),
        };
        let mut hash = Sha256::new();
        hash.update(tool.as_bytes());
        hash.update([0]);
        hash.update(encoded.as_bytes());
        Self(hash.finalize().into())
    }
}

/// What an allow is bound to beyond the arguments, read when the prompt opens (FR-017, FR-018).
#[derive(Debug, Clone)]
pub enum Binding {
    /// The target's primary terminal process: a restart is another process.
    Process(Weak<PtySession>),
    /// The target structured session's open turn.
    Turn((u64, TurnId)),
    /// What the worktree delete would lose, as the prompt listed it.
    Loss(LossSummary),
    /// The worktree and the parent of an adoption, by identity: a name deleted and recreated is
    /// another worktree (spec 1857 FR-018).
    Adoption(AdoptionIds),
    /// Nothing beyond the target.
    None,
}

impl Binding {
    /// Whether `now`, read at a follow-up, is still what the prompt was about.
    pub fn holds(&self, now: &Binding) -> bool {
        match (self, now) {
            (Self::Process(asked), Self::Process(now)) => Weak::ptr_eq(asked, now),
            (Self::Turn(asked), Self::Turn(now)) => asked == now,
            (Self::Loss(asked), Self::Loss(now)) => same_loss(asked, now),
            (Self::Adoption(asked), Self::Adoption(now)) => asked == now,
            (Self::None, Self::None) => true,
            _ => false,
        }
    }

    /// The `conflict` a follow-up gets when the binding or the target no longer holds.
    pub fn changed(&self) -> OpError {
        let message = match self {
            Self::Loss(_) => WORKTREE_CHANGED,
            _ => TARGET_CHANGED,
        };
        OpError::new(ErrorCategory::Conflict, message)
    }
}

/// Two loss summaries describe the same worktree state. `unreadable` differs only against a
/// readable side: two unreadable reads compare their (possibly incomplete) lists.
fn same_loss(asked: &LossSummary, now: &LossSummary) -> bool {
    asked.unreadable == now.unreadable
        && asked.files == now.files
        && asked.files_more == now.files_more
        && asked.commits == now.commits
        && asked.commits_more == now.commits_more
}

/// How a confirmation, or one wait for it, ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmOutcome {
    /// The user allowed it: perform the operation.
    Allowed,
    /// The user declined request `id`.
    Declined(u64),
    /// No answer within this wait; the user can still answer request `id` (FR-001, FR-007).
    Pending(u64),
    /// Request `id` expired unanswered, or its allow was already used (FR-012).
    Expired(u64),
    /// No window was connected to ask.
    NoWindow,
    /// The target or the calling session went away while request `id` was live.
    TargetGone(u64),
    /// The agent's connection closed while the prompt was pending; nothing is performed and no
    /// reply is sent.
    Abandoned,
}

impl ConfirmOutcome {
    /// `Ok` to perform the operation, or the failure the tool call answers with (FR-013).
    pub fn into_result(self) -> Result<(), OpError> {
        let (category, message) = match self {
            Self::Allowed => return Ok(()),
            Self::Pending(id) => return Err(OpError::pending(id)),
            Self::Expired(id) => return Err(OpError::expired(id)),
            Self::Declined(id) => return Err(OpError::declined(id)),
            Self::NoWindow => return Err(OpError::no_window()),
            Self::TargetGone(id) => return Err(OpError::target_gone(id)),
            Self::Abandoned => (
                ErrorCategory::ServiceError,
                "the request was abandoned before it was confirmed",
            ),
        };
        Err(OpError::new(category, message))
    }
}

type Waiter = oneshot::Sender<ConfirmOutcome>;

/// Where a live request is (data-model.md *Phase*).
#[derive(Debug)]
enum Phase {
    /// The first call waits until `deadline`.
    Waiting { deadline: Instant, waiter: Waiter },
    /// The first call returned `pending`; answerable until `until`, a follow-up may wait.
    Retained {
        until: Instant,
        waiter: Option<Waiter>,
    },
    /// Allowed with no call waiting; the next follow-up uses it. Not shown to windows.
    Allowed { until: Instant },
}

#[derive(Debug)]
struct Live {
    request: ConfirmRequest,
    key: CallKey,
    phase: Phase,
    binding: Binding,
}

/// How an ended request answers a later follow-up with its id (FR-012).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EndedOutcome {
    Expired,
    Declined,
    TargetGone,
}

#[derive(Debug)]
struct Ended {
    caller: SessionId,
    key: CallKey,
    outcome: EndedOutcome,
}

/// A prompt just opened: what to broadcast, and what the requester waits on.
pub struct Opened {
    pub id: u64,
    pub prompt: DaemonMsg,
    pub deadline: Instant,
    pub answer: oneshot::Receiver<ConfirmOutcome>,
    /// Withdrawals to broadcast: the prompts of the same call's earlier, timed-out attempts.
    pub withdrawn: Vec<DaemonMsg>,
}

/// A follow-up whose id [`Registry::claim`] accepted: its call's checks run, then it asks
/// [`Registry::follow`] for the answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FollowUp {
    id: u64,
}

impl FollowUp {
    /// The request id the follow-up repeats.
    pub fn id(self) -> u64 {
        self.id
    }
}

/// What a follow-up that reached the confirmation step gets.
#[derive(Debug)]
pub enum Follow {
    /// The request was allowed: it is now used. Re-check the target and binding, then perform.
    Use {
        target: ConfirmTarget,
        binding: Binding,
    },
    /// Unanswered: wait on `answer` until `until` at the latest, then re-check as for `Use`.
    Wait {
        answer: oneshot::Receiver<ConfirmOutcome>,
        until: Instant,
        target: ConfirmTarget,
        binding: Binding,
    },
    /// It ended, or its first call still waits: answer with this.
    Answer(ConfirmOutcome),
}

/// The live prompts by id, and every request that ended this run. Ids are never reused, across
/// daemon restarts too: they are seeded from the wall clock (research R2, FR-011).
pub struct Registry {
    next_id: u64,
    live: BTreeMap<u64, Live>,
    ended: HashMap<u64, Ended>,
}

impl Default for Registry {
    fn default() -> Self {
        let millis = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_millis());
        Self {
            next_id: u64::try_from(millis * 1_000).unwrap_or(0),
            live: BTreeMap::new(),
            ended: HashMap::new(),
        }
    }
}

impl Registry {
    /// Open a prompt for the call `key` making `request` at `now`, its allow bound to `binding`.
    pub fn open(
        &mut self,
        request: ConfirmRequest,
        key: CallKey,
        binding: Binding,
        now: Instant,
    ) -> Opened {
        // The same agent repeating the same call without its id (#2522) would leave the timed-out
        // attempt's dialog on screen ahead of this one, and the first Confirm would answer that
        // stale prompt, not the call that waits. A retained prompt nobody follows up on is ended
        // as expired; one a follow-up waits on, or an allow kept for one, stays.
        let stale: Vec<u64> = self
            .live
            .iter()
            .filter(|(_, live)| {
                live.request.caller == request.caller
                    && live.key == key
                    && matches!(&live.phase, Phase::Retained { waiter, .. }
                        if waiter.as_ref().is_none_or(oneshot::Sender::is_closed))
            })
            .map(|(id, _)| *id)
            .collect();
        let withdrawn = stale
            .into_iter()
            .map(|id| {
                self.end_with(id, EndedOutcome::Expired, ConfirmOutcome::Expired(id));
                DaemonMsg::ConfirmationWithdrawn { id }
            })
            .collect();
        self.next_id += 1;
        let id = self.next_id;
        let deadline = now + CONFIRM_TIMEOUT;
        let (tx, rx) = oneshot::channel();
        let prompt = prompt(id, &request, deadline, false, now);
        self.live.insert(
            id,
            Live {
                request,
                key,
                phase: Phase::Waiting {
                    deadline,
                    waiter: tx,
                },
                binding,
            },
        );
        Opened {
            id,
            prompt,
            deadline,
            answer: rx,
            withdrawn,
        }
    }

    /// The first call's 60 s passed unanswered: keep prompt `id` answerable for
    /// [`RETAIN_PERIOD`]. Returns the re-announcement to broadcast and when it expires; `None`
    /// when the request already left `Waiting` (an answer at the same instant wins).
    pub fn retain(&mut self, id: u64, now: Instant) -> Option<(DaemonMsg, Instant)> {
        let live = self.live.get_mut(&id)?;
        let Phase::Waiting { deadline, .. } = &live.phase else {
            return None;
        };
        let until = *deadline + RETAIN_PERIOD;
        live.phase = Phase::Retained {
            until,
            waiter: None,
        };
        Some((prompt(id, &live.request, until, true, now), until))
    }

    /// A window's answer to prompt `id`. Returns the withdrawal to broadcast; `None` when the
    /// prompt is not shown (unknown, ended, or already allowed): the first answer wins.
    pub fn answer(&mut self, id: u64, allow: bool) -> Option<DaemonMsg> {
        let live = self.live.get_mut(&id)?;
        // An allow nobody waits for is kept for the next follow-up (FR-008: it changes nothing
        // by itself); every other answer ends the request and goes to the call that waits.
        let keep_until = match &live.phase {
            Phase::Allowed { .. } => return None,
            Phase::Retained { until, waiter }
                if allow && waiter.as_ref().is_none_or(oneshot::Sender::is_closed) =>
            {
                Some(*until)
            }
            _ => None,
        };
        if let Some(until) = keep_until {
            live.phase = Phase::Allowed { until };
        } else if allow {
            // The waiting call performs the operation: the allow is used.
            self.end_with(id, EndedOutcome::Expired, ConfirmOutcome::Allowed);
        } else {
            self.end_with(id, EndedOutcome::Declined, ConfirmOutcome::Declined(id));
        }
        Some(DaemonMsg::ConfirmationWithdrawn { id })
    }

    /// The retained period of request `id` ended at `now`: it expires, and a follow-up waiting
    /// on it is told so. Returns the withdrawal to broadcast when the prompt was shown. A no-op
    /// before its `until`, or when the request already ended.
    pub fn expire(&mut self, id: u64, now: Instant) -> Option<DaemonMsg> {
        let shown = match &self.live.get(&id)?.phase {
            Phase::Retained { until, .. } if *until <= now => true,
            Phase::Allowed { until } if *until <= now => false,
            _ => return None,
        };
        self.end_with(id, EndedOutcome::Expired, ConfirmOutcome::Expired(id));
        shown.then_some(DaemonMsg::ConfirmationWithdrawn { id })
    }

    /// The first call's connection closed while it waited: the request is withdrawn and changes
    /// nothing. A no-op once the request left `Waiting`: a retained prompt stays.
    pub fn abandon(&mut self, id: u64) -> Option<DaemonMsg> {
        if !matches!(self.live.get(&id)?.phase, Phase::Waiting { .. }) {
            return None;
        }
        self.end(id, EndedOutcome::Expired);
        Some(DaemonMsg::ConfirmationWithdrawn { id })
    }

    /// Check a follow-up's id against `caller` and its call `key` (FR-011, FR-012). Unknown ids,
    /// another caller's and another call's all fail with the same `invalid_input`.
    pub fn claim(&self, id: u64, caller: SessionId, key: &CallKey) -> Result<FollowUp, OpError> {
        let unknown =
            || OpError::invalid_input(format!("no confirmation request {id} for this call"));
        if let Some(live) = self.live.get(&id) {
            if live.request.caller != caller || live.key != *key {
                return Err(unknown());
            }
            return Ok(FollowUp { id });
        }
        let ended = self.ended.get(&id).ok_or_else(unknown)?;
        if ended.caller != caller || ended.key != *key {
            return Err(unknown());
        }
        Err(ended_outcome(id, ended.outcome)
            .into_result()
            .expect_err("an ended request is never allowed"))
    }

    /// Whether the last prompt for `caller`'s call `key` that ended was declined.
    pub fn declined_last(&self, caller: SessionId, key: &CallKey) -> bool {
        let of_call = |e: &&Ended| e.caller == caller && e.key == *key;
        let ended = self.ended.iter().map(|(id, ended)| (*id, ended));
        let last = ended.filter(|(_, e)| of_call(e)).max_by_key(|(id, _)| *id);
        last.is_some_and(|(_, e)| e.outcome == EndedOutcome::Declined)
    }

    /// The follow-up `follow_up` reached the confirmation step at `now`.
    pub fn follow(&mut self, follow_up: FollowUp, now: Instant) -> Follow {
        let id = follow_up.id;
        let Some(live) = self.live.get_mut(&id) else {
            return Follow::Answer(self.ended_or_expired(id));
        };
        let target = live.request.target.clone();
        let binding = live.binding.clone();
        match &mut live.phase {
            Phase::Waiting { .. } => Follow::Answer(ConfirmOutcome::Pending(id)),
            Phase::Retained { until, waiter } => {
                let (tx, rx) = oneshot::channel();
                if let Some(earlier) = waiter.replace(tx) {
                    let _ = earlier.send(ConfirmOutcome::Pending(id));
                }
                Follow::Wait {
                    answer: rx,
                    until: *until,
                    target,
                    binding,
                }
            }
            Phase::Allowed { until } => {
                let expired = *until <= now;
                self.end(id, EndedOutcome::Expired);
                if expired {
                    Follow::Answer(ConfirmOutcome::Expired(id))
                } else {
                    Follow::Use { target, binding }
                }
            }
        }
    }

    /// A follow-up's wait on request `id` ended at `now` without an answer: it expires when its
    /// retained period is over, else the waiter is detached and the follow-up answers `pending`.
    /// The caller closes its receiver first, so only its own (closed) waiter is dropped, never one
    /// a later follow-up installed meanwhile. Returns that answer and, when it expired, the
    /// withdrawal to broadcast.
    pub fn detach(&mut self, id: u64, now: Instant) -> (ConfirmOutcome, Option<DaemonMsg>) {
        if let Some(withdrawn) = self.expire(id, now) {
            return (ConfirmOutcome::Expired(id), Some(withdrawn));
        }
        match self.live.get_mut(&id).map(|live| &mut live.phase) {
            Some(Phase::Retained { waiter, .. }) => {
                if waiter.as_ref().is_some_and(oneshot::Sender::is_closed) {
                    *waiter = None;
                }
                (ConfirmOutcome::Pending(id), None)
            }
            Some(_) => (ConfirmOutcome::Pending(id), None),
            None => (self.ended_or_expired(id), None),
        }
    }

    /// A follow-up's re-run policy no longer asks: the request ends as used, and its prompt is
    /// withdrawn when it was shown.
    pub fn spend(&mut self, id: u64) -> Option<DaemonMsg> {
        let shown = !matches!(self.live.get(&id)?.phase, Phase::Allowed { .. });
        self.end_with(id, EndedOutcome::Expired, ConfirmOutcome::Expired(id));
        shown.then_some(DaemonMsg::ConfirmationWithdrawn { id })
    }

    /// End every live request that `session` is the caller or the target of as
    /// [`ConfirmOutcome::TargetGone`], returning the withdrawals to broadcast.
    pub fn session_gone(&mut self, session: SessionId) -> Vec<DaemonMsg> {
        self.gone_where(|r| r.caller == session || r.target == ConfirmTarget::Session(session))
    }

    /// End every live request `session` asked for as [`ConfirmOutcome::TargetGone`]: the caller
    /// was stopped. Requests that only target it stay.
    pub fn caller_stopped(&mut self, session: SessionId) -> Vec<DaemonMsg> {
        self.gone_where(|r| r.caller == session)
    }

    /// End every live request whose target is `project`'s worktree `dir_name` as
    /// [`ConfirmOutcome::TargetGone`], returning the withdrawals to broadcast.
    pub fn worktree_gone(&mut self, project: &std::path::Path, dir_name: &str) -> Vec<DaemonMsg> {
        self.gone_where(|r| {
            r.project == project
                && matches!(&r.target, ConfirmTarget::Worktree { dir_name: d } if d == dir_name)
        })
    }

    fn gone_where(&mut self, matches: impl Fn(&ConfirmRequest) -> bool) -> Vec<DaemonMsg> {
        let ids: Vec<(u64, bool)> = self
            .live
            .iter()
            .filter(|(_, live)| matches(&live.request))
            .map(|(id, live)| (*id, !matches!(live.phase, Phase::Allowed { .. })))
            .collect();
        ids.into_iter()
            .filter_map(|(id, shown)| {
                self.end_with(id, EndedOutcome::TargetGone, ConfirmOutcome::TargetGone(id));
                shown.then_some(DaemonMsg::ConfirmationWithdrawn { id })
            })
            .collect()
    }

    /// One prompt per live, shown request, in the order they were opened, with the time its phase
    /// has left at `now` — for a window that has just connected.
    pub fn replay(&self, now: Instant) -> Vec<DaemonMsg> {
        self.live
            .iter()
            .filter_map(|(id, live)| match &live.phase {
                Phase::Waiting { deadline, .. } => {
                    Some(prompt(*id, &live.request, *deadline, false, now))
                }
                Phase::Retained { until, .. } => {
                    Some(prompt(*id, &live.request, *until, true, now))
                }
                Phase::Allowed { .. } => None,
            })
            .collect()
    }

    /// Move live request `id` to `ended` with `outcome`, dropping any waiter unanswered.
    fn end(&mut self, id: u64, outcome: EndedOutcome) -> Option<Live> {
        let live = self.live.remove(&id)?;
        self.ended.insert(
            id,
            Ended {
                caller: live.request.caller,
                key: live.key,
                outcome,
            },
        );
        Some(live)
    }

    /// [`Self::end`], telling a waiting call `answer`.
    fn end_with(&mut self, id: u64, outcome: EndedOutcome, answer: ConfirmOutcome) {
        let Some(live) = self.end(id, outcome) else {
            return;
        };
        let waiter = match live.phase {
            Phase::Waiting { waiter, .. } => Some(waiter),
            Phase::Retained { waiter, .. } => waiter,
            Phase::Allowed { .. } => None,
        };
        if let Some(waiter) = waiter {
            let _ = waiter.send(answer);
        }
    }

    fn ended_or_expired(&self, id: u64) -> ConfirmOutcome {
        self.ended
            .get(&id)
            .map_or(ConfirmOutcome::Expired(id), |ended| {
                ended_outcome(id, ended.outcome)
            })
    }
}

fn ended_outcome(id: u64, outcome: EndedOutcome) -> ConfirmOutcome {
    match outcome {
        EndedOutcome::Expired => ConfirmOutcome::Expired(id),
        EndedOutcome::Declined => ConfirmOutcome::Declined(id),
        EndedOutcome::TargetGone => ConfirmOutcome::TargetGone(id),
    }
}

/// The prompt every window shows; `retained` once the agent's call has stopped waiting (#2349).
fn prompt(
    id: u64,
    request: &ConfirmRequest,
    until: Instant,
    retained: bool,
    now: Instant,
) -> DaemonMsg {
    let left = until.saturating_duration_since(now);
    DaemonMsg::ConfirmationRequested {
        id,
        project: request.project.clone(),
        caller: request.caller,
        caller_label: request.caller_label.clone(),
        operation: request.operation.clone(),
        target_label: request.target_label.clone(),
        expires_in_ms: u32::try_from(left.as_millis()).unwrap_or(u32::MAX),
        loss: request.loss.clone(),
        self_targeted: request.self_targeted,
        target_daemon: None,
        retained,
        issue: request.target.issue(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use micold_core::platform::mcp::tools::{NonEmptyText, SessionRef};

    fn sid(n: u128) -> SessionId {
        SessionId::from_uuid(uuid::Uuid::from_u128(n))
    }

    fn request(caller: SessionId) -> ConfirmRequest {
        ConfirmRequest {
            project: PathBuf::from("/p"),
            caller,
            caller_label: "caller".into(),
            operation: ConfirmOperation::StopSession,
            target: ConfirmTarget::Session(sid(9)),
            target_label: "target".into(),
            loss: None,
            self_targeted: false,
        }
    }

    fn key(n: u128) -> CallKey {
        CallKey::of(
            "stop_session",
            &Operation::StopSession {
                session: Some(SessionRef(uuid::Uuid::from_u128(n))),
            },
        )
    }

    /// A registry with one prompt, retained at its 60 s deadline.
    fn retained(t0: Instant) -> (Registry, u64, Instant) {
        let mut registry = Registry::default();
        let opened = registry.open(request(sid(1)), key(9), Binding::None, t0);
        let (_, until) = registry.retain(opened.id, opened.deadline).unwrap();
        (registry, opened.id, until)
    }

    fn expires_in(msg: &DaemonMsg) -> u32 {
        match msg {
            DaemonMsg::ConfirmationRequested { expires_in_ms, .. } => *expires_in_ms,
            other => panic!("not a prompt: {other:?}"),
        }
    }

    fn category(result: Result<FollowUp, OpError>) -> ErrorCategory {
        result.unwrap_err().category
    }

    #[test]
    fn ids_are_seeded_from_the_wall_clock_and_never_repeat_across_registries() {
        let before = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis();
        let mut first = Registry::default();
        let t0 = Instant::now();
        let a = first.open(request(sid(1)), key(9), Binding::None, t0).id;
        let b = first.open(request(sid(1)), key(9), Binding::None, t0).id;
        assert_eq!(b, a + 1, "ids increase by one per prompt");
        assert!(u128::from(a) > before * 1_000, "seeded from ms × 1 000");
        assert!(a < 1 << 53, "an id stays exact in a JSON number");
        std::thread::sleep(Duration::from_millis(2));
        let mut later = Registry::default();
        let c = later.open(request(sid(1)), key(9), Binding::None, t0).id;
        assert!(c > b, "a later registry starts above every earlier id");
    }

    #[test]
    fn the_deadline_retains_the_prompt_for_ten_minutes() {
        let t0 = Instant::now();
        let mut registry = Registry::default();
        let opened = registry.open(request(sid(1)), key(9), Binding::None, t0);
        let (prompt, until) = registry.retain(opened.id, opened.deadline).unwrap();
        assert_eq!(until, t0 + CONFIRM_TIMEOUT + RETAIN_PERIOD);
        assert_eq!(expires_in(&prompt), 600_000);
        assert!(registry.retain(opened.id, opened.deadline).is_none());
        let replay = registry.replay(opened.deadline + Duration::from_secs(60));
        assert_eq!(replay.len(), 1);
        assert_eq!(
            expires_in(&replay[0]),
            540_000,
            "the time left of the retained period"
        );
    }

    #[test]
    fn a_retained_allow_with_no_waiter_waits_for_the_follow_up_and_is_withdrawn() {
        let t0 = Instant::now();
        let (mut registry, id, until) = retained(t0);
        assert!(registry.answer(id, true).is_some());
        assert!(
            registry.replay(t0).is_empty(),
            "an allowed prompt is not shown"
        );
        assert!(
            registry.answer(id, false).is_none(),
            "the first answer wins"
        );
        let follow_up = registry.claim(id, sid(1), &key(9)).unwrap();
        assert!(matches!(
            registry.follow(follow_up, until - Duration::from_secs(1)),
            Follow::Use { .. }
        ));
        assert_eq!(
            registry.claim(id, sid(1), &key(9)).unwrap_err().message,
            OpError::expired(id).message,
            "the allow is used once"
        );
    }

    #[tokio::test]
    async fn a_retained_allow_goes_to_the_waiting_follow_up_and_ends_the_request() {
        let t0 = Instant::now();
        let (mut registry, id, _) = retained(t0);
        let follow_up = registry.claim(id, sid(1), &key(9)).unwrap();
        let Follow::Wait { answer, .. } = registry.follow(follow_up, t0) else {
            panic!("an unanswered request waits");
        };
        assert!(registry.answer(id, true).is_some());
        assert_eq!(answer.await.unwrap(), ConfirmOutcome::Allowed);
        assert_eq!(
            category(registry.claim(id, sid(1), &key(9))),
            ErrorCategory::NeedsConfirmation
        );
    }

    #[tokio::test]
    async fn a_second_follow_up_replaces_the_first_which_gets_pending() {
        let t0 = Instant::now();
        let (mut registry, id, _) = retained(t0);
        let follow_up = registry.claim(id, sid(1), &key(9)).unwrap();
        let Follow::Wait { answer: first, .. } = registry.follow(follow_up, t0) else {
            panic!("waits");
        };
        let Follow::Wait { answer: second, .. } = registry.follow(follow_up, t0) else {
            panic!("waits");
        };
        assert_eq!(first.await.unwrap(), ConfirmOutcome::Pending(id));
        registry.answer(id, false);
        assert_eq!(second.await.unwrap(), ConfirmOutcome::Declined(id));
    }

    #[tokio::test]
    async fn retained_and_allowed_requests_expire_at_until_and_not_before() {
        let t0 = Instant::now();
        let (mut registry, id, until) = retained(t0);
        let follow_up = registry.claim(id, sid(1), &key(9)).unwrap();
        let Follow::Wait { answer, .. } = registry.follow(follow_up, t0) else {
            panic!("waits");
        };
        assert!(registry
            .expire(id, until - Duration::from_millis(1))
            .is_none());
        assert!(registry.expire(id, until).is_some(), "withdrawn at until");
        assert_eq!(answer.await.unwrap(), ConfirmOutcome::Expired(id));
        assert!(
            registry.expire(id, until).is_none(),
            "first transition wins"
        );

        let (mut registry, id, until) = retained(t0);
        registry.answer(id, true);
        assert!(
            registry.expire(id, until).is_none(),
            "an allowed prompt is not shown, so nothing is withdrawn"
        );
        assert_eq!(
            registry.claim(id, sid(1), &key(9)).unwrap_err().message,
            OpError::expired(id).message
        );
    }

    #[test]
    fn a_follow_up_on_an_allowed_request_is_too_late_exactly_at_until() {
        let t0 = Instant::now();
        let (mut registry, id, until) = retained(t0);
        registry.answer(id, true);
        let early = registry.claim(id, sid(1), &key(9)).unwrap();
        assert!(matches!(
            registry.follow(early, until - Duration::from_millis(1)),
            Follow::Use { .. }
        ));

        let (mut registry, id, until) = retained(t0);
        registry.answer(id, true);
        let late = registry.claim(id, sid(1), &key(9)).unwrap();
        assert!(
            matches!(registry.follow(late, until), Follow::Answer(ConfirmOutcome::Expired(e)) if e == id)
        );
    }

    #[test]
    fn claim_tells_nothing_about_unknown_ids_other_callers_or_other_calls() {
        let t0 = Instant::now();
        let (registry, id, _) = retained(t0);
        let unknown = registry.claim(id + 1, sid(1), &key(9)).unwrap_err();
        let other_caller = registry.claim(id, sid(2), &key(9)).unwrap_err();
        let other_call = registry.claim(id, sid(1), &key(8)).unwrap_err();
        assert_eq!(unknown.category, ErrorCategory::InvalidInput);
        assert_eq!(
            unknown.message,
            format!("no confirmation request {} for this call", id + 1)
        );
        assert_eq!(other_caller.category, ErrorCategory::InvalidInput);
        assert_eq!(
            other_caller.message,
            format!("no confirmation request {id} for this call")
        );
        assert_eq!(other_call.message, other_caller.message);
        assert!(registry.claim(id, sid(1), &key(9)).is_ok());
    }

    #[test]
    fn an_id_from_an_earlier_registry_is_unknown() {
        let t0 = Instant::now();
        let (_, id, _) = retained(t0);
        std::thread::sleep(Duration::from_millis(2));
        let restarted = Registry::default();
        assert_eq!(
            category(restarted.claim(id, sid(1), &key(9))),
            ErrorCategory::InvalidInput
        );
    }

    #[test]
    fn an_ended_request_answers_with_its_outcome() {
        let t0 = Instant::now();
        let (mut registry, id, _) = retained(t0);
        registry.answer(id, false);
        assert_eq!(
            category(registry.claim(id, sid(1), &key(9))),
            ErrorCategory::RefusedByPolicy
        );
        let (mut registry, id, _) = retained(t0);
        assert_eq!(registry.session_gone(sid(9)).len(), 1);
        assert_eq!(
            category(registry.claim(id, sid(1), &key(9))),
            ErrorCategory::NotFound
        );
    }

    #[test]
    fn a_repeated_call_replaces_the_retained_prompt_of_its_timed_out_twin() {
        // #2522: the agent repeats a timed-out call without the id. Two dialogs for one call made
        // the first Confirm answer the stale one, so the user had to click twice.
        let t0 = Instant::now();
        let (mut registry, stale, _) = retained(t0);
        let opened = registry.open(request(sid(1)), key(9), Binding::None, t0);
        assert_eq!(opened.withdrawn.len(), 1);
        assert!(
            matches!(opened.withdrawn[0], DaemonMsg::ConfirmationWithdrawn { id } if id == stale)
        );
        assert_eq!(registry.replay(t0).len(), 1);
        // The stale id now answers as expired; a different call's or caller's prompt stays.
        let follow = registry.claim(stale, sid(1), &key(9));
        assert_eq!(category(follow), ErrorCategory::NeedsConfirmation);
        let (mut other, _, _) = retained(t0);
        let opened = other.open(request(sid(2)), key(9), Binding::None, t0);
        assert!(opened.withdrawn.is_empty());
        let opened = other.open(request(sid(1)), key(8), Binding::None, t0);
        assert!(opened.withdrawn.is_empty());
        assert_eq!(other.replay(t0).len(), 3);
    }

    #[test]
    fn a_repeated_call_leaves_a_retained_prompt_a_follow_up_waits_on_and_replaces_a_closed_one() {
        let t0 = Instant::now();
        let (mut registry, id, _) = retained(t0);
        let follow_up = registry.claim(id, sid(1), &key(9)).unwrap();
        let Follow::Wait { mut answer, .. } = registry.follow(follow_up, t0) else {
            panic!("a retained request is waited on");
        };
        let opened = registry.open(request(sid(1)), key(9), Binding::None, t0);
        assert!(
            opened.withdrawn.is_empty(),
            "a live waiter keeps its prompt"
        );
        assert_eq!(registry.replay(t0).len(), 2);
        // Once that follow-up is gone, the next repeat replaces the prompt.
        answer.close();
        let opened = registry.open(request(sid(1)), key(9), Binding::None, t0);
        assert_eq!(opened.withdrawn.len(), 1);
        assert!(
            matches!(opened.withdrawn[0], DaemonMsg::ConfirmationWithdrawn { id: w } if w == id)
        );
    }

    #[test]
    fn abandoning_withdraws_a_waiting_prompt_but_never_a_retained_one() {
        let t0 = Instant::now();
        let mut registry = Registry::default();
        let opened = registry.open(request(sid(1)), key(9), Binding::None, t0);
        assert!(registry.abandon(opened.id).is_some());
        assert!(registry.replay(t0).is_empty());
        let (mut registry, id, _) = retained(t0);
        assert!(registry.abandon(id).is_none());
        assert_eq!(registry.replay(t0).len(), 1);
    }

    #[test]
    fn a_detached_follow_up_answers_pending_and_leaves_the_prompt() {
        let t0 = Instant::now();
        let (mut registry, id, until) = retained(t0);
        let follow_up = registry.claim(id, sid(1), &key(9)).unwrap();
        let _wait = registry.follow(follow_up, t0);
        let (outcome, withdrawn) = registry.detach(id, until - Duration::from_secs(1));
        assert_eq!(outcome, ConfirmOutcome::Pending(id));
        assert!(withdrawn.is_none());
        assert_eq!(registry.replay(t0).len(), 1);
        let (outcome, withdrawn) = registry.detach(id, until);
        assert_eq!(outcome, ConfirmOutcome::Expired(id));
        assert!(withdrawn.is_some());
    }

    #[test]
    fn a_detach_keeps_the_waiter_of_a_later_follow_up() {
        let t0 = Instant::now();
        let (mut registry, id, until) = retained(t0);
        let follow_up = registry.claim(id, sid(1), &key(9)).unwrap();
        let Follow::Wait {
            answer: mut first, ..
        } = registry.follow(follow_up, t0)
        else {
            panic!("a retained request is waited on");
        };
        let Follow::Wait {
            answer: mut second, ..
        } = registry.follow(follow_up, t0)
        else {
            panic!("a retained request is waited on");
        };
        assert_eq!(first.try_recv(), Ok(ConfirmOutcome::Pending(id)));
        first.close();
        let (outcome, _) = registry.detach(id, until - Duration::from_secs(1));
        assert_eq!(outcome, ConfirmOutcome::Pending(id));
        registry.answer(id, true);
        assert_eq!(second.try_recv(), Ok(ConfirmOutcome::Allowed));
    }

    #[test]
    fn replay_lists_live_prompts_oldest_first() {
        let t0 = Instant::now();
        let mut registry = Registry::default();
        let first = registry.open(request(sid(1)), key(9), Binding::None, t0).id;
        let second = registry.open(request(sid(2)), key(9), Binding::None, t0).id;
        let ids: Vec<u64> = registry
            .replay(t0)
            .iter()
            .map(|msg| match msg {
                DaemonMsg::ConfirmationRequested { id, .. } => *id,
                other => panic!("not a prompt: {other:?}"),
            })
            .collect();
        assert_eq!(ids, vec![first, second]);
    }

    #[test]
    fn the_call_key_holds_the_full_text() {
        let send = |text: &str| Operation::SendSessionInput {
            session: SessionRef(uuid::Uuid::from_u128(3)),
            text: NonEmptyText::new(text).unwrap(),
        };
        let parent = |text: &str| Operation::SendParentInput {
            text: NonEmptyText::new(text).unwrap(),
        };
        assert_ne!(
            CallKey::of("send_session_input", &send("abc")),
            CallKey::of("send_session_input", &send("abd"))
        );
        assert_ne!(
            CallKey::of("send_parent_input", &parent("abc")),
            CallKey::of("send_parent_input", &parent("abd"))
        );
        assert_eq!(
            CallKey::of("send_session_input", &send("abc")),
            CallKey::of("send_session_input", &send("abc"))
        );
        let delete = |delete_branch| Operation::DeleteWorktree {
            worktree: micold_core::platform::mcp::tools::WorktreeRef::Named("w".into()),
            stop_sessions: false,
            delete_branch,
        };
        assert_ne!(
            CallKey::of("delete_worktree", &delete(false)),
            CallKey::of("delete_worktree", &delete(true))
        );
    }

    #[test]
    fn a_loss_binding_holds_only_for_the_same_loss() {
        let loss = |files: &[&str], unreadable| LossSummary {
            files: files.iter().map(|f| (*f).to_string()).collect(),
            files_more: 0,
            commits: vec![],
            commits_more: 0,
            unreadable,
        };
        let asked = Binding::Loss(loss(&["a"], false));
        assert!(asked.holds(&Binding::Loss(loss(&["a"], false))));
        assert!(!asked.holds(&Binding::Loss(loss(&["a", "b"], false))));
        assert!(!asked.holds(&Binding::Loss(loss(&["a"], true))));
        assert!(Binding::Loss(loss(&[], true)).holds(&Binding::Loss(loss(&[], true))));
        assert_eq!(asked.changed().message, WORKTREE_CHANGED);
        assert_eq!(Binding::None.changed().message, TARGET_CHANGED);
    }
}
