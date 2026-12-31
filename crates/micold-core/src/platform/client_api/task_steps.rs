//! What a client is told of the steps of a task's flow (#3061): each step and action with its
//! state, and the required steps that a report lacks. `coordination::task_steps` makes them.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Commit by the label of its repository.
pub type Heads = BTreeMap<String, String>;

/// How a step ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StepOutcome {
    /// It passed.
    Passed,
    /// It said no, or did not come to its end.
    Failed,
    /// The flow stopped at it until the coordinator answers.
    Stopped,
    /// Its conditions did not match, or another step took its place.
    #[serde(alias = "did not apply")]
    DidNotApply,
}

/// The last result of a step for one set of commits, with nothing uncommitted beside them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoundResult {
    /// How it ended.
    pub result: StepOutcome,
    /// When, Unix milliseconds; none for a result from before times were kept.
    pub at: Option<u64>,
    /// The commits.
    pub heads: Heads,
    /// Why, in a form to translate.
    #[serde(default)]
    pub code: Option<String>,
    /// What `code` is about.
    #[serde(default)]
    pub value: Option<String>,
    /// Why, as text.
    pub reason: Option<String>,
    /// Whether `reason` or `value` was longer.
    #[serde(default)]
    pub cut: bool,
}

/// Why a step or an action is not gone through.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LeftOut {
    /// The task is on the fast path, which has no Plan.
    FastPath,
    /// Only for a task that came back with failed checks.
    Red,
    /// Only for a task that came back with changes asked for.
    Changes,
    /// Only for a task that came back with a conflict.
    Conflict,
    /// The worker went on without it, or its record of it is lost.
    PassedBy,
    /// Only for another flow of the preset than the task's.
    OtherFlow,
    /// Only for some flows of the preset, and the task's is not chosen yet.
    NoFlowYet,
}

/// How a step stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum StepState {
    /// It is the step in hand.
    UnderWay,
    /// Its last result stopped the flow.
    Stopped,
    /// It passed last.
    Passed,
    /// It failed last.
    Failed,
    /// It did not apply last.
    DidNotApply,
    /// The task does not go through it.
    LeftOut {
        /// Why.
        why: LeftOut,
    },
    /// The flow did not come to it yet.
    NotReached,
}

impl StepState {
    /// Whether the step is left out because of the task's flow.
    #[must_use]
    pub fn of_no_flow_of_the_task(self) -> bool {
        let why = |why| matches!(why, LeftOut::OtherFlow | LeftOut::NoFlowYet);
        matches!(self, Self::LeftOut { why: one } if why(one))
    }
}

/// How an action stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ActionState {
    /// Its steps say how far it is.
    Runs,
    /// The project skips it; the steps before and after it run.
    Skipped {
        /// The project's reason.
        reason: String,
    },
    /// The task goes through none of its steps.
    LeftOut {
        /// Why.
        why: LeftOut,
    },
    /// It has no step.
    NothingToDo,
}

/// Where a step stands in its action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StepPart {
    /// The project put it before the action.
    Before,
    /// The action's own step.
    Default,
    /// It takes the place of the action's own step.
    Replace,
    /// The project put it after the action.
    After,
}

/// The commit of one repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StepCommit {
    /// The repository's label in the project.
    pub repository: String,
    /// The commit.
    pub commit: String,
}

/// One step of the flow with what is known of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StepView {
    /// Its id in the flow.
    pub id: String,
    /// Its name.
    pub name: String,
    /// `prompt`, `skill`, `command` or `review`.
    pub kind: String,
    /// Where it stands in its action.
    pub part: StepPart,
    /// How it stands.
    pub state: StepState,
    /// When it came to that, Unix milliseconds.
    pub at: Option<u64>,
    /// The failed attempts in this visit of its column.
    pub attempts: u32,
    /// The reason in a form to translate.
    pub code: Option<String>,
    /// What `code` is about.
    pub value: Option<String>,
    /// The reason as text.
    pub reason: Option<String>,
    /// Whether `reason` or `value` was longer.
    pub cut: bool,
    /// In `check` and `review` the commits it is about.
    pub commits: Vec<StepCommit>,
    /// Whether no file was uncommitted then.
    pub clean: bool,
    /// What was found for the latest sets of commits, the newest last: for [`missing`](crate::coordination::task_steps::missing), not for a client.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(skip)]
    pub found: Vec<FoundResult>,
}

/// One action of the flow with its steps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ActionView {
    /// Its name.
    pub action: String,
    /// Its column on the board.
    pub column: String,
    /// How it stands.
    pub state: ActionState,
    /// Its steps in their order.
    pub steps: Vec<StepView>,
}

/// The step at which a flow stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Standing {
    /// Its action.
    pub action: String,
    /// Its id.
    pub step: String,
    /// Its name.
    pub name: String,
    /// Whether the flow stopped there until the coordinator answers.
    pub stopped: bool,
}

/// The verdicts of one review.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReviewRounds {
    /// Those that found nothing to change.
    pub clean: u32,
    /// Those that asked for changes.
    pub changes: u32,
}

/// A task's own flow with how far it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StepsView {
    /// The step in hand, or the one the flow stopped at.
    pub standing: Option<Standing>,
    /// Every action in the order of the flow.
    pub actions: Vec<ActionView>,
    /// The task's flow by name, under a preset with named flows; none before it is chosen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flow: Option<String>,
    /// Whether the preset has named flows.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flows: bool,
    /// By review step, its verdicts over all visits and starts of the task.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub rounds: BTreeMap<String, ReviewRounds>,
    /// Those of `rounds` that an earlier journal or start had: not for a client.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[schemars(skip)]
    pub earlier: BTreeMap<String, ReviewRounds>,
}

/// The step at which a flow stands, as a card names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ShortStanding {
    /// Which it is.
    #[serde(flatten)]
    pub at: Standing,
    /// Why the flow stopped there, in a form to translate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    /// What `code` is about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    /// Why the flow stopped there, as text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Whether `reason` or `value` was longer.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cut: bool,
}

/// A [`StepsView`] in one line, for the board.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ShortSteps {
    /// The step in hand, or the one the flow stopped at.
    pub standing: Option<ShortStanding>,
    /// The task's flow by name, when it is chosen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flow: Option<String>,
    /// How many steps passed last.
    pub passed: u32,
    /// How many there are, without those that the task does not go through.
    pub total: u32,
}

impl StepsView {
    /// The view in one line.
    #[must_use]
    pub fn short(&self) -> ShortSteps {
        let steps = || self.actions.iter().flat_map(|action| &action.steps);
        let count = |of: fn(&StepState) -> bool| {
            u32::try_from(steps().filter(|step| of(&step.state)).count()).unwrap_or(u32::MAX)
        };
        let standing = self.standing.as_ref().map(|at| {
            let why = steps().find(|step| at.stopped && step.id == at.step);
            ShortStanding {
                at: at.clone(),
                code: why.and_then(|step| step.code.clone()),
                value: why.and_then(|step| step.value.clone()),
                reason: why.and_then(|step| step.reason.clone()),
                cut: why.is_some_and(|step| step.cut),
            }
        });
        ShortSteps {
            standing,
            flow: self.flow.clone(),
            passed: count(|state| *state == StepState::Passed),
            total: count(|state| !matches!(state, StepState::LeftOut { .. })),
        }
    }

    /// Adds the review rounds that an earlier journal or start had: `before` is the task's last stored
    /// view, `same_journal` whether it was read from the journal that this one was read from.
    pub fn carry_rounds(&mut self, before: &Self, same_journal: bool) {
        let earlier = if same_journal {
            &before.earlier
        } else {
            &before.rounds
        };
        for (step, had) in earlier {
            let now = self.rounds.entry(step.clone()).or_default();
            now.clean = now.clean.saturating_add(had.clean);
            now.changes = now.changes.saturating_add(had.changes);
        }
        self.earlier.clone_from(earlier);
    }

    /// The view as a client gets it: without what was found for earlier commits, without the steps of
    /// other flows, and without an action of which only such steps there were.
    #[must_use]
    pub fn for_client(mut self) -> Self {
        let of_the_flow = |step: &StepView| !step.state.of_no_flow_of_the_task();
        self.actions.retain_mut(|action| {
            let had = !action.steps.is_empty();
            action.steps.retain(of_the_flow);
            !had || !action.steps.is_empty()
        });
        self.earlier.clear();
        let steps = self.actions.iter_mut().flat_map(|action| &mut action.steps);
        steps.for_each(|step| step.found.clear());
        self
    }
}

/// What is known of a required step that did not pass for a commit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum StepKnown {
    /// It never ran.
    NeverRan,
    /// It is the step in hand.
    UnderWay,
    /// It failed.
    Failed {
        /// Why, in a form to translate.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        code: Option<String>,
        /// What `code` is about.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value: Option<String>,
        /// Why, as text.
        reason: Option<String>,
        /// Whether `reason` or `value` was longer.
        cut: bool,
        /// For which commit, when that is known.
        commit: Option<String>,
    },
    /// The flow stopped at it.
    Stopped {
        /// Why, in a form to translate.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        code: Option<String>,
        /// What `code` is about.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value: Option<String>,
        /// Why, as text.
        reason: Option<String>,
        /// Whether `reason` or `value` was longer.
        cut: bool,
        /// For which commit, when that is known.
        commit: Option<String>,
    },
    /// It passed, or did not apply, for another commit.
    OtherCommit {
        /// Which of the two.
        result: StepOutcome,
        /// Which commit, when that is known.
        commit: Option<String>,
    },
    /// It passed, or did not apply, beside files that were not committed.
    Uncommitted {
        /// Which of the two.
        result: StepOutcome,
    },
}

/// A required step that did not pass for a commit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MissingStep {
    /// Its action.
    pub action: String,
    /// Its id.
    pub id: String,
    /// Its name.
    pub name: String,
    /// What is known of it.
    pub known: StepKnown,
}
