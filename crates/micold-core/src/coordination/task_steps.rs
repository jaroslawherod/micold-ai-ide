//! What ran of a task's flow (#3061, `specs/3061-visible-steps/contracts/steps.md`): what the flow
//! program's journal tells of it, how each step stands, and which required steps a commit still misses.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::task_flow::{
    document, FlowAction, FlowNames, TaskContext, TaskFlow, Unusable, CONTEXT_FORMAT,
};

pub use crate::platform::client_api::task_steps::{
    ActionState, ActionView, FoundResult, Heads, LeftOut, MissingStep, ReviewRounds, ShortStanding,
    ShortSteps, Standing, StepCommit, StepKnown, StepOutcome, StepPart, StepState, StepView,
    StepsView,
};

/// The most characters of a reason or of a value that leave the worker's pod.
pub const MOST_TEXT: usize = 1000;

/// The most bytes of a report between two processes of the runtime.
pub const MOST_REPORT: usize = 4 << 20;

/// The actions whose steps must have passed for a pull request's commit, in the order of the flow.
const CHECKED: [&str; 2] = ["check", "review"];
/// The format of the flow program's journal that this release reads.
const JOURNAL_FORMAT: u32 = CONTEXT_FORMAT;
/// What the journal names the flow before one is chosen.
const NO_FLOW: &str = "default";
/// The action that chooses the flow of a preset with named ones.
const CHOOSE_FLOW: &str = "choose-flow";
/// The columns in which a flow stands, in their order.
const COLUMNS: [&str; 4] = ["todo", "plan", "implement", "done"];

/// The step in hand.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CurrentStep {
    /// Its id.
    pub id: String,
    /// When it was given out, Unix seconds.
    pub since: f64,
    /// In `check` and `review` the commits it began with; none when Git could not tell.
    #[serde(default)]
    pub heads: Option<Heads>,
    /// Whether no file was uncommitted then.
    #[serde(default)]
    pub clean: bool,
}

/// The last result of a step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepResult {
    /// How it ended.
    pub result: StepOutcome,
    /// When, Unix milliseconds; none for a result from before times were kept.
    pub at: Option<u64>,
    /// The reason in a form to translate.
    pub code: Option<String>,
    /// What `code` is about.
    pub value: Option<String>,
    /// The reason as text.
    pub reason: Option<String>,
    /// Whether `reason` or `value` was longer.
    #[serde(default)]
    pub cut: bool,
    /// In `check` and `review` the commits it is about; none when Git could not tell.
    #[serde(default)]
    pub heads: Option<Heads>,
    /// Whether no file was uncommitted then.
    #[serde(default)]
    pub clean: bool,
    /// In `check` and `review` what was found for the latest sets of commits, the newest last.
    #[serde(default)]
    pub found: Vec<FoundResult>,
}

/// All that leaves the worker's pod about its steps. The default is a task of which nothing ran.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct StepsReport {
    /// When the journal was made, Unix milliseconds; 0 without one.
    pub began: u64,
    /// How often it was written.
    pub changes: u64,
    /// The column the flow stands in; empty without a journal.
    pub column: String,
    /// The action of a return.
    pub returned: Option<String>,
    /// Whether a task of the fast path went back to Plan.
    pub planned: bool,
    /// The step in hand.
    pub current: Option<CurrentStep>,
    /// The step at which the flow waits for the coordinator's answer.
    pub stopped: Option<String>,
    /// By step, the failed attempts in this visit of the column.
    pub attempts: BTreeMap<String, u32>,
    /// By step, its last result.
    pub results: BTreeMap<String, StepResult>,
    /// The name of the task's flow, once it is chosen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flow: Option<String>,
    /// By review step, its verdicts over all visits.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub rounds: BTreeMap<String, ReviewRounds>,
}

impl StepsReport {
    /// What the journal of the flow program tells. One from before it kept results is unusable.
    pub fn from_journal(text: &str) -> Result<Self, Unusable> {
        let mut journal = document(text, JOURNAL_FORMAT)?;
        // `stop` has the end of a command's output beside the id; nothing but the id leaves the pod.
        let stopped = journal.pointer_mut("/stop/id").map(Value::take);
        journal["stopped"] = stopped.unwrap_or_default();
        Self::of(journal)
    }

    /// The report in `text`, as another process of the runtime wrote it.
    pub fn read(text: &str) -> Result<Self, Unusable> {
        within_limit(text)?;
        let report = serde_json::from_str(text)
            .map_err(|_| Unusable::Malformed("it is no JSON".to_owned()))?;
        Self::of(report)
    }

    /// The report as [`Self::read`] reads it. One that is too long is unusable.
    pub fn write(&self) -> Result<String, Unusable> {
        let text =
            serde_json::to_string(self).map_err(|error| Unusable::Malformed(error.to_string()))?;
        within_limit(&text)?;
        Ok(text)
    }

    fn of(report: Value) -> Result<Self, Unusable> {
        let mut report: Self = serde_json::from_value(report)
            .map_err(|error| Unusable::Malformed(error.to_string()))?;
        report.flow.take_if(|flow| flow == NO_FLOW);
        for result in report.results.values_mut() {
            result.cut |= cut(&mut result.reason) | cut(&mut result.value);
            for found in &mut result.found {
                found.cut |= cut(&mut found.reason) | cut(&mut found.value);
            }
        }
        Ok(report)
    }
}

fn within_limit(report: &str) -> Result<(), Unusable> {
    if report.len() > MOST_REPORT {
        let why = format!("its report is over {} MiB", MOST_REPORT >> 20);
        return Err(Unusable::Malformed(why));
    }
    Ok(())
}

/// Shorten `text` to [`MOST_TEXT`] characters; whether it was longer.
fn cut(text: &mut Option<String>) -> bool {
    let Some(text) = text else { return false };
    let end = text.char_indices().nth(MOST_TEXT).map(|(end, _)| end);
    if let Some(end) = end {
        text.truncate(end);
    }
    end.is_some()
}

/// What a view needs of a step of the stored flow.
#[derive(Deserialize)]
struct FlowStep {
    id: String,
    name: String,
    kind: String,
    part: StepPart,
    #[serde(default)]
    when: Condition,
}

#[derive(Default, Deserialize)]
struct Condition {
    #[serde(default)]
    flow: Option<FlowNames>,
}

/// Why the flow of a task leaves a step out, under a preset with named flows: the step is for some of
/// them, and the task's is another or not chosen yet.
fn of_another_flow(
    flows: &[String],
    chosen: Option<&str>,
    step: Option<FlowNames>,
) -> Option<LeftOut> {
    let named = FlowNames::of(step);
    if flows.is_empty() || named.is_empty() {
        return None;
    }
    match chosen {
        None => Some(LeftOut::NoFlowYet),
        Some(chosen) => (!named.iter().any(|one| one == chosen)).then_some(LeftOut::OtherFlow),
    }
}

/// Every action and step of `flow` with its state (data-model.md, *State of a step*). An error is a flow
/// whose steps this release cannot read.
pub fn view(
    flow: &TaskFlow,
    context: &TaskContext,
    report: &StepsReport,
) -> Result<StepsView, Unusable> {
    let actions = flow
        .actions
        .iter()
        .map(|action| action_view(&flow.flows, action, context, report))
        .collect::<Result<Vec<_>, _>>()?;
    let current = report.current.as_ref().map(|current| (&current.id, false));
    let standing = current
        .or(report.stopped.as_ref().map(|id| (id, true)))
        .and_then(|(id, stopped)| standing(&actions, id, stopped));
    let chosen = report.flow.clone().filter(|_| !flow.flows.is_empty());
    Ok(StepsView {
        standing,
        actions,
        flow: chosen,
        flows: !flow.flows.is_empty(),
        rounds: report.rounds.clone(),
        earlier: BTreeMap::new(),
    })
}

fn standing(actions: &[ActionView], id: &str, stopped: bool) -> Option<Standing> {
    actions.iter().find_map(|action| {
        let step = action.steps.iter().find(|step| step.id == id)?;
        Some(Standing {
            action: action.action.clone(),
            step: step.id.clone(),
            name: step.name.clone(),
            stopped,
        })
    })
}

fn action_view(
    flows: &[String],
    action: &FlowAction,
    context: &TaskContext,
    report: &StepsReport,
) -> Result<ActionView, Unusable> {
    let mut steps = action
        .steps
        .iter()
        .map(FlowStep::deserialize)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| Unusable::Malformed(format!("a step of {}: {error}", action.action)))?;
    let left_out = left_out(action, context, report);
    let of_the_flow: Vec<Option<LeftOut>> = steps
        .iter_mut()
        .map(|step| of_another_flow(flows, report.flow.as_deref(), step.when.flow.take()))
        .collect();
    let replaced_by = steps.iter().zip(&of_the_flow).find(|(step, other)| {
        let last = report.results.get(&step.id);
        other.is_none()
            && step.part == StepPart::Replace
            && last.is_some_and(|one| one.result == StepOutcome::Passed)
    });
    let steps: Vec<StepView> = steps
        .iter()
        .zip(&of_the_flow)
        .map(|(step, other)| {
            let by = replaced_by
                .filter(|_| step.part == StepPart::Default)
                .map(|(by, _)| by);
            let mut view = step_view(step, by, left_out, report);
            if let Some(why) = *other {
                view = StepView {
                    state: StepState::LeftOut { why },
                    at: None,
                    code: None,
                    value: None,
                    reason: None,
                    cut: false,
                    commits: vec![],
                    clean: false,
                    found: vec![],
                    attempts: 0,
                    ..view
                };
            }
            view
        })
        .collect();
    let gone_through = |step: &StepView| !matches!(step.state, StepState::LeftOut { .. });
    let state = match (&action.skipped, left_out) {
        (Some(reason), _) => ActionState::Skipped {
            reason: reason.clone(),
        },
        _ if steps.is_empty() => ActionState::NothingToDo,
        _ if steps.iter().any(gone_through) => ActionState::Runs,
        (_, why) => why
            .or(of_the_flow.first().copied().flatten())
            .map_or(ActionState::Runs, |why| ActionState::LeftOut { why }),
    };
    Ok(ActionView {
        action: action.action.clone(),
        column: action.column.clone(),
        state,
        steps,
    })
}

/// Why the steps of `action` that have no result will get none in this visit of the column.
fn left_out(action: &FlowAction, context: &TaskContext, report: &StepsReport) -> Option<LeftOut> {
    if action.column == "plan" && context.fast_path && !report.planned {
        return Some(LeftOut::FastPath);
    }
    let only_when_back = match action.action.as_str() {
        "on-red" => Some(LeftOut::Red),
        "on-changes" => Some(LeftOut::Changes),
        "on-conflict" => Some(LeftOut::Conflict),
        _ => None,
    };
    if only_when_back.is_some() && report.returned.as_ref() != Some(&action.action) {
        return only_when_back;
    }
    let place = |column: &str| COLUMNS.iter().position(|one| *one == column);
    let passed_by = place(&action.column)? < place(&report.column)?;
    passed_by.then_some(LeftOut::PassedBy)
}

fn step_view(
    step: &FlowStep,
    replaced_by: Option<&FlowStep>,
    left_out: Option<LeftOut>,
    report: &StepsReport,
) -> StepView {
    let last = report.results.get(&step.id);
    let mut view = StepView {
        id: step.id.clone(),
        name: step.name.clone(),
        kind: step.kind.clone(),
        part: step.part,
        state: left_out.map_or(StepState::NotReached, |why| StepState::LeftOut { why }),
        at: None,
        attempts: report.attempts.get(&step.id).copied().unwrap_or(0),
        code: None,
        value: None,
        reason: None,
        cut: false,
        commits: vec![],
        clean: false,
        found: last.map(|one| one.found.clone()).unwrap_or_default(),
    };
    if let Some(current) = report.current.as_ref().filter(|one| one.id == step.id) {
        view.state = StepState::UnderWay;
        view.at = Some(milliseconds(current.since));
        view.commits = commits(current.heads.as_ref());
        view.clean = current.clean;
    } else if let Some(other) = replaced_by {
        // The flow program says it at the next step it gives; until then it is known all the same.
        let of = report.results.get(&other.id);
        view.state = StepState::DidNotApply;
        view.at = of.and_then(|one| one.at);
        view.code = Some("replaced".to_owned());
        view.value = Some(other.id.clone());
        view.reason = Some(format!("{} takes its place", other.id));
        view.commits = commits(of.and_then(|one| one.heads.as_ref()));
        view.clean = of.is_some_and(|one| one.clean);
    } else if let Some(last) = last {
        view.state = match last.result {
            StepOutcome::Passed => StepState::Passed,
            StepOutcome::Failed => StepState::Failed,
            StepOutcome::Stopped => StepState::Stopped,
            StepOutcome::DidNotApply => StepState::DidNotApply,
        };
        view.at = last.at;
        view.code.clone_from(&last.code);
        view.value.clone_from(&last.value);
        view.reason.clone_from(&last.reason);
        view.cut = last.cut;
        view.commits = commits(last.heads.as_ref());
        view.clean = last.clean;
    }
    view
}

/// Unix milliseconds of the flow program's clock, which counts seconds.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn milliseconds(seconds: f64) -> u64 {
    // A cast of a float stops at the ends of the type.
    (seconds * 1000.0) as u64
}

fn commits(heads: Option<&Heads>) -> Vec<StepCommit> {
    heads
        .into_iter()
        .flatten()
        .map(|(repository, commit)| StepCommit {
            repository: repository.clone(),
            commit: commit.clone(),
        })
        .collect()
}

/// Whether a report of a task that follows `flow` can miss a step at all: it has one in `check` or `review`.
pub fn requires_steps(flow: &TaskFlow) -> bool {
    flow.actions
        .iter()
        .any(|action| CHECKED.contains(&action.action.as_str()) && !action.steps.is_empty())
}

/// The required steps that did not pass for `commit` of `repository` (contracts/steps.md, *The rule*).
#[must_use]
pub fn missing(view: &StepsView, repository: &str, commit: &str) -> Vec<MissingStep> {
    let checked = |action: &&ActionView| CHECKED.contains(&action.action.as_str());
    let required = view
        .actions
        .iter()
        .filter(checked)
        .flat_map(|action| missing_of(action, repository, commit));
    // Without a flow no step of one is required, so the choice itself is.
    let unchosen = view.flows && view.flow.is_none();
    let choice = view
        .actions
        .iter()
        .filter(|action| unchosen && action.action == CHOOSE_FLOW)
        .flat_map(|action| {
            action.steps.iter().map(|step| MissingStep {
                action: action.action.clone(),
                id: step.id.clone(),
                name: step.name.clone(),
                known: StepKnown::NeverRan,
            })
        });
    choice.chain(required).collect()
}

fn missing_of(action: &ActionView, repository: &str, commit: &str) -> Vec<MissingStep> {
    let found = |step: &StepView| {
        found_for(step, repository, commit)
            .is_some_and(|one| matches!(one.result, StepOutcome::Passed | StepOutcome::DidNotApply))
    };
    let steps = || {
        let of_the_task = |step: &&StepView| !step.state.of_no_flow_of_the_task();
        action.steps.iter().filter(of_the_task)
    };
    // Whether a step in the place of the default one passed, or has yet to say whether it applies.
    let replaced = steps().any(|step| {
        step.part == StepPart::Replace
            && found_for(step, repository, commit)
                .is_none_or(|one| one.result != StepOutcome::DidNotApply)
    });
    steps()
        .filter(|step| !found(step) && !(replaced && step.part == StepPart::Default))
        .map(|step| MissingStep {
            action: action.action.clone(),
            id: step.id.clone(),
            name: step.name.clone(),
            known: known(step, repository, commit),
        })
        .collect()
}

/// The newest result that was found for `commit` of `repository`.
fn found_for<'a>(step: &'a StepView, repository: &str, commit: &str) -> Option<&'a FoundResult> {
    let of = |one: &&FoundResult| one.heads.get(repository).is_some_and(|head| head == commit);
    step.found.iter().rev().find(of)
}

fn known(step: &StepView, repository: &str, commit: &str) -> StepKnown {
    if step.state == StepState::UnderWay {
        return StepKnown::UnderWay;
    }
    let (result, (code, value, reason, cut), of) = match found_for(step, repository, commit) {
        Some(found) => {
            let (code, value) = (found.code.clone(), found.value.clone());
            let why = (code, value, found.reason.clone(), found.cut);
            (found.result, why, Some(commit.to_owned()))
        }
        None => {
            let result = match step.state {
                StepState::Passed => StepOutcome::Passed,
                StepState::Failed => StepOutcome::Failed,
                StepState::Stopped => StepOutcome::Stopped,
                StepState::DidNotApply => StepOutcome::DidNotApply,
                StepState::UnderWay | StepState::NotReached | StepState::LeftOut { .. } => {
                    return StepKnown::NeverRan
                }
            };
            let of = step.commits.iter().find(|one| one.repository == repository);
            let of = of.map(|one| one.commit.clone());
            let (code, value) = (step.code.clone(), step.value.clone());
            (result, (code, value, step.reason.clone(), step.cut), of)
        }
    };
    match result {
        StepOutcome::Failed => StepKnown::Failed {
            code,
            value,
            reason,
            cut,
            commit: of,
        },
        StepOutcome::Stopped => StepKnown::Stopped {
            code,
            value,
            reason,
            cut,
            commit: of,
        },
        _ if !step.clean && of.as_deref() == Some(commit) => StepKnown::Uncommitted { result },
        _ => StepKnown::OtherCommit { result, commit: of },
    }
}

mod words;
pub use words::{lines, HoldsNothing, Reader, RefusedReport};

#[cfg(test)]
mod tests;
