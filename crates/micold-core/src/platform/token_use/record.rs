//! What the daemon sends for each request (contracts/link.md, data-model.md): sizes and labels.

use super::kinds::Kinds;
use super::owner::{Opener, Owner, Rule};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Incomplete {
    Unreadable,
    OtherCli,
}

/// One batch of a session's records, pushed on the link.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UseBatch {
    /// Counts up on this link; the answer names it.
    pub n: u64,
    /// The daemon's clock, Unix ms.
    pub sent_at: i64,
    pub session: String,
    pub terminal: bool,
    /// Identity, as the daemon lists it.
    pub project: Option<String>,
    pub requests: Vec<UseRecord>,
    pub entries: Vec<(EntryKind, Entry)>,
    /// contracts/analysis.md §5; a batch may hold nothing but its change.
    pub at_least: bool,
    pub incomplete: Option<Incomplete>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UseRecord {
    pub id: String,
    pub at: i64,
    pub opener: Opener,
    pub turn_at: i64,
    /// The first main request of its turn: the turn counts once, with it.
    pub starts_turn: bool,
    pub subagent: bool,
    pub model: String,
    pub effort: Option<String>,
    pub kinds: Kinds,
    /// Part of `kinds`.
    pub excess: Kinds,
    /// `T(i)`, for the peak.
    pub context: u64,
    /// Their sum is `kinds`, exactly.
    pub sources: Vec<(Owner, Kinds)>,
    pub startup: Vec<(Owner, u64)>,
    pub used: Vec<Owner>,
    pub tools: Vec<(String, ToolUse)>,
    pub savings: Vec<Saving>,
}

/// A tool's calls and the size of its outputs; the weighted sums are in thousandths.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolUse {
    pub calls: u64,
    pub failed: u64,
    pub added: u64,
    pub carried: u64,
    pub added_weighted: u64,
    pub carried_weighted: u64,
    /// `added` and `carried` of failed calls.
    pub failed_tokens: u64,
}

/// What a suggestion rule would have saved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Saving {
    pub rule: Rule,
    pub key: String,
    pub owner: Owner,
    /// The case: a tool call's, request's or agent's id.
    pub id: String,
    pub began_at: i64,
    /// 1 where the case begins, 0 where it is carried on.
    pub cases: u32,
    pub tokens: u64,
    /// Thousandths.
    pub weighted: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EntryKind {
    Output,
    Read,
    Rebuild,
    Compaction,
    Agent,
}

/// One line of a list: a large output, a file read again, a rebuild, a compaction, a subagent.
/// It replaces the stored one of its id when its `requests` is not smaller.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// At most 40 bytes.
    pub id: String,
    pub request_id: String,
    pub began_at: i64,
    pub label: String,
    /// 0 = the conversation, then its subagents.
    pub context: u32,
    pub tokens: u64,
    pub requests: u64,
    pub carried: u64,
    /// Thousandths.
    pub weighted: u64,
    pub extra: Extra,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Extra {
    None,
    Rebuild {
        cause: String,
        owner: String,
    },
    Compaction {
        before: u64,
        after: u64,
        trigger: String,
    },
    Agent {
        agent_type: String,
        own_total: u64,
        returned: u64,
        model: String,
    },
    Output {
        /// The tool that was called.
        tool: String,
    },
    Read {
        reads: u64,
    },
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::platform::token_use::{PartKind, Source, Thing};

    /// A batch with every field set.
    pub(crate) fn full_batch() -> UseBatch {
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
        UseBatch {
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
        }
    }

    #[test]
    fn a_full_batch_survives_a_json_round_trip() {
        let batch = full_batch();
        let text = serde_json::to_string(&batch).unwrap();
        assert_eq!(serde_json::from_str::<UseBatch>(&text).unwrap(), batch);
    }
}
