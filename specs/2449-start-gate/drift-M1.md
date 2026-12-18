# Plan drift, M1

`plan-drift.sh` compares this PR's diff with the tasks' paths. T001-T004's files (`agent-tools.md`
text, `daemon_config/mod.rs`, `mcp/errors.rs`, `mcp/tools.rs`, `memory.rs`, `state.rs`) are #2704's
code, already on `main` (squash b17948da6) before this PR; reviews A and B read them there
(`git diff b17948da6^..HEAD`), and this PR does not touch them, so they show as MISSING.
`mcp_role_rules.rs` and `mcp_stored_role.rs` are named in T006 (tests that set their own
configuration use `Fixture::unconfigured()`).
