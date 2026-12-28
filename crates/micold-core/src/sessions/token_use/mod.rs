//! From a CLI's transcript to use records (specs/3141-token-usage-dashboard,
//! contracts/analysis.md). Pure: no clock, no file access.

pub mod context;
pub mod estimate;
pub mod kinds;
pub mod labels;
pub mod outputs;
pub mod owner;
pub mod record;
pub mod split;
pub mod transcript;
pub mod turns;

pub use kinds::Kinds;
pub use owner::{Opener, Owner, Part, PartKind, Rule, Source, Thing};
pub use record::{Entry, EntryKind, Extra, Incomplete, Saving, ToolUse, UseBatch, UseRecord};

use context::Setup;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// What a launch passed to the CLI: names and sizes, no text (data-model.md *State of the daemon*).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaunchNote {
    pub at: i64,
    pub conversation: String,
    pub terminal: bool,
    pub role: String,
    pub pieces: Vec<Piece>,
    pub tools: Vec<ToolSize>,
    pub servers: BTreeMap<String, Source>,
    pub skills: BTreeMap<String, Source>,
    pub agents: BTreeMap<String, Source>,
    pub hooks: BTreeMap<String, Source>,
}

/// One piece of the system prompt the launch passed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Piece {
    pub owner: Owner,
    pub bytes: u64,
    pub code: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolSize {
    pub name: String,
    pub bytes: u64,
}

/// The reported and the known figures of a reading that is the start (contracts/analysis.md §5).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Start {
    pub reported: BTreeMap<String, Kinds>,
    pub known: BTreeMap<String, Kinds>,
    /// The entries of `Excess::given` before this one are no longer summed.
    pub given: usize,
}

/// An excess that was given out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Given {
    /// The request that began the turn.
    pub turn: String,
    pub model: String,
    pub kinds: Kinds,
    /// Set when it became a record of its own.
    pub own_id: Option<String>,
}

/// A conversation's note of its excess.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Excess {
    pub start: Option<Start>,
    /// The next reading is a new start.
    pub restart: bool,
    /// The last request before the last reading.
    pub read_to: Option<String>,
    pub given: Vec<Given>,
    /// The last requests at which a killed process was judged, so a replay does not judge again.
    pub killed: Vec<String>,
}

/// Sizes of what one request added (contracts/analysis.md §8).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    /// 0 = the conversation, then its subagents.
    pub context: u32,
    pub boundary: bool,
    /// The reported growth.
    pub room: i64,
    /// The new blocks.
    pub blocks: Vec<StepBlock>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepBlock {
    pub kind: StepKind,
    pub bytes: u64,
    pub code: bool,
    /// Set where the estimate is not made from bytes.
    pub tokens: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StepKind {
    Text,
    Message,
    Result,
    Image,
    Answer,
    Reference,
}

/// Which file of a conversation lines come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Context<'a> {
    Main,
    Subagent(&'a str),
}

/// A subagent's `.meta.json`, as far as it is used.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SubagentMeta {
    pub agent_type: String,
    pub tool_use: String,
}

/// What `analyze` takes; the order of inputs matters (contracts/analysis.md, head).
#[derive(Debug, Clone)]
pub enum Input<'a> {
    Launch(&'a LaunchNote),
    Subagent {
        agent: &'a str,
        meta: SubagentMeta,
    },
    SubagentEnd {
        agent: &'a str,
    },
    /// Whole lines, in the file's order.
    Lines {
        context: Context<'a>,
        lines: &'a [&'a str],
    },
    /// `modelUsage` of a `result`; `at`: when its line arrived, Unix ms.
    Reading {
        at: i64,
        usage: BTreeMap<String, Kinds>,
    },
    /// Terminal session: the turn ended.
    Idle {
        at: i64,
    },
    ProcessGone {
        at: i64,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Output {
    pub requests: Vec<UseRecord>,
    pub entries: Vec<(EntryKind, Entry)>,
    pub steps: Vec<Step>,
    pub excess: Excess,
    pub at_least: bool,
    pub unreadable: bool,
}

/// One conversation with its subagents, as far as it is read.
#[derive(Clone, Default)]
pub struct State;

impl State {
    /// `note`: the conversation's note of its excess; `copied`: the request ids of the older
    /// conversations of this daemon; `first`: it is the session's first conversation.
    pub fn new(
        _conversation: &str,
        _note: Option<Excess>,
        _copied: BTreeSet<String>,
        _setup: Setup,
        _first: bool,
    ) -> Self {
        todo!()
    }
}

/// Takes one input and gives what is new for the orchestrator.
pub fn analyze(_state: &mut State, _input: Input<'_>) -> Output {
    todo!()
}

/// What one look found, in the order in which `analyze` takes it.
pub fn in_order(_first_launch: bool, _inputs: Vec<Input<'_>>) -> Vec<Input<'_>> {
    todo!()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_batch_survives_a_json_round_trip() {
        let kinds = Kinds {
            input: 1,
            write_5m: 2,
            write_1h: 3,
            read: 4,
            output: 5,
        };
        let owner = Owner::new(Source::Micold, PartKind::Tool, Thing::Tool, "report_pr");
        let entry = Entry {
            id: "toolu_1".into(),
            request_id: "msg_1".into(),
            began_at: 7,
            label: "git log".into(),
            context: 1,
            tokens: 10,
            requests: 2,
            carried: 20,
            weighted: 30,
            extra: Extra::Compaction {
                before: 9,
                after: 3,
                trigger: "manual".into(),
            },
        };
        let batch = UseBatch {
            n: 1,
            sent_at: 2,
            session: "s".into(),
            terminal: false,
            project: Some("p".into()),
            requests: vec![UseRecord {
                id: "msg_1".into(),
                at: 7,
                opener: Opener::Pointer,
                turn_at: 6,
                starts_turn: true,
                subagent: false,
                model: "claude-sonnet-5".into(),
                effort: Some("high".into()),
                kinds,
                excess: Kinds::default(),
                context: 10,
                sources: vec![(owner.clone(), kinds)],
                startup: vec![(owner.clone(), 4)],
                used: vec![owner.clone()],
                tools: vec![(
                    "Bash".into(),
                    ToolUse {
                        calls: 1,
                        ..Default::default()
                    },
                )],
                savings: vec![Saving {
                    rule: Rule::OversizedOutput,
                    key: "git log".into(),
                    owner,
                    id: "toolu_1".into(),
                    began_at: 7,
                    cases: 1,
                    tokens: 100,
                    weighted: 200,
                }],
            }],
            entries: vec![(EntryKind::Compaction, entry)],
            at_least: true,
            incomplete: Some(Incomplete::Unreadable),
        };
        let text = serde_json::to_string(&batch).unwrap();
        assert_eq!(serde_json::from_str::<UseBatch>(&text).unwrap(), batch);
    }
}
