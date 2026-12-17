# Tasks: Refusal-code table (M23 of #2286)

**Tests**: mandatory.

- [X] T001 [US1] Tests: `crates/micold-core/src/mcp/errors.rs` (every category has a row, unique codes, every failure carries code and next); `tests/mcp_policy.rs` role rows.
- [X] T002 [US1] `mcp/errors.rs` table, `OpError.code`, `tool_failure`.
- [X] T003 [US1] Tests: daemon `mcp_role_rules`, `mcp_depth_limit`; e2e `tokens/mcp_depth.rs`.
- [X] T004 [US1] Docs: `docs/user-guide/agent-tools.md` *Refusal codes*.

## Milestones

### M1 — Refusal codes 🎯 MVP

- **Tasks**: T001–T004
- **Satisfies**: FR-001 to FR-004, SC-001
- **Verify**: `cargo test -p micold-core --lib mcp::errors`; `cargo test -p micold-daemon --test mcp mcp_role_rules mcp_depth_limit`
- **Tier**: full
