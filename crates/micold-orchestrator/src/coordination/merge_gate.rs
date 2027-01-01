//! The merge gate of the board (#2814 M3, plan *The approval gate*): what users decide about items
//! in REVIEW/SHIP, and the one place that merges and closes their pull requests. A merge is claimed
//! in a board transaction that checks every condition again on a fresh read, sent once with the
//! approved head, and recorded from a read after it; only such a read ends the claim, so nothing
//! moves or voids the item meanwhile and a restart repeats no merge.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, TryLockError};

use micold_core::coordination::board::{
    DecidedPr, DecisionKind, Ending, Gate, ItemState, MoveCause, Phase, PrFacts, PrResult, Ready,
};
use micold_core::coordination::pr_monitor::{CiReason, PrRead, PrState};
use micold_core::coordination::unit::{StoredUnit, UnitId, UnitState};
use micold_core::platform::protocol::messages::CoordinatorCallError;
use micold_core::trackers::github::GithubRepo;

use super::board::{change, wall_ms, Projects};
use super::pr_watch::{apply_read_since, PrEnv};
use super::queue::{internal, refusal, start_of, QueueEnv};
use crate::coordination::board_store::Loaded;
use crate::coordination::decisions_store::{DecideRefusal, NewDecision, StoredDecision};
use crate::coordination::operations::judge_report::NoFacts;
use crate::coordination::pr_monitors_store::{Monitor, SqlPrStore};
use crate::coordination::queue_store::StoredTask;
use crate::trackers::github_writes::{close, mark_ready, merge, merge_method, read_pull, Sent};
use micold_daemon::trackers::github_http::GhRest;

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
pub struct Target<'a> {
    /// Its repository on GitHub.
    pub repo: GithubRepo,
    /// The sender with the project's token.
    pub gh: Box<dyn GhRest + 'a>,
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
    pub target: &'a dyn Fn(&str, &str) -> Result<Target<'a>, CiReason>,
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
            yields_to: None,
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
        DecideRefusal::OnHold => on_hold(),
        DecideRefusal::WaitsForGoAhead => refusal(
            "waits_for_go_ahead",
            "the task waits for the user's go-ahead about its failed checks or its conflict: answer \
             that question first",
        ),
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

fn on_hold() -> CoordinatorCallError {
    refusal("on_hold", "the task is on hold: resume it first")
}

/// `WithdrawApproval` (#3158, FR-057): the approval of `task` becomes void while nothing of it was
/// sent. The caller checked the user's role. It and the claim of a merge are board transactions, so
/// one of them comes first. The pointers to deliver.
pub fn withdraw(
    env: &QueueEnv<'_>,
    audit: Audit<'_>,
    task: &str,
    user: &str,
) -> Result<Vec<super::messages::Pointer>, CoordinatorCallError> {
    let now = env.now;
    let (withdrawn, pointers, _) = change(env, &Projects::default(), None, |board| {
        withdraw_in(board, task, now)
    })?;
    let (heads, pointers) = super::board::judged(env, withdrawn, pointers)?;
    audit(user, "item.approval_withdrawn", task, &heads);
    Ok(pointers)
}

/// The commits whose approval was taken back.
fn withdraw_in(board: &mut Loaded, id: &str, now: i64) -> Result<String, CoordinatorCallError> {
    let Some(task) = board.task(id) else {
        return Err(refusal("not_found", "no such task"));
    };
    // In HANDOFF its work is merged as much as that of a done one (#3159).
    let done = task.place == ItemState::Ended(Ending::Done) || task.place_in(Phase::Handoff);
    let merged = || {
        refusal(
            "already_merged",
            "a pull request of the task is merged already: its approval cannot be withdrawn",
        )
    };
    let approval = board
        .decision(id)
        .filter(|d| d.decision.kind == DecisionKind::Approve);
    let Some(d) = approval else {
        // A done task keeps the approval it was merged under; its pull requests are read no more.
        if done && board.decisions(id).any(|d| d.decision.kind.merges()) {
            return Err(merged());
        }
        return Err(refusal(
            "not_approved",
            "the task has no approval to withdraw",
        ));
    };
    if d.merging.is_some() {
        return Err(refusal(
            "merge_under_way",
            "the merge was sent to GitHub already: the approval cannot be withdrawn",
        ));
    }
    let is_merged = |h: &DecidedPr| {
        h.result == Some(PrResult::Merged)
            || board
                .pull(id, &h.key())
                .is_some_and(|pr| pr.state == PrState::Merged)
    };
    if d.decision.heads.iter().any(is_merged) {
        return Err(merged());
    }
    if board.merges_alone(id) {
        return Err(refusal(
            "merges_without_approval",
            "the item merges without an approval: withdrawing it would not stop the merge",
        ));
    }
    let heads: Vec<String> = d
        .decision
        .heads
        .iter()
        .map(|h| format!("{}@{}", h.key(), h.head))
        .collect();
    board.edit_decision(id, |d| d.void = Some((now, MoveCause::Withdrawn)));
    Ok(heads.join(" "))
}

/// `RetryMerge` (FR-044): a merge that GitHub refused is sent again, with all conditions, and what
/// waits for its next try does not wait for it.
pub fn retry(env: &QueueEnv<'_>, task: &str) -> Result<(), CoordinatorCallError> {
    let (found, pointers, _) = change(env, &Projects::default(), None, |board| {
        if board.task(task).is_none() {
            return Err(refusal("not_found", "no such task"));
        }
        if board.task(task).is_some_and(StoredTask::on_hold) {
            return Err(on_hold());
        }
        let merges = |b: &Loaded| b.decision(task).is_some_and(|d| d.decision.kind.merges());
        if !merges(board) {
            return Err(refusal("not_approved", "the item has no approval to merge"));
        }
        board.edit_decision(task, |d| {
            d.error = None;
            for entry in &mut d.decision.heads {
                entry.tries = None;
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

/// Makes the drafts of a first approval ready for review (FR-056). A failure stays on the item,
/// never touches the approval and is tried again later.
fn make_ready(env: &GateEnv<'_>, id: &str) -> Result<bool, CoordinatorCallError> {
    let board = env.board()?;
    let (Some(task), Some(d)) = (board.task(id), board.decision(id)) else {
        return Ok(false);
    };
    // Without an approval a draft waits until nothing else holds its merge: see `claim`.
    if d.decision.kind != DecisionKind::Approve {
        return Ok(false);
    }
    let now = (env.clock)();
    let mut any = false;
    for entry in &d.decision.heads {
        let due = matches!(entry.ready, Some(Ready::Due | Ready::Failed(_))) && entry.is_due(now);
        if due {
            let actor = d.by.as_ref().map_or(RUNTIME_ACTOR, |(user, _)| user);
            let pr = (entry.repository.as_str(), entry.number);
            let ready = ready_one(env, id, &task.task.project, pr, actor)?;
            any |= !matches!(ready, Ready::Failed(_));
        }
    }
    if any {
        // It is stored as a draft until it is read again.
        refresh(env, id)?;
    }
    Ok(any)
}

/// Makes the draft `pr` ready for review and stores what became of it in the open decision.
fn ready_one(
    env: &GateEnv<'_>,
    id: &str,
    project: &str,
    (repository, number): (&str, u64),
    actor: &str,
) -> Result<Ready, CoordinatorCallError> {
    let ready = match (env.target)(project, repository) {
        Ok(target) => match mark_ready(&*target.gh, &target.repo, number) {
            Ok(true) => Ready::Done,
            Ok(false) => Ready::Already,
            Err(reason) => Ready::Failed(reason),
        },
        Err(reason) => Ready::Failed(reason.as_str().to_owned()),
    };
    if ready == Ready::Done {
        let detail = format!("{repository}#{number}");
        (env.audit)(actor, "item.made_ready", id, &detail);
    }
    let now = (env.clock)();
    env.change(|b| {
        b.edit_decision(id, |d| {
            let at = |h: &&mut _| same(h, repository, number);
            if let Some(h) = d.decision.heads.iter_mut().find(at) {
                h.ready = Some(ready.clone());
                match ready {
                    Ready::Failed(_) => h.failed(now),
                    _ => h.tries = None,
                }
            }
        })
    })?;
    Ok(ready)
}

fn same(h: &DecidedPr, repository: &str, number: u64) -> bool {
    h.repository == repository && h.number == number
}

/// Reads one pull request from GitHub.
fn read_one(env: &GateEnv<'_>, project: &str, repository: &str, number: u64) -> PrRead {
    match (env.target)(project, repository) {
        Ok(t) => read_pull(&*t.gh, &t.repo, number),
        Err(reason) => PrRead::Unreadable(reason),
    }
}

/// Stores `read`, which started at `started`, as the poller does.
fn store(
    env: &GateEnv<'_>,
    m: &Monitor,
    read: &PrRead,
    started: i64,
) -> Result<(), CoordinatorCallError> {
    let prs = PrEnv {
        prs: env.prs,
        messages: env.queue.messages,
        units: env.queue.units,
        now: (env.clock)(),
        facts: &NoFacts,
    };
    let (pointers, _) = apply_read_since(&prs, m, read, started)?;
    env.queue.outbox.park(prs.now, pointers);
    Ok(())
}

/// The monitors among `all` of the pull requests of the item `id`.
fn monitors(
    env: &GateEnv<'_>,
    id: &str,
    all: Vec<Monitor>,
) -> Result<Vec<Monitor>, CoordinatorCallError> {
    let stored = env.queue.queue.get(id).map_err(internal)?;
    let Some(unit) = stored.and_then(|t| t.unit) else {
        return Ok(Vec::new());
    };
    let links = env.prs.links().map_err(internal)?;
    // One that was only found is not of the item yet (#2900 FR-003).
    let mine = |m: &Monitor| {
        links
            .iter()
            .any(|l| l.monitor == m.id && l.unit == unit && !l.only_monitored)
    };
    Ok(all.into_iter().filter(mine).collect())
}

/// Reads the open pull requests of the item from GitHub and stores them.
fn refresh(env: &GateEnv<'_>, id: &str) -> Result<(), CoordinatorCallError> {
    let open = env.prs.open().map_err(internal)?;
    for m in monitors(env, id, open)? {
        let started = wall_ms();
        let read = read_one(env, &m.project, &m.repository, m.number);
        store(env, &m, &read, started)?;
    }
    Ok(())
}

/// What GitHub says of the claimed pull request `key`: its state and head, or why it was not read.
/// It is read whether or not anybody still polls it: only this ends the claim. One stored as
/// merged stays merged.
fn read_claimed(
    env: &GateEnv<'_>,
    id: &str,
    key: &str,
) -> Result<Result<(PrState, Option<String>), CiReason>, CoordinatorCallError> {
    let board = env.board()?;
    let stored = board.pull(id, key);
    if let Some(pr) = stored.filter(|pr| pr.state == PrState::Merged) {
        return Ok(Ok((PrState::Merged, Some(pr.head))));
    }
    let named = key.rsplit_once('#');
    let named = named.and_then(|(repository, number)| Some((repository, number.parse().ok()?)));
    let (Some(task), Some((repository, number))) = (board.task(id), named) else {
        return Err(internal(format!("no pull request {key} to read")));
    };
    let started = wall_ms();
    let read = read_one(env, &task.task.project, repository, number);
    let all = env.prs.list(None).map_err(internal)?;
    let same = |m: &Monitor| m.repository == repository && m.number == number;
    // One watched again has a newer record, the one the board reads.
    if let Some(m) = monitors(env, id, all)?.into_iter().rfind(same) {
        store(env, &m, &read, started)?;
    }
    Ok(match read {
        PrRead::Read { state, head, .. } => Ok((state, head)),
        PrRead::Unreadable(reason) => Err(reason),
    })
}

/// A merge request that was claimed.
struct Claim {
    since: i64,
    repository: String,
    number: u64,
    head: String,
}

/// What the claim transaction found.
enum Next {
    Merge(Claim),
    /// No approval is needed: this draft is made ready first (FR-056).
    Ready(String, u64),
    Wait,
}

fn step(env: &GateEnv<'_>, id: &str) -> Result<Step, CoordinatorCallError> {
    let board = env.board()?;
    let now = (env.clock)();
    let held = board.decision(id).and_then(|d| d.merging.clone());
    if let Some((since, pr)) = held {
        if now - since < STALE_SECS || !board.is_due(id, &pr, now) {
            return Ok(Step::Over(false));
        }
        // Its run died, or could not read GitHub after it: what became of it is read.
        return record(env, id, &(since, pr), None);
    }
    // What is stored says whether a read is worth it; the poller keeps it fresh.
    let next = match board.gate(id) {
        Gate::Merge {
            repository, number, ..
        } => format!("{repository}#{number}"),
        Gate::Draft { pr } if board.merges_alone(id) => pr,
        _ => return Ok(Step::Over(false)),
    };
    if !board.is_due(id, &next, now) {
        return Ok(Step::Over(false));
    }
    refresh(env, id)?;
    // Every slow read comes before the claim, which lets a merge out for a short time only.
    let sender = sender(env, id)?;
    match claim(env, id)? {
        Next::Wait => Ok(Step::Over(true)),
        Next::Ready(repository, number) => {
            let task = board.task(id).ok_or_else(|| internal("an item is gone"))?;
            let pr = (repository.as_str(), number);
            match ready_one(env, id, &task.task.project, pr, RUNTIME_ACTOR)? {
                Ready::Done => Ok(Step::Again),
                Ready::Failed(_) | Ready::Due | Ready::Already => Ok(Step::Over(true)),
            }
        }
        Next::Merge(claim) => {
            let pr = format!("{}#{}", claim.repository, claim.number);
            let held = (claim.since, pr);
            let Some(sent) = send(env, id, &claim, sender) else {
                // GitHub did not fail: the next run starts again at once.
                env.change(|b| {
                    b.edit_decision(id, |d| {
                        d.merging = d.merging.take().filter(|m| *m != held);
                    })
                })?;
                return Ok(Step::Over(true));
            };
            record(env, id, &held, Some(&sent))
        }
    }
}

/// Checks every condition again on the read just stored, and the item's approval in force, and
/// claims the merge. Without an approval the runtime decides here (FR-049), also before it makes a draft ready.
fn claim(env: &GateEnv<'_>, id: &str) -> Result<Next, CoordinatorCallError> {
    let now = (env.clock)();
    env.change(|board| {
        if board.task(id).is_none() {
            return Next::Wait;
        }
        let (repository, number, head) = match board.gate(id) {
            Gate::Merge {
                repository,
                number,
                head,
            } => (repository, number, Some(head)),
            Gate::Draft { pr } if board.merges_alone(id) => {
                let Some(of) = board.pull(id, &pr) else {
                    return Next::Wait;
                };
                (of.repository, of.number, None)
            }
            _ => return Next::Wait,
        };
        let pr = format!("{repository}#{number}");
        // The read may have named another one than the stored facts did.
        if !board.is_due(id, &pr, now) {
            return Next::Wait;
        }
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
        let Some(head) = head else {
            return Next::Ready(repository, number);
        };
        // #3247 R8: the audit entry names where the value of this claim came from.
        let source = board
            .task(id)
            .map(|t| board.approval_of(t).source.as_text());
        board.edit_decision(id, |d| {
            if d.decision.kind == DecisionKind::Auto {
                d.approval_source = source;
            }
            d.merging = Some((now, pr));
        });
        Next::Merge(Claim {
            since: now,
            repository,
            number,
            head,
        })
    })
}

/// What a merge into one repository is sent with, or why it cannot be.
struct Sender<'a> {
    repository: String,
    with: Result<(Target<'a>, &'static str), CiReason>,
}

/// The [`Sender`] for the pull request that the item `id` merges next; none when it merges none.
fn sender<'a>(env: &GateEnv<'a>, id: &str) -> Result<Option<Sender<'a>>, CoordinatorCallError> {
    let board = env.board()?;
    let (Some(task), Gate::Merge { repository, .. }) = (board.task(id), board.gate(id)) else {
        return Ok(None);
    };
    let with = (env.target)(&task.task.project, &repository).and_then(|target| {
        let method = merge_method(&*target.gh, &target.repo)?;
        Ok((target, method))
    });
    Ok(Some(Sender { repository, with }))
}

/// Sends the claimed merge while the claim is young: another run takes it over at 60 s, and a
/// request may take 30. None when it is too old by the time it would go out, when the claim names
/// another repository than `sender`, as the item changed in between, or when the runtime's own merge
/// needs an approval by now (#3247, FR-015).
fn send(env: &GateEnv<'_>, id: &str, claim: &Claim, sender: Option<Sender<'_>>) -> Option<Sent> {
    let sender = sender.filter(|s| s.repository == claim.repository)?;
    let (target, method) = match sender.with {
        Ok(with) => with,
        Err(reason) => return Some(Sent::Unsent(reason.as_str().to_owned())),
    };
    if (env.clock)() - claim.since > SEND_SECS {
        return None;
    }
    // Read once more, directly before the request; a board that cannot be read sends nothing.
    let board = env.board().ok()?;
    let own = |d: &StoredDecision| d.decision.kind == DecisionKind::Auto;
    if board.decision(id).is_some_and(own) && !board.merges_alone(id) {
        return None;
    }
    let (gh, repo) = (&*target.gh, &target.repo);
    Some(merge(gh, repo, claim.number, &claim.head, method))
}

/// Who a merge is recorded for.
struct Merged {
    actor: String,
    detail: String,
}

/// Reads what became of the merge request `claim` and ends the claim with it, unless GitHub cannot
/// be read: then the item stays held (FR-042). `sent` is GitHub's answer; none when the run that
/// asked is gone.
fn record(
    env: &GateEnv<'_>,
    id: &str,
    claim: &(i64, String),
    sent: Option<&Sent>,
) -> Result<Step, CoordinatorCallError> {
    // Nothing went out: whoever merged it meanwhile was not the runtime.
    let read = match sent {
        Some(Sent::Unsent(_)) => None,
        _ => Some(read_claimed(env, id, &claim.1)?),
    };
    let now = (env.clock)();
    let (step, merged) = env.change(|board| {
        if board.decision(id).and_then(|d| d.merging.as_ref()) != Some(claim) {
            return (Step::Over(false), None);
        }
        let facts = board.pull(id, &claim.1).map(|pr| pr.fingerprint());
        let (mut step, mut merged) = (Step::Over(true), None);
        board.edit_decision(id, |d| {
            let by = d.by.clone();
            let kind = d.decision.kind;
            let source = d.approval_source.clone();
            let at = |h: &&mut DecidedPr| h.key() == claim.1;
            let Some(entry) = d.decision.heads.iter_mut().find(at) else {
                d.merging = None;
                return;
            };
            if sent == Some(&Sent::Accepted) {
                entry.tries = None;
            }
            match &read {
                Some(Err(reason)) => {
                    d.error = Some(reason.as_str().to_owned());
                    entry.failed(now);
                    return;
                }
                Some(Ok((PrState::Merged, head))) => {
                    (d.merging, d.error, entry.tries) = (None, None, None);
                    // Another commit was merged by somebody else.
                    if head.as_ref().is_some_and(|head| *head != entry.head) {
                        return;
                    }
                    (entry.result, entry.result_at) = (Some(PrResult::Merged), Some(now));
                    (entry.reason, entry.refused_facts) = (None, None);
                    step = Step::Again;
                    merged = Some(Merged {
                        actor: by.map_or(RUNTIME_ACTOR.to_owned(), |(user, _)| user),
                        detail: match kind {
                            DecisionKind::Auto => {
                                let source = source.map(|s| format!(" source={s}"));
                                format!(
                                    "{}@{} setting: approval before merge is off{}",
                                    claim.1,
                                    entry.head,
                                    source.unwrap_or_default()
                                )
                            }
                            _ => format!("{}@{} approved", claim.1, entry.head),
                        },
                    });
                    return;
                }
                Some(Ok(_)) | None => {}
            }
            match sent {
                // GitHub says it merged and does not show it yet: the claim ends with a later read.
                Some(Sent::Accepted) => return,
                Some(Sent::Refused(reason)) => {
                    entry.result = Some(PrResult::Refused);
                    entry.result_at = Some(now);
                    entry.reason = Some(reason.clone());
                    entry.refused_facts = facts;
                    (d.error, entry.tries) = (None, None);
                }
                Some(Sent::Unsent(reason) | Sent::Unknown(reason)) => {
                    d.error = Some(reason.clone());
                    entry.failed(now);
                }
                // The claim was the wait.
                None => d.error = None,
            }
            d.merging = None;
        });
        (step, merged)
    })?;
    if let Some(m) = merged {
        (env.audit)(&m.actor, "item.merged", id, &m.detail);
    }
    Ok(step)
}

/// A decision that was carried out and ended the work of a unit, with its item and that unit.
pub(crate) struct CarriedOut<'a> {
    decision: &'a StoredDecision,
    task: &'a StoredTask,
    /// None when it is known no more.
    pub(crate) unit: Option<&'a StoredUnit>,
}

/// The decisions that ended their item, or sent it back to TODO (FR-043, FR-045).
pub(crate) fn carried_out<'a>(board: &'a Loaded, units: &'a [StoredUnit]) -> Vec<CarriedOut<'a>> {
    let mut found = Vec::new();
    // How often each item was sent back: the attempt a decision was about.
    let mut attempts: BTreeMap<&str, u32> = BTreeMap::new();
    for d in board.all_decisions() {
        let Some(task) = board.task(&d.task) else {
            continue;
        };
        let kind = d.decision.kind;
        let attempt = attempts.entry(&d.task).or_insert(1);
        let about = *attempt;
        if kind == DecisionKind::RejectTodo {
            *attempt += 1;
        }
        let over = match kind {
            DecisionKind::RejectClose | DecisionKind::RejectTodo => true,
            _ => task.place == ItemState::Ended(Ending::Done) && d.merged_any(),
        };
        if d.decision.open || !over {
            continue;
        }
        let mut of_project = units
            .iter()
            .filter(|u| u.record.project == task.task.project);
        let unit = if kind == DecisionKind::RejectTodo {
            // The last start of the attempt: the task was not ready for the ones before it.
            let of_it = of_project.filter_map(|u| {
                let (attempt, again) = start_of(&u.record.worktree, &d.task)?;
                (attempt == about).then_some((again, u))
            });
            of_it.max_by_key(|(again, _)| *again).map(|(_, u)| u)
        } else {
            of_project.find(|u| task.unit.as_deref() == Some(u.record.id.as_str()))
        };
        found.push(CarriedOut {
            decision: d,
            task,
            unit,
        });
    }
    found
}

/// Closes what is over: the unit of every item that is done, whoever merged it (#2915 FR-035), once its
/// hand-off is, and of
/// one that a decision ended (FR-043), and the pull requests of a rejected item (FR-045). Each of
/// these is tried, ever less often, until GitHub answers. The session of the unit is stopped by
/// [`super::board_sessions`], or by the driver of its pod, which goes with it.
fn clear_away(env: &GateEnv<'_>) -> Result<bool, CoordinatorCallError> {
    let board = env.board()?;
    let units = env.queue.units.units().map_err(internal)?;
    let mut any = false;
    let decided = carried_out(&board, &units);
    let done = board
        .tasks
        .iter()
        .filter(|t| t.place == ItemState::Ended(Ending::Done) && !board.hands_off(&t.task.id))
        .filter_map(|t| t.unit.as_deref());
    // The hand-off of a task that is Done needs its worker (#3060 FR-030).
    let over: BTreeSet<&str> = decided
        .iter()
        .filter(|over| !board.hands_off(&over.task.task.id))
        .filter_map(|over| over.unit.map(|u| u.record.id.as_str()))
        .chain(done)
        .collect();
    let open = |u: &&StoredUnit| u.record.state != UnitState::Done;
    for unit in units.iter().filter(open) {
        if over.contains(unit.record.id.as_str()) {
            any |= close_unit(env, &unit.record.id);
        }
    }
    for over in &decided {
        let (d, task) = (over.decision, over.task);
        if d.decision.kind.merges() {
            continue;
        }
        for (at, entry) in d.decision.heads.iter().enumerate() {
            if entry.result.is_some() || !entry.is_due((env.clock)()) {
                continue;
            }
            // No token, no request: it goes on once there is one.
            let Ok(target) = (env.target)(&task.task.project, &entry.repository) else {
                continue;
            };
            let (result, reason) = match close(&*target.gh, &target.repo, entry.number) {
                Sent::Accepted => (Some(PrResult::Closed), None),
                Sent::Refused(reason) => (Some(PrResult::Refused), Some(reason)),
                Sent::Unsent(reason) | Sent::Unknown(reason) => (None, Some(reason)),
            };
            let now = (env.clock)();
            env.change(|b| b.note_close(&d.decision.id, at, result, reason, now))?;
            let actor = d.by.as_ref().map_or(RUNTIME_ACTOR, |(user, _)| user);
            if result == Some(PrResult::Closed) {
                let detail = format!("{}#{}", entry.repository, entry.number);
                (env.audit)(actor, "item.pr_closed", &d.task, &detail);
            }
            any = true;
        }
    }
    Ok(any)
}

fn close_unit(env: &GateEnv<'_>, unit: &UnitId) -> bool {
    // Its session stops later than its item ended, which raised the version then (#2958).
    let closed = env.queue.units.set_state(unit, UnitState::Done);
    match closed.map(|()| env.queue.queue.bump_capacity()) {
        Ok(bumped) => {
            if let Err(error) = bumped {
                tracing::warn!(unit = unit.as_str(), %error, "merge gate: a close was not counted");
            }
            true
        }
        Err(error) => {
            tracing::warn!(unit = unit.as_str(), %error, "merge gate: a unit was not closed");
            false
        }
    }
}

/// [`run`] over the orchestrator's stores. **Blocking.**
pub(crate) fn run_tokens(coordination: &crate::coordination::service::CoordinationService) {
    let rows = coordination.projects().rows.list().unwrap_or_default();
    let base = coordination.github_api();
    let target = |project: &str, label: &str| {
        let source = super::pr_watch::source_in(coordination, &rows, project, label);
        match (source.repo, source.token) {
            (Some(repo), Some(token)) => Ok(Target {
                repo,
                gh: Box::new(micold_daemon::trackers::github_http::HttpGh::new(
                    &base, token,
                )),
            }),
            _ => Err(CiReason::NoToken),
        }
    };
    let env = GateEnv {
        queue: coordination.queue_env(),
        prs: &coordination.prs,
        clock: &|| coordination.now(),
        target: &target,
        audit: &|actor, action, item, detail| coordination.audit(actor, action, item, detail),
    };
    match run(&env, &coordination.merging) {
        Ok(true) => coordination.messages_changed(),
        Ok(false) => {}
        Err(error) => tracing::warn!("merge gate: {}", error.message),
    }
}
