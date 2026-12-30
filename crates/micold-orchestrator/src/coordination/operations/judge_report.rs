//! Whether the pull requests of a report may be the task's (#3061, plan *Design* 4): each needs the steps of
//! `check` and `review` for its commit. Asked before anything of the report is stored; a refused one is only
//! monitored, and holds its task in IMPLEMENT as long as it stands.

use std::time::Duration;

use micold_core::coordination::board::{ItemState, Phase};
use micold_core::coordination::pr_monitor::{CiReason, PrRead, PrState};
use micold_core::coordination::task_flow::TaskFlow;
use micold_core::coordination::task_steps::{
    lines, missing, requires_steps, HoldsNothing, MissingStep, Reader, RefusedReport, StepsView,
};
use micold_core::coordination::unit::StoredUnit;
use micold_core::coordination::work_order::TaskId;
use micold_core::platform::protocol::messages::{CoordinatorCallError, TaskFlowRef};

use super::record_steps::{told_in, view_of};
use super::report_pr::in_earlier_part;
use crate::coordination::board::{change, wall_ms, Projects};
use crate::coordination::board_store::AcceptedPr;
use crate::coordination::pr_watch::{internal, refusal, PrEnv};
use crate::coordination::queue::QueueEnv;
use crate::coordination::queue_store::StoredTask;
use crate::coordination::task_flows_store::StoredFlow;
use crate::coordination::task_steps_store::{pr_text, PrKey, StandingRefusal};

/// How long GitHub and the daemon together are waited for.
pub const JUDGE_LIMIT: Duration = Duration::from_secs(8);
/// The refusal of a report whose steps are missing.
pub const STEPS_MISSING: &str = "steps_missing";

/// What a daemon says of the steps of a task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asked {
    /// They, as JSON.
    Steps(String),
    /// It cannot tell them.
    CannotTell,
    /// Its release does not know steps.
    TooOld,
    /// It is not linked.
    NotLinked,
    /// It is linked and did not answer, or with an error.
    NoAnswer,
}

/// Where a report is judged from.
pub trait ReportFacts: Sync {
    /// The pull requests `prs` of `project`, read from GitHub now within `limit`: one for each.
    fn read(&self, project: &str, prs: &[PrKey], limit: Duration) -> Vec<PrRead>;

    /// The steps of `flow`, asked from `daemon` now. What it tells is stored too.
    fn steps(&self, daemon: &str, flow: &TaskFlowRef) -> Asked;
}

/// Nothing can be asked: no report of a task that needs steps is accepted.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoFacts;

impl ReportFacts for NoFacts {
    fn read(&self, _: &str, prs: &[PrKey], _: Duration) -> Vec<PrRead> {
        vec![PrRead::Unreadable(CiReason::Unavailable); prs.len()]
    }

    fn steps(&self, _: &str, _: &TaskFlowRef) -> Asked {
        Asked::NotLinked
    }
}

/// A report that is refused, once that is stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    /// The pull request.
    pub pr: PrKey,
    /// Its commit.
    pub commit: String,
    /// The steps that did not pass for it.
    pub missing: Vec<MissingStep>,
    /// Why it holds up nothing; none for one that stands.
    pub holds_nothing: Option<HoldsNothing>,
    at: i64,
}

impl Refused {
    /// What is said of its steps, in lines.
    pub fn lines(&self) -> Vec<String> {
        lines(&self.missing)
    }

    /// Whether it is of another branch than the task's, and nobody watches it.
    pub fn is_not_own(&self) -> bool {
        matches!(self.holds_nothing, Some(HoldsNothing::OtherBranch { .. }))
    }
}

/// What a report is judged as.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Judgement {
    /// Those that may be the task's.
    pub accepted: Vec<AcceptedPr>,
    /// Those that lack a step.
    pub refused: Vec<Refused>,
    /// Those of which it cannot be told, with what a report of them is refused with. [`run`] has none.
    pub unread: Vec<(PrKey, CoordinatorCallError)>,
}

/// Judges the pull requests `named` that `unit` reports or that are watched for its task. Those that are not the
/// task's to report are in neither list: one of an earlier part, and one that another coordinator watches.
/// Refused `pr_commit_unread` or `steps_unread` when it cannot be told. **Blocking.**
pub fn run(
    prs: &PrEnv<'_>,
    env: &QueueEnv<'_>,
    unit: &StoredUnit,
    named: &[PrKey],
) -> Result<Judgement, CoordinatorCallError> {
    let judged = look(prs, env, unit, named)?;
    match judged.unread.first() {
        Some((_, unread)) => Err(unread.clone()),
        None => Ok(judged),
    }
}

/// [`run`] that says of which it cannot be told, and is not refused for them. **Blocking.**
pub fn look(
    prs: &PrEnv<'_>,
    env: &QueueEnv<'_>,
    unit: &StoredUnit,
    named: &[PrKey],
) -> Result<Judgement, CoordinatorCallError> {
    let id = unit.record.id.as_str();
    let mut asked = Vec::new();
    for pr in named {
        if !in_earlier_part(env, id, &pr.0, pr.1)?
            && !watched_elsewhere(prs, unit, pr)?
            && !asked.contains(pr)
        {
            asked.push(pr.clone());
        }
    }
    let at = wall_ms();
    let accept = |commits: Vec<String>| Judgement {
        accepted: std::iter::zip(asked.clone(), commits)
            .map(|(pr, commit)| AcceptedPr { pr, commit, at })
            .collect(),
        ..Judgement::default()
    };
    let unread = || accept(vec![String::new(); asked.len()]);
    let task = env.queue.of_unit(id).map_err(internal)?;
    let flow = match &task {
        Some(task) => env.queue.flows().get(&task.task.id).map_err(internal)?,
        None => None,
    };
    let (Some(task), Some(flow)) = (task, flow) else {
        return Ok(unread());
    };
    if asked.is_empty() {
        return Ok(Judgement::default());
    }
    let bundle = TaskFlow::read(&flow.bundle)
        .map_err(|why| internal(format!("the task's flow cannot be read: {why}")))?;
    if !requires_steps(&bundle) {
        return Ok(unread());
    }
    let named = TaskFlowRef {
        task: TaskId::new(&task.task.id),
        digest: flow.digest.clone(),
    };
    // Neither needs the other, and the call has to end in time.
    let (reads, steps) = std::thread::scope(|scope| {
        let steps = scope.spawn(|| prs.facts.steps(&unit.daemon, &named));
        let reads = prs.facts.read(&unit.record.project, &asked, JUDGE_LIMIT);
        (reads, steps.join().unwrap_or(Asked::NoAnswer))
    });
    let commit = |read: &PrRead| match read {
        PrRead::Read { head, .. } => head.clone(),
        PrRead::Unreadable(_) => None,
    };
    if matches!(steps, Asked::TooOld | Asked::CannotTell) {
        let known = reads.iter().map(|read| commit(read).unwrap_or_default());
        return Ok(accept(known.collect()));
    }
    let mut judgement = Judgement::default();
    let mut all = Vec::new();
    for (pr, read) in std::iter::zip(&asked, &reads) {
        match commit(read) {
            Some(head) => all.push((pr, read, head)),
            None => judgement.unread.push((pr.clone(), commit_unread(pr, read))),
        }
    }
    let mut view = None;
    for (pr, read, head) in all {
        let accepted = AcceptedPr {
            pr: pr.clone(),
            commit: head.clone(),
            at,
        };
        let before = env.queue.steps().accepted(&task.task.id, pr);
        if before.map_err(internal)?.as_deref() == Some(head.as_str()) {
            judgement.accepted.push(accepted);
            continue;
        }
        if view.is_none() {
            view = Some(known_steps(env, &task, &flow, &steps)?);
        }
        let Some(Some(view)) = &view else {
            judgement.unread.push((pr.clone(), steps_unread()));
            continue;
        };
        let missing = missing(view, &pr.0, &head);
        if missing.is_empty() {
            judgement.accepted.push(accepted);
            continue;
        }
        if steps == Asked::NotLinked {
            // Old steps can prove that one passed, not that one did not.
            judgement.unread.push((pr.clone(), steps_unread()));
            continue;
        }
        judgement.refused.push(Refused {
            pr: pr.clone(),
            commit: head,
            missing,
            holds_nothing: over_already(prs, unit, pr, read)?,
            at,
        });
    }
    Ok(judgement)
}

/// The latest steps of `task` that are known, `asked` being what its daemon said now; none when nobody can tell.
fn known_steps(
    env: &QueueEnv<'_>,
    task: &StoredTask,
    flow: &StoredFlow,
    asked: &Asked,
) -> Result<Option<StepsView>, CoordinatorCallError> {
    let stored = env.queue.steps().get(&task.task.id).map_err(internal)?;
    let Asked::Steps(steps) = asked else {
        let stored = stored.filter(|_| *asked == Asked::NotLinked);
        return Ok(stored.map(|stored| stored.view));
    };
    let view = told_in(steps).and_then(|(report, told)| {
        // A later one came beside this answer.
        match stored.filter(|stored| stored.told >= told) {
            Some(stored) => Ok(stored.view),
            None => view_of(flow, &report),
        }
    });
    if let Err(error) = &view {
        tracing::warn!(task = task.task.id, %error, "a report was not judged");
    }
    Ok(view.ok())
}

/// Whether the monitor of `pr` is of another coordinator than that of `unit`.
fn watched_elsewhere(
    prs: &PrEnv<'_>,
    unit: &StoredUnit,
    (repository, number): &PrKey,
) -> Result<bool, CoordinatorCallError> {
    let open = prs.prs.open().map_err(internal)?;
    Ok(open.iter().any(|m| {
        m.project == unit.record.project
            && (&m.repository, &m.number) == (repository, number)
            && m.coordinator != unit.record.coordinator.as_str()
    }))
}

/// Why the refusal of `pr`, which `read` is of, holds up nothing by what was read; none when it may stand.
fn over_already(
    prs: &PrEnv<'_>,
    unit: &StoredUnit,
    pr: &PrKey,
    read: &PrRead,
) -> Result<Option<HoldsNothing>, CoordinatorCallError> {
    let PrRead::Read { state, branch, .. } = read else {
        return Ok(None);
    };
    let own = &unit.record.worktree;
    if branch.as_ref() != Some(own) && !reported_before(prs, unit, pr)? {
        return Ok(Some(HoldsNothing::OtherBranch {
            branches: vec![own.clone()],
        }));
    }
    Ok(match state {
        PrState::Open => None,
        PrState::Merged => Some(HoldsNothing::Merged),
        PrState::Closed => Some(HoldsNothing::Closed),
    })
}

/// Whether `pr` is linked to `unit` by a report, and not only monitored.
fn reported_before(
    prs: &PrEnv<'_>,
    unit: &StoredUnit,
    (repository, number): &PrKey,
) -> Result<bool, CoordinatorCallError> {
    let links = prs.prs.links().map_err(internal)?;
    let monitors = prs.prs.list(Some(unit.record.coordinator.as_str()));
    let monitors = monitors.map_err(internal)?;
    let mut mine = links
        .iter()
        .filter(|l| l.unit == unit.record.id.as_str() && !l.only_monitored);
    Ok(mine.any(|l| {
        monitors
            .iter()
            .any(|m| m.id == l.monitor && (&m.repository, &m.number) == (repository, number))
    }))
}

/// Stores each of `refused` that is the task's: it is only monitored, and its refusal stands unless it is over
/// already. Says in each why it holds up nothing.
pub fn refuse(
    prs: &PrEnv<'_>,
    env: &QueueEnv<'_>,
    unit: &StoredUnit,
    refused: &mut [Refused],
) -> Result<(), CoordinatorCallError> {
    let id = unit.record.id.as_str();
    let mut own: Vec<&mut Refused> = refused.iter_mut().filter(|one| !one.is_not_own()).collect();
    if own.is_empty() {
        return Ok(());
    }
    for one in &own {
        let coordinator = unit.record.coordinator.as_str();
        let (repository, number) = &one.pr;
        prs.prs
            .monitor_only(
                coordinator,
                &unit.record.project,
                repository,
                *number,
                id,
                prs.now,
            )
            .map_err(internal)?;
    }
    let (_, pointers, _) = change(env, &Projects::default(), None, |board| {
        let mut open = board.tasks.iter().filter(|t| t.is_open());
        let task = open.find(|t| t.unit.as_deref() == Some(id));
        let Some(task) = task.map(|t| t.task.id.clone()) else {
            return;
        };
        for one in own.iter_mut().filter(|one| one.holds_nothing.is_none()) {
            let standing = StandingRefusal {
                commit: one.commit.clone(),
                missing: one.missing.clone(),
                at: one.at,
            };
            let newer = board.refuse(&task, &one.pr, standing);
            one.holds_nothing = newer.map(|newer| HoldsNothing::Older {
                newer: pr_text(&newer),
            });
        }
    })?;
    env.outbox.park(env.now, pointers);
    Ok(())
}

/// Judges the one pull request `pr` of a `report_pr` or a `watch_pr`: it is refused with the missing steps, in
/// the words for `reader`, and that is stored. What is accepted of it.
pub fn one(
    prs: &PrEnv<'_>,
    env: &QueueEnv<'_>,
    unit: &StoredUnit,
    pr: &PrKey,
    reader: Reader,
) -> Result<Vec<AcceptedPr>, CoordinatorCallError> {
    let mut judged = run(prs, env, unit, std::slice::from_ref(pr))?;
    refuse(prs, env, unit, &mut judged.refused)?;
    match judged.refused.first() {
        Some(refused) => Err(refusal(STEPS_MISSING, text(env, unit, refused, reader)?)),
        None => Ok(judged.accepted),
    }
}

/// The refusal of `refused` in the words for `reader`.
fn text(
    env: &QueueEnv<'_>,
    unit: &StoredUnit,
    refused: &Refused,
    reader: Reader,
) -> Result<String, CoordinatorCallError> {
    let task = env.queue.of_unit(unit.record.id.as_str());
    let task = task.map_err(internal)?;
    let open = task.as_ref().and_then(|t| match &t.place {
        ItemState::Open(open) => Some(open.phase),
        ItemState::Ended(_) => None,
    });
    let phase = open.unwrap_or(Phase::Implement);
    let refused_report = RefusedReport {
        pr: &pr_text(&refused.pr),
        commit: &refused.commit,
        missing: &refused.missing,
        place: (phase.label(), phase > Phase::Implement),
        holds_nothing: refused.holds_nothing.as_ref(),
    };
    Ok(refused_report.text(reader))
}

fn commit_unread(pr: &PrKey, read: &PrRead) -> CoordinatorCallError {
    let why = match read {
        PrRead::Unreadable(reason) => format!(" ({})", reason.as_str()),
        PrRead::Read { .. } => String::new(),
    };
    refusal(
        "pr_commit_unread",
        format!(
            "the commit of pull request {} could not be read from GitHub{why}: nothing was reported. \
             No step is known to be missing. Report again in a minute",
            pr_text(pr)
        ),
    )
}

fn steps_unread() -> CoordinatorCallError {
    refusal(
        "steps_unread",
        "the worker's host did not say which steps of the task ran, or is not connected: nothing was \
         reported. No step is known to be missing. Report again in a minute; a coordinator does once \
         the worker is connected",
    )
}
