//! The words of token use that the daemon's session service, the wire and the flow seam share with
//! the analysis (`sessions::token_use`, #3141): whose a text is, the token counts, what a launch
//! passed and the records that go to the orchestrator.

pub mod kinds;
pub mod owner;
pub mod record;

pub use kinds::Kinds;
pub use owner::{Opener, Owner, Part, PartKind, Rule, Source, Thing};
pub use record::{Entry, EntryKind, Extra, Incomplete, Saving, ToolUse, UseBatch, UseRecord};

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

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
