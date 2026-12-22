//! The merge gate of the board (#2814 M3, plan *The approval gate*): what users decide about items
//! in REVIEW/SHIP, and the one place that merges and closes their pull requests. A merge is claimed
//! in a board transaction that checks every condition again on a fresh read, sent once with the
//! approved head, and recorded from a read after it; only such a read ends the claim, so nothing
//! moves or voids the item meanwhile and a restart repeats no merge.

use std::collections::BTreeMap;
use std::sync::{Mutex, TryLockError};

use micold_core::github::GithubRepo;
use micold_core::orchestrator::board::{
    DecisionKind, Ending, Gate, ItemState, Phase, PrFacts, PrResult, Ready,
};
use micold_core::orchestrator::pr_monitor::{CiReason, PrRead, PrState};
use micold_core::orchestrator::{UnitId, UnitState};
use micold_core::protocol::messages::CoordinatorCallError;

use super::board::{change, wall_ms, Projects};
use super::db::board::Loaded;
use super::db::decisions::{DecideRefusal, NewDecision};
use super::db::pr_monitors::SqlPrStore;
use super::github_writes::{close, mark_ready, merge, merge_method, read_pull, GhRest, Sent};
use super::pr_watch::{apply_read_since, PrEnv};
use super::queue::{attempt_branch, internal, refusal, QueueEnv};

/// The age of a claim after which its run sends no merge any more, in seconds.
const SEND_SECS: i64 = 20;
/// The age of a claim after which another run takes it over: a request sent in time is over then.
const STALE_SECS: i64 = 60;
/// The most steps one run takes with an item: each merges one pull request.
const MAX_STEPS: usize = 32;
/// The longest note of a decision, in bytes.
pub const MAX_NOTE_BYTES: usize = 16 * 1024;
/// Who the audit log names for what the runtime does by itself.
pub const RUNTIME_ACTOR: &str = "micold";

/// Where a pull request is.
pub struct Target {
    /// Its repository on GitHub.
    pub repo: GithubRepo,
    /// The sender with the project's token.
    pub gh: Box<dyn GhRest>,
}

/// Writes one audit entry: the actor, the action, the item and the detail.
pub type Audit<'a> = &'a dyn Fn(&str, &str, &str, &str);

/// What the gate runs over.
pub struct GateEnv<'a> {
    /// The board's stores; its `now` is not used.
    pub queue: QueueEnv<'a>,
    /// The monitors of the pull requests.
    pub prs: &'a SqlPrStore,
    /// Unix seconds.
    pub clock: &'a dyn Fn() -> i64,
    /// The repository and sender for a repository label of a project.
    pub target: &'a dyn Fn(&str, &str) -> Result<Target, CiReason>,
    /// The audit log.
    pub audit: Audit<'a>,
}

impl GateEnv<'_> {
    fn env(&self) -> QueueEnv<'_> {
        QueueEnv {
            queue: self.queue.queue,
            messages: self.queue.messages,
            units: self.queue.units,
            outbox: self.queue.outbox,
            now: (self.clock)(),
        }
    }

    /// One board transaction; its pointers wait for the next tick.
    fn change<R>(&self, f: impl FnOnce(&mut Loaded) -> R) -> Result<R, CoordinatorCallError> {
        let env = self.env();
        let (out, pointers, _) = change(&env, &Projects::default(), None, f)?;
        env.outbox.park(env.now, pointers);
        Ok(out)
    }

    fn board(&self) -> Result<Loaded, CoordinatorCallError> {
        let units = self.queue.units.units().map_err(internal)?;
        self.queue.queue.board(&units).map_err(internal)
    }
}

/// What a user decides (`DecideTask`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    /// What.
    pub kind: DecisionKind,
    /// The user's id and name.
    pub by: (String, String),
    /// What the user wrote.
    pub note: Option<String>,
    /// Repository, number and head commit of each pull request the user saw.
    pub heads: Vec<(String, u64, String)>,
}

/// The audit action of a decision.
fn action(kind: DecisionKind) -> &'static str {
    match kind {
        DecisionKind::Approve => "item.approved",
        DecisionKind::Auto => "item.auto_approved",
        DecisionKind::Changes => "item.changes_requested",
        DecisionKind::RejectClose => "item.rejected",
        DecisionKind::RejectTodo => "item.rejected_to_todo",
    }
}

/// `DecideTask` (FR-041, FR-042): the first decision wins, and only for the commits the user saw.
/// The caller checked the user's role. The pointers to deliver.
pub fn decide(
    env: &QueueEnv<'_>,
    audit: Audit<'_>,
    task: &str,
    asked: Asked,
) -> Result<Vec<super::messages::Pointer>, CoordinatorCallError> {
    let note = asked.note.filter(|n| !n.trim().is_empty());
    if note.is_none() && asked.kind != DecisionKind::Approve {
        return Err(refusal("note_required", "say why: a note is required"));
    }
    if note.as_ref().is_some_and(|n| n.len() > MAX_NOTE_BYTES) {
        return Err(refusal("too_large", "the note is over 16 KiB"));
    }
    let heads: Vec<String> = asked
        .heads
        .iter()
        .map(|(repository, number, head)| format!("{repository}#{number}@{head}"))
        .collect();
    let by = asked.by.0.clone();
    let new = NewDecision {
        id: uuid::Uuid::new_v4().to_string(),
        kind: asked.kind,
        by: Some(asked.by),
        note,
        heads: asked.heads,
    };
    let now = env.now;
    let (decided, pointers, _) = change(env, &Projects::default(), None, |board| {
        board.decide(task, new, now)
    })?;
    let decided = decided.map_err(|refused| match refused {
        DecideRefusal::NotFound => refusal("not_found", "no such task"),
        DecideRefusal::NotInReview => {
            refusal("not_in_review", "the item is not in REVIEW/SHIP any more")
        }
        DecideRefusal::HeadsChanged => refusal(
            "heads_changed",
            "the pull requests changed since they were shown: look at them again",
        ),
        DecideRefusal::AlreadyDecided { kind, by } => refusal(
            "already_decided",
            format!(
                "{} decided first: {}",
                by.as_deref().unwrap_or("Micold"),
                kind.as_str()
            ),
        ),
    });
    let ((), pointers) = super::board::judged(env, decided, pointers)?;
    audit(&by, action(asked.kind), task, &heads.join(" "));
    Ok(pointers)
}

/// `RetryMerge` (FR-044): a merge that GitHub refused is sent again, with all conditions.
pub fn retry(env: &QueueEnv<'_>, task: &str) -> Result<(), CoordinatorCallError> {
    let (found, pointers, _) = change(env, &Projects::default(), None, |board| {
        if board.task(task).is_none() {
            return Err(refusal("not_found", "no such task"));
        }
        let merges = |b: &Loaded| b.decision(task).is_some_and(|d| d.decision.kind.merges());
        if !merges(board) {
            return Err(refusal("not_approved", "the item has no approval to merge"));
        }
        board.edit_decision(task, |d| {
            for entry in &mut d.decision.heads {
                if entry.result == Some(PrResult::Refused) {
                    (entry.result, entry.result_at) = (None, None);
                    (entry.reason, entry.refused_facts) = (None, None);
                }
            }
        });
        Ok(())
    })?;
    env.outbox.park(env.now, pointers);
    found
}

/// One run over every item in REVIEW/SHIP and every rejected one. A run that finds `merging` held
/// does nothing: the holder, or the next run, does. Whether anything changed.
pub fn run(env: &GateEnv<'_>, merging: &Mutex<()>) -> Result<bool, CoordinatorCallError> {
    let _run = match merging.try_lock() {
        Ok(run) => run,
        Err(TryLockError::Poisoned(run)) => run.into_inner(),
        Err(TryLockError::WouldBlock) => return Ok(false),
    };
    let board = env.board()?;
    let mut any = false;
    for task in board.tasks.iter().filter(|t| t.place_in(Phase::ReviewShip)) {
        match item(env, &task.task.id) {
            Ok(changed) => any |= changed,
            Err(error) => {
                tracing::warn!(task = %task.task.id, "merge gate: {}", error.message);
            }
        }
    }
    any |= clear_away(env)?;
    Ok(any)
}

/// What a step left to do with its item.
enum Step {
    /// Look at it again now.
    Again,
    /// Nothing until the next run; whether this step changed anything.
    Over(bool),
}

fn item(env: &GateEnv<'_>, id: &str) -> Result<bool, CoordinatorCallError> {
    let mut any = make_ready(env, id)?;
    for _ in 0..MAX_STEPS {
        match step(env, id)? {
            Step::Again => any = true,
            Step::Over(changed) => return Ok(any | changed),
        }
    }
    Ok(any)
}

/// Makes the drafts of a first approval ready for review (FR-056), each tried once per run. A
/// failure stays on the item and never touches the approval.
fn make_ready(env: &GateEnv<'_>, id: &str) -> Result<bool, CoordinatorCallError> {
    let board = env.board()?;
    let (Some(task), Some(d)) = (board.task(id), board.decision(id)) else {
        return Ok(false);
    };
    let mut any = false;
    for entry in &d.decision.heads {
        if !matches!(entry.ready, Some(Ready::Due | Ready::Failed(_))) {
            continue;
        }
        let ready = ready_of(env, &task.task.project, &entry.repository, entry.number);
        if ready == Ready::Done {
            let actor = d.by.as_ref().map_or(RUNTIME_ACTOR, |(user, _)| user);
            let detail = format!("{}#{}", entry.repository, entry.number);
            (env.audit)(actor, "item.made_ready", id, &detail);
        }
        any |= !matches!(ready, Ready::Failed(_));
        env.change(|b| {
            b.edit_decision(id, |d| {
                let at = |h: &&mut _| same(h, &entry.repository, entry.number);
                if let Some(h) = d.decision.heads.iter_mut().find(at) {
                    h.ready = Some(ready);
                }
            })
        })?;
    }
    if any {
        // It is stored as a draft until it is read again.
        refresh(env, id, None)?;
    }
    Ok(any)
}

fn same(h: &micold_core::orchestrator::board::DecidedPr, repository: &str, number: u64) -> bool {
    h.repository == repository && h.number == number
}

fn ready_of(env: &GateEnv<'_>, project: &str, repository: &str, number: u64) -> Ready {
    let target = match (env.target)(project, repository) {
        Ok(target) => target,
        Err(reason) => return Ready::Failed(reason.as_str().to_owned()),
    };
    match mark_ready(&*target.gh, &target.repo, number) {
        Ok(true) => Ready::Done,
        Ok(false) => Ready::Already,
        Err(reason) => Ready::Failed(reason),
    }
}

/// Reads the open pull requests of the item, or only `only`, from GitHub and stores them. None
/// when each was read, else why one was not.
fn refresh(
    env: &GateEnv<'_>,
    id: &str,
    only: Option<&str>,
) -> Result<Option<CiReason>, CoordinatorCallError> {
    let Some(unit) = env
        .queue
        .queue
        .get(id)
        .map_err(internal)?
        .and_then(|t| t.unit)
    else {
        return Ok(None);
    };
    let links = env.prs.links().map_err(internal)?;
    let mut failed = None;
    for m in env.prs.open().map_err(internal)? {
        let mine = links.iter().any(|l| l.monitor == m.id && l.unit == unit);
        let key = format!("{}#{}", m.repository, m.number);
        if !mine || only.is_some_and(|only| only != key) {
            continue;
        }
        let started = wall_ms();
        let read = match (env.target)(&m.project, &m.repository) {
            Ok(t) => read_pull(&*t.gh, &t.repo, m.number),
            Err(reason) => PrRead::Unreadable(reason),
        };
        if let PrRead::Unreadable(reason) = &read {
            failed = Some(*reason);
        }
        let prs = PrEnv {
            prs: env.prs,
            messages: env.queue.messages,
            units: env.queue.units,
            now: (env.clock)(),
        };
        let (pointers, _) = apply_read_since(&prs, &m, &read, started)?;
        env.queue.outbox.park(prs.now, pointers);
    }
    Ok(failed)
}

/// A merge request that was claimed.
struct Claim {
    since: i64,
    project: String,
    repository: String,
    number: u64,
    head: String,
}

/// What the claim transaction found.
enum Next {
    Merge(Claim),
    /// A project without approval: this draft is made ready first (FR-056).
    Ready(String, u64),
    Wait,
}

fn step(env: &GateEnv<'_>, id: &str) -> Result<Step, CoordinatorCallError> {
    let board = env.board()?;
    let held = board.decision(id).and_then(|d| d.merging.clone());
    if let Some((since, pr)) = held {
        if (env.clock)() - since < STALE_SECS {
            return Ok(Step::Over(false));
        }
        // Its run died, or could not read GitHub after it: what became of it is read.
        return record(env, id, &(since, pr), &Sent::Unknown);
    }
    // What is stored says whether a read is worth it; the poller keeps it fresh.
    let worth = match board.gate(id) {
        Gate::Merge { .. } => true,
        Gate::Draft { .. } => board.approval_off(id),
        _ => false,
    };
    if !worth {
        return Ok(Step::Over(false));
    }
    refresh(env, id, None)?;
    match claim(env, id)? {
        Next::Wait => Ok(Step::Over(true)),
        Next::Ready(repository, number) => {
            let project = &board
                .task(id)
                .ok_or_else(|| internal("an item is gone"))?
                .task
                .project;
            match ready_of(env, project, &repository, number) {
                Ready::Done => {
                    let detail = format!("{repository}#{number}");
                    (env.audit)(RUNTIME_ACTOR, "item.made_ready", id, &detail);
                    Ok(Step::Again)
                }
                Ready::Failed(reason) => {
                    tracing::info!(task = id, reason, "a draft was not made ready");
                    Ok(Step::Over(true))
                }
                Ready::Due | Ready::Already => Ok(Step::Over(true)),
            }
        }
        Next::Merge(claim) => {
            let sent = send(env, &claim);
            let pr = format!("{}#{}", claim.repository, claim.number);
            record(env, id, &(claim.since, pr), &sent)
        }
    }
}

/// Checks every condition again on the read just stored, and the project's setting, and claims the
/// merge. Without an approval the runtime decides here (FR-049).
fn claim(env: &GateEnv<'_>, id: &str) -> Result<Next, CoordinatorCallError> {
    let now = (env.clock)();
    env.change(|board| {
        let Some(project) = board.task(id).map(|t| t.task.project.clone()) else {
            return Next::Wait;
        };
        let (repository, number, head) = match board.gate(id) {
            Gate::Merge {
                repository,
                number,
                head,
            } => (repository, number, head),
            Gate::Draft { pr } if board.approval_off(id) => {
                let of = board.pulls(id).into_iter().find(|p| p.key() == pr);
                return of.map_or(Next::Wait, |p| Next::Ready(p.repository, p.number));
            }
            _ => return Next::Wait,
        };
        if board.decision(id).is_none() {
            let open = |p: &PrFacts| p.state == PrState::Open;
            let pulls = board.pulls(id).into_iter().filter(open);
            let own = NewDecision {
                id: uuid::Uuid::new_v4().to_string(),
                kind: DecisionKind::Auto,
                by: None,
                note: None,
                heads: pulls.map(|p| (p.repository, p.number, p.head)).collect(),
            };
            if board.decide(id, own, now).is_err() {
                return Next::Wait;
            }
        }
        let pr = format!("{repository}#{number}");
        board.edit_decision(id, |d| d.merging = Some((now, pr)));
        Next::Merge(Claim {
            since: now,
            project,
            repository,
            number,
            head,
        })
    })
}

/// Sends the claimed merge while the claim is young: another run takes it over at 60 s, and a
/// request may take 30.
fn send(env: &GateEnv<'_>, claim: &Claim) -> Sent {
    let Ok(target) = (env.target)(&claim.project, &claim.repository) else {
        return Sent::Unsent;
    };
    let Ok(method) = merge_method(&*target.gh, &target.repo) else {
        return Sent::Unsent;
    };
    if (env.clock)() - claim.since > SEND_SECS {
        return Sent::Unsent;
    }
    merge(&*target.gh, &target.repo, claim.number, &claim.head, method)
}

/// Who a merge is recorded for.
struct Merged {
    actor: String,
    detail: String,
}

/// Reads what became of the merge request `claim` and ends the claim with it, unless GitHub cannot
/// be read: then the item stays held (FR-042).
fn record(
    env: &GateEnv<'_>,
    id: &str,
    claim: &(i64, String),
    sent: &Sent,
) -> Result<Step, CoordinatorCallError> {
    let unread = match sent {
        Sent::Unsent => None,
        _ => refresh(env, id, Some(&claim.1))?,
    };
    let now = (env.clock)();
    let (step, merged) = env.change(|board| {
        let mine = board.decision(id).and_then(|d| d.merging.as_ref()) == Some(claim);
        let pull = board.pulls(id).into_iter().find(|p| p.key() == claim.1);
        let (true, Some(pull)) = (mine, pull) else {
            return (Step::Over(false), None);
        };
        let (mut step, mut merged) = (Step::Over(true), None);
        board.edit_decision(id, |d| {
            let by = d.by.clone();
            let kind = d.decision.kind;
            let at = |h: &&mut _| same(h, &pull.repository, pull.number);
            let Some(entry) = d.decision.heads.iter_mut().find(at) else {
                d.merging = None;
                return;
            };
            if pull.state == PrState::Merged {
                (d.merging, d.error) = (None, None);
                // Another commit was merged by somebody else.
                if pull.head == entry.head {
                    entry.result = Some(PrResult::Merged);
                    entry.result_at = Some(now);
                    step = Step::Again;
                    merged = Some(Merged {
                        actor: by.map_or(RUNTIME_ACTOR.to_owned(), |(user, _)| user),
                        detail: match kind {
                            DecisionKind::Auto => format!(
                                "{}@{} setting: approval before merge is off",
                                claim.1, entry.head
                            ),
                            _ => format!("{}@{} approved", claim.1, entry.head),
                        },
                    });
                }
                return;
            }
            if let Some(reason) = unread {
                d.error = Some(reason.as_str().to_owned());
                return;
            }
            match sent {
                // GitHub says it merged and does not show it yet: the claim ends with a later read.
                Sent::Accepted => return,
                Sent::Refused(reason) => {
                    entry.result = Some(PrResult::Refused);
                    entry.result_at = Some(now);
                    entry.reason = Some(reason.clone());
                    entry.refused_facts = Some(pull.fingerprint());
                }
                Sent::Unsent | Sent::Unknown => {}
            }
            (d.merging, d.error) = (None, None);
        });
        (step, merged)
    })?;
    if let Some(m) = merged {
        (env.audit)(&m.actor, "item.merged", id, &m.detail);
    }
    Ok(step)
}

/// Closes what a decision left behind: the pull requests of a rejected item (FR-045), and the unit
/// of an item that is over by a decision (FR-043). Each is tried until GitHub answers.
fn clear_away(env: &GateEnv<'_>) -> Result<bool, CoordinatorCallError> {
    let board = env.board()?;
    let units = env.queue.units.units().map_err(internal)?;
    let mut any = false;
    // How often each item was sent back: the attempt a decision was about.
    let mut attempts: BTreeMap<&str, u32> = BTreeMap::new();
    for d in board.all_decisions() {
        let Some(task) = board.task(&d.task) else {
            continue;
        };
        let kind = d.decision.kind;
        let attempt = attempts.entry(&d.task).or_insert(1);
        let branch = attempt_branch(&d.task, *attempt);
        if kind == DecisionKind::RejectTodo {
            *attempt += 1;
        }
        let over = match kind {
            DecisionKind::RejectClose | DecisionKind::RejectTodo => true,
            _ => task.place == ItemState::Ended(Ending::Done) && merged_any(d),
        };
        if d.decision.open || !over {
            continue;
        }
        let unit = units.iter().find(|u| {
            u.record.project == task.task.project
                && if kind == DecisionKind::RejectTodo {
                    u.record.worktree == branch
                } else {
                    task.unit.as_deref() == Some(u.record.id.as_str())
                }
        });
        if let Some(unit) = unit.filter(|u| u.record.state != UnitState::Done) {
            any |= close_unit(env, &unit.record.id);
        }
        if kind.merges() {
            continue;
        }
        for (at, entry) in d.decision.heads.iter().enumerate() {
            if entry.result.is_some() {
                continue;
            }
            let Ok(target) = (env.target)(&task.task.project, &entry.repository) else {
                continue;
            };
            let (result, reason) = match close(&*target.gh, &target.repo, entry.number) {
                Sent::Accepted => (PrResult::Closed, None),
                Sent::Refused(reason) => (PrResult::Refused, Some(reason)),
                Sent::Unsent | Sent::Unknown => continue,
            };
            let now = (env.clock)();
            env.change(|b| b.note_result(&d.decision.id, at, result, reason, now))?;
            let actor = d.by.as_ref().map_or(RUNTIME_ACTOR, |(user, _)| user);
            if result == PrResult::Closed {
                let detail = format!("{}#{}", entry.repository, entry.number);
                (env.audit)(actor, "item.pr_closed", &d.task, &detail);
            }
            any = true;
        }
    }
    Ok(any)
}

fn merged_any(d: &super::db::decisions::StoredDecision) -> bool {
    let merged =
        |h: &micold_core::orchestrator::board::DecidedPr| h.result == Some(PrResult::Merged);
    d.decision.heads.iter().any(merged)
}

fn close_unit(env: &GateEnv<'_>, unit: &UnitId) -> bool {
    match env.queue.units.set_state(unit, UnitState::Done) {
        Ok(_) => true,
        Err(error) => {
            tracing::warn!(unit = unit.as_str(), %error, "merge gate: a unit was not closed");
            false
        }
    }
}

/// [`run`] over the orchestrator's stores. **Blocking.**
pub(super) fn run_tokens(tokens: &super::tokens::TokenService) {
    let rows = tokens.projects.list().unwrap_or_default();
    let base = super::github_api::base_url();
    let target = |project: &str, label: &str| {
        let source = super::pr_watch::source_in(tokens, &rows, project, label);
        match (source.repo, source.token) {
            (Some(repo), Some(token)) => Ok(Target {
                repo,
                gh: Box::new(super::github_api::HttpGh::new(&base, token)),
            }),
            _ => Err(CiReason::NoToken),
        }
    };
    let env = GateEnv {
        queue: tokens.queue_env(),
        prs: &tokens.prs,
        clock: &|| tokens.now(),
        target: &target,
        audit: &|actor, action, item, detail| tokens.audit(actor, action, item, detail),
    };
    match run(&env, &tokens.merging) {
        Ok(true) => tokens.messages_changed(),
        Ok(false) => {}
        Err(error) => tracing::warn!("merge gate: {}", error.message),
    }
}
