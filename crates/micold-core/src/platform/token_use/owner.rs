//! Whose a text is (source, part, name), and the parts, rules and openers of a figure.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Source {
    Micold,
    Harness,
    ClaudeCode,
    Conversation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum PartKind {
    // Micold
    RolePrompt,
    Tool,
    FlowInstructions,
    FlowStep,
    RuntimeMessages,
    // Harness (FlowStep too)
    Instructions,
    PromptExtension,
    AddedInstructions,
    Skill,
    Agent,
    Hook,
    McpServer,
    // Claude Code (Tool too)
    OwnInstructions,
    UserConfiguration,
    NotExplained,
    // Conversation
    Messages,
    Answers,
    ToolOutputs,
}

/// What a name names; *not used* and `NeverUsed` look at tools, servers, skills and agents only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Thing {
    Tool,
    Server,
    Skill,
    Agent,
    Hook,
    File,
    Command,
    Step,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Owner {
    pub source: Source,
    pub part: PartKind,
    pub thing: Thing,
    /// Empty when there is one of it.
    pub name: String,
}

impl Owner {
    pub fn new(source: Source, part: PartKind, thing: Thing, name: impl Into<String>) -> Self {
        Self {
            source,
            part,
            thing,
            name: name.into(),
        }
    }
}

/// The part of a task's or a coordinator's work that a request belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Part {
    Plan,
    Implementation,
    Ci,
    /// The round, from 1.
    CiFixes(u32),
    ReviewChanges,
    ConflictFixes,
    ReviewAndShip,
    Other,
    User,
    WorkerQuestions,
    WorkerReports,
    ReturnedWork,
    OtherEvents,
    Start,
    Unknown,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Rule {
    OversizedOutput,
    ReadAgain,
    NeverUsed,
    CacheRebuilt,
    SubagentReturn,
    CiFixes,
}

/// What started a turn (contracts/analysis.md §5). `Inherited` is resolved to the opener of the
/// turn that started the agent or command, so it is not one of these.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Opener {
    /// The first turn of the session's first conversation.
    Start,
    /// A pointer to a waiting message.
    Pointer,
    /// A runtime text of Micold's.
    Runtime,
    User,
    Unknown,
}
