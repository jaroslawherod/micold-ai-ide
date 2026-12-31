//! The combined flow of a project as its settings show it (#3061 US3, FR-019 to FR-022): each action
//! with its steps, or every mistake in the project's files, or why they could not be read.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::flow_refusal::{FlowMistake, FlowRefusal, FlowUnread};
use super::task_steps::StepPart;

/// The form of a project's `.micold/prompts/worker.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PromptForm {
    /// The project has none.
    None,
    /// It goes behind the runtime's text.
    Addition,
    /// It takes the place of the runtime's text.
    Replacement,
}

/// What the next task of a project runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProjectFlow {
    /// The flow that its files combine to.
    Combined {
        /// The commit of the default branch they were read from.
        commit: String,
        /// The label of the harness repository, whose files these are.
        repository: String,
        /// Whether it has flow files of its own; without them the light preset is the flow.
        has_files: bool,
        /// What its `.micold/prompts/worker.md` does to the worker's instructions.
        worker_prompt: PromptForm,
        /// The names of the preset's flows; empty for a preset with the one flow.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        flows: Vec<String>,
        /// Every action in the order of the flow.
        actions: Vec<ProjectFlowAction>,
        /// What `micold-flow check` warns of, in its words.
        warnings: Vec<String>,
    },
    /// Its files have mistakes, so there is no flow.
    Mistakes {
        /// The commit of the default branch they were read from.
        commit: String,
        /// Them, as a refused start keeps them.
        mistakes: Vec<FlowMistake>,
        /// How many there are beside them.
        #[serde(default, skip_serializing_if = "none")]
        more: u32,
    },
    /// What is needed could not be read or checked: no mistake of the project's is known.
    Unreadable {
        /// What stood in the way.
        reason: FlowUnread,
        /// What could not be read, and the answer to it.
        detail: String,
    },
}

#[allow(clippy::trivially_copy_pass_by_ref)] // What serde calls.
fn none(more: &u32) -> bool {
    *more == 0
}

/// One action of a project's flow.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectFlowAction {
    /// Its name.
    pub action: String,
    /// The column it belongs to, as a task's `phase` is written.
    pub column: String,
    /// The project's reason, when it skips the action; the steps before and after it still run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skipped: Option<String>,
    /// Its steps in the order they run.
    pub steps: Vec<ProjectFlowStep>,
}

/// Which files a step is from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FlowLayer {
    /// The flow framework of this release.
    Framework,
    /// The preset.
    Preset,
    /// The project's own files.
    Project,
}

/// One step of an action, with the conditions on which it runs: each empty one always holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectFlowStep {
    /// Its id in the flow.
    pub id: String,
    /// Its name.
    pub name: String,
    /// `prompt`, `skill`, `command` or `review`.
    pub kind: String,
    /// Which files it is from.
    pub layer: FlowLayer,
    /// Where it stands in its action.
    pub part: StepPart,
    /// It runs when a changed file matches one of these.
    pub paths: Vec<String>,
    /// It runs when the issue has one of these labels.
    pub labels: Vec<String>,
    /// It runs when the task's flow is one of these.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flow: Vec<String>,
}

/// What refuses a start of a task refuses the flow in the settings too.
impl From<FlowRefusal> for ProjectFlow {
    fn from(refused: FlowRefusal) -> Self {
        match refused {
            FlowRefusal::Mistakes {
                commit,
                mistakes,
                more,
            } => Self::Mistakes {
                commit,
                mistakes,
                more,
            },
            FlowRefusal::Unreadable { reason, detail } => Self::Unreadable { reason, detail },
            // Only a worker says this, of a task's issue: no reading of the files ends in it.
            FlowRefusal::NotReady { missing } => Self::Unreadable {
                reason: FlowUnread::CheckFailed,
                detail: missing.join("; "),
            },
        }
    }
}
