//! What a session's name can be set on (research R7: a session's name is its location's).

/// Why the project root takes no name of its own: the sentence the web client's rename of a root
/// session and the agent tool `rename_worktree` on `"default"` both refuse with.
pub const ROOT_NOT_RENAMABLE: &str =
    "\"default\" is the project root, not a worktree; it cannot be renamed";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::mcp::tools::parse_tool_call;

    #[test]
    fn the_agent_tool_refuses_the_project_root_with_the_web_clients_sentence() {
        let args = serde_json::json!({"worktree": "default", "display_name": "x"});
        let refused = parse_tool_call("rename_worktree", &args).unwrap_err();
        assert_eq!(refused.message, ROOT_NOT_RENAMABLE);
    }
}
