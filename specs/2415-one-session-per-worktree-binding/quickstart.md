# Quickstart: one session per worktree binding

A. `scripts/build-lock.sh cargo test -p micold-core --test main -- mcp_policy mcp_tools_catalog`
B. `scripts/build-lock.sh cargo test -p micold-daemon --test mcp_create_session`: `an_agent_cannot_put_a_second_session_in_a_worktree_with_the_flag`, `start_session_beside_a_running_one_is_a_conflict_the_flag_does_not_lift`, `resume_and_clear_keep_the_binding`.
C. `scripts/build-lock.sh cargo test -p micold-daemon --test mcp_cross_session --test mcp_audit_log --test mcp`
D. `grep -rn "agent is refused unless it sets\|is a soft limit" crates docs/user-guide .claude/skills/orchestrator-bot` finds nothing.
