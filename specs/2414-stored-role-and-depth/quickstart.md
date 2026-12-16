# Quickstart: verify stored role and depth

1. `mise run test-core`: the stored role on a link, an old record without a role, an unlinked worktree's role record.
2. `scripts/build-lock.sh cargo test -p micold-daemon --test mcp mcp_stored_role` and `mcp_depth_limit`: refusal plus report, ignored `role`, coordinator caller, old data.
3. By hand: from a session in `default` call `create_worktree` with `role: "coordinator"`; call `neighbourhood` in the new worktree: `role "worker"`, `depth 1`, `max_depth` as configured.
4. `grep -rn "Role::of\|\"lead\"\|\"bot\"" crates docs .claude/skills/orchestrator-bot`: no hit outside history notes.
