//! The combined flow of a task and the facts of the task it goes with (#3060,
//! `specs/3060-project-flows/contracts/bundle.md`): what `micold-flow combine` wrote and what the runner
//! in the worker reads. Both are stored and passed on as the texts they are; these types read them.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::platform::protocol::hashing::sha256_hex;

/// The newest format of a bundle and of a context that this release reads. It reads every earlier one.
pub const FORMAT: u32 = 1;

/// Why a stored flow or its facts cannot be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unusable {
    /// It has a format that a newer release writes.
    Format {
        /// Its format.
        format: u64,
        /// The release that wrote it, when it says so.
        release: Option<String>,
    },
    /// It is not the document of its format; the text names no content.
    Malformed(String),
}

impl std::fmt::Display for Unusable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Format { format, release } => {
                write!(
                    f,
                    "it has format {format}, this release reads up to {FORMAT}"
                )?;
                release
                    .as_ref()
                    .map_or(Ok(()), |release| write!(f, "; release {release} wrote it"))
            }
            Self::Malformed(why) => write!(f, "{why}"),
        }
    }
}

/// The form of a project's `.micold/prompts/worker.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PromptForm {
    /// The project has none.
    None,
    /// It goes behind the runtime's text.
    Addition,
    /// It takes the place of the runtime's text.
    Replacement,
}

/// A project's text for its workers; its placeholders are not filled.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerPrompt {
    /// What it is for.
    pub form: PromptForm,
    /// The text, empty without one.
    pub text: String,
}

/// One action of the flow, in the order the flow runs them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FlowAction {
    /// Its name.
    pub action: String,
    /// The column of the board it belongs to.
    pub column: String,
    /// Why the project skips it.
    pub skipped: Option<String>,
    /// Its steps, for the runner.
    pub steps: Vec<Value>,
}

/// A file of the frozen folder: its text, or its bytes when it is no UTF-8.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrozenFile {
    /// The content.
    #[serde(flatten)]
    pub content: FrozenContent,
    /// Whether it can be executed.
    pub executable: bool,
}

/// What a [`FrozenFile`] holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FrozenContent {
    /// As text.
    Text(String),
    /// In base64.
    Base64(String),
}

/// The combined flow of a task: it does not change after it was stored.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TaskFlow {
    /// The format of the document.
    pub format: u32,
    /// The major version of the flow framework.
    pub framework: u32,
    /// The release of Micold whose framework wrote it: for people and messages, nothing follows from it.
    pub release: String,
    /// The commit every file of the project was read from.
    pub commit: Option<String>,
    /// The preset under the project's own layer.
    pub preset: String,
    /// The project's text for its workers.
    pub worker_prompt: WorkerPrompt,
    /// The table of the actions that the worker reads, Markdown.
    pub index: String,
    /// The actions.
    pub actions: Vec<FlowAction>,
    /// The steps that run as an agent: the JSON text for `--agents`, to be passed on byte for byte.
    pub agents: String,
    /// The MCP servers that the steps name, under the names they have in the worker.
    pub mcp: BTreeMap<String, Value>,
    /// The frozen folder, by relative path.
    pub files: BTreeMap<String, FrozenFile>,
    /// What stops nothing.
    pub warnings: Vec<String>,
}

/// `text` as JSON of a format this release reads.
pub(super) fn document(text: &str) -> Result<Value, Unusable> {
    let value: Value =
        serde_json::from_str(text).map_err(|_| Unusable::Malformed("it is no JSON".to_owned()))?;
    match value["format"].as_u64() {
        Some(format) if (1..=u64::from(FORMAT)).contains(&format) => Ok(value),
        Some(format) => Err(Unusable::Format {
            format,
            release: value["release"].as_str().map(str::to_owned),
        }),
        None => Err(Unusable::Malformed("it states no format".to_owned())),
    }
}

/// Whether a file of the frozen folder stays in it.
fn stays_inside(path: &str) -> bool {
    !path.contains(['\\', '\0']) && path.split('/').all(|part| !matches!(part, "" | "." | ".."))
}

impl TaskFlow {
    /// The flow in `text`, of any format up to [`FORMAT`].
    pub fn read(text: &str) -> Result<Self, Unusable> {
        let flow: Self = serde_json::from_value(document(text)?)
            .map_err(|error| Unusable::Malformed(error.to_string()))?;
        match flow.files.keys().find(|path| !stays_inside(path)) {
            Some(path) => Err(Unusable::Malformed(format!(
                "the file {path:?} is outside the frozen folder"
            ))),
            None => Ok(flow),
        }
    }
}

/// The issue of a task, by the repository's name on GitHub.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextIssue {
    /// `owner/name`.
    pub repository: String,
    /// Its number.
    pub number: u64,
}

/// A repository of a task's project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextRepository {
    /// Its label in the project.
    pub label: String,
    /// Its default branch.
    pub base: String,
    /// Whether the project's flow is read from it.
    pub harness: bool,
}

/// The facts of a task at its start, for the conditions and variables of its steps. They are stored
/// with the flow and do not change either.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskContext {
    /// The format of the document.
    pub format: u32,
    /// The task's id.
    pub task: String,
    /// Which start of the task this is, from 1.
    pub start: i64,
    /// Its issue.
    pub issue: Option<ContextIssue>,
    /// The labels the issue had; empty without one.
    pub labels: Vec<String>,
    /// Whether the board let it skip Plan.
    pub fast_path: bool,
    /// The repositories of its project.
    pub repositories: Vec<ContextRepository>,
}

impl TaskContext {
    /// The facts in `text`, of any format up to [`FORMAT`].
    pub fn read(text: &str) -> Result<Self, Unusable> {
        serde_json::from_value(document(text)?)
            .map_err(|error| Unusable::Malformed(error.to_string()))
    }
}

/// What names a flow with the facts of one start: the SHA-256 of both texts, one behind the other.
#[must_use]
pub fn digest(bundle: &str, context: &str) -> String {
    sha256_hex([bundle, context].concat().as_bytes())
}
