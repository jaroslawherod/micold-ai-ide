//! What the session service asks of whoever keeps the flows of the tasks (#3060,
//! `specs/3060-project-flows/contracts/runtime.md`). `coordination/task_flows.rs` answers it, and
//! [`super::runtime`] hands it over, so that no code here knows what a flow is.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use micold_core::platform::protocol::messages::TaskFlowRef;
use micold_core::platform::token_use::{Owner, Source};

/// A launch of a worker's session.
#[derive(Debug, Clone, Copy)]
pub struct FlowLaunch<'a> {
    /// Its id, another one for each launch.
    pub id: &'a str,
    /// The folder the session runs in.
    pub workspace: &'a Path,
    /// The label and the folder of each repository, when there are several; none when `workspace` is
    /// the only one.
    pub worktrees: &'a [(String, PathBuf)],
    /// The project's name.
    pub project: Option<&'a str>,
    /// Whether the worker fixes failed checks and conflicts without asking (#3072); none is yes.
    pub auto_fix: Option<bool>,
    /// The implementation rules of its project (#3160).
    pub rules: Option<&'a str>,
}

/// What a flow adds to a launch.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LaunchParts {
    /// The worker's instructions, whole.
    pub prompt: String,
    /// `prompt` in its pieces, each with the source that wrote it (#3141).
    pub prompt_pieces: Vec<(Owner, String)>,
    /// The arguments, without that of the instructions.
    pub args: Vec<OsString>,
    /// The variables of the process.
    pub env: Vec<(String, String)>,
    /// The variables of the settings file, which no file of the branch overrides.
    pub settings_env: BTreeMap<String, String>,
    /// What the arguments name (#3141).
    pub names: FlowNames,
}

/// The skills and agents that a flow gives its worker, by the name the CLI gives them, each with
/// whose text it is (#3141).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FlowNames {
    /// The skills of the frozen folder.
    pub skills: BTreeMap<String, Source>,
    /// The agents of the steps.
    pub agents: BTreeMap<String, Source>,
}

/// The flows of the tasks this daemon has a worker of. Every call is **blocking**, and every error a
/// sentence for a person.
pub trait TaskFlows: Send + Sync {
    /// Keep the flow that `flow` names; one that this daemon cannot run is an error.
    fn put(&self, flow: &TaskFlowRef, bundle: &str, context: &str) -> Result<(), String>;

    /// Whether the flow is here, as far as is known without reading it again.
    fn has(&self, flow: &TaskFlowRef) -> bool;

    /// Lay the flow out for a launch, as it was stored. An error when it is not here.
    fn launch(&self, flow: &TaskFlowRef, launch: &FlowLaunch<'_>) -> Result<LaunchParts, String>;

    /// Which steps of the flow ran (#3061), as `ClientMsg::TaskSteps` carries them; `None` when that cannot
    /// be told. Only an error of the disk is an error.
    fn steps(&self, flow: &TaskFlowRef) -> Result<Option<String>, String>;

    /// What changes whenever [`Self::steps`] may: the time and the size of the file they are read from;
    /// `None` without one.
    fn steps_stamp(&self, flow: &TaskFlowRef) -> Option<(SystemTime, u64)>;

    /// `workspace` is gone: forget what ran in it, or on it as one of several, except the flows `in_use`,
    /// those of the sessions that are left.
    fn remove(&self, workspace: &Path, in_use: &[TaskFlowRef]);
}
