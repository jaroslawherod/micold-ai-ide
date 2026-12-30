//! Which auto-fix value changed (#3072): what the client's requests hand to the daemon links.

/// Whose value changed (FR-026).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FixRuleChange {
    /// A coordinator's: it concerns its tasks that set nothing of their own.
    Coordinator(String),
    /// One task's.
    Task(String),
    /// A project's implementation rules (#3160), which go the same way: its open tasks.
    Project(String),
}
