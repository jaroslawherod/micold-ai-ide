//! What a launch passes to the CLI, by name and size (#3141, data-model.md *State of the daemon*):
//! the analysis takes the owners of its texts from it. No text is kept.

use std::path::{Path, PathBuf};

use micold_core::workspaces::depth::Role;
use micold_core::platform::mcp::jsonrpc::ListScope;
use micold_core::sessions::token_use::{LaunchNote, Owner};

/// One launch, as `ai_cli_extra` makes it.
#[derive(Debug, Clone, Copy)]
pub struct Launch<'a> {
    /// Unix milliseconds.
    pub at: i64,
    pub conversation: &'a str,
    pub terminal: bool,
    pub role: Option<Role>,
    /// The system prompt, in the pieces of `role_prompt::render_parts`.
    pub pieces: &'a [(Owner, String)],
    /// What the tool server lists for the session; none when it is not bound.
    pub tools: Option<ListScope>,
    pub cwd: &'a Path,
    /// The worktrees of the other repositories.
    pub others: &'a [PathBuf],
    /// The plugin directory of the project's additions, when one was laid out.
    pub plugin: Option<&'a Path>,
    /// The user's config directory of the CLI, and its `.claude.json`.
    pub user: Option<&'a Path>,
    pub user_file: Option<&'a Path>,
}

/// The note of `launch`.
#[must_use]
pub fn take(_launch: &Launch<'_>) -> LaunchNote {
    todo!()
}
