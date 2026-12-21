# Tasks: Role policy rows (M3 of #2286)

**Tests**: mandatory (Constitution I).

## Phase 1: US1-US3

- [X] T001 [US1] Tests: `crates/micold-core/tests/mcp_policy.rs` role rows in block and warn mode, self stop/delete, coordinator, parent, codes as setting keys.
- [X] T002 [US1] `crates/micold-core/src/mcp/policy.rs` (`role`, `rules`, `RoleRow`, `RuleMode`, `RoleRules`, `role_rows`, `role_warnings`, the first `decide` check) and `mcp/errors.rs` (`refused_by_role`).
- [X] T003 [US1] `crates/micold-core/src/daemon_config/mod.rs` `Session.role_rules` and its parse test.
- [X] T004 [US1] Test: `crates/micold-daemon/tests/mcp/mcp_role_rules.rs`; daemon `mcp/tools.rs` `resolve_caller`, `warn_role_rows`, the literal create's parent.
- [X] T005 [US3] Docs: `docs/user-guide/agent-tools.md` *Role rules*, `daemon-configuration.md`.

## Milestones

### M1 — Role policy rows 🎯 MVP

- **Tasks**: T001–T005
- **Deliverable**: each role row refuses in block mode with its code and warns by default.
- **Satisfies**: FR-001 to FR-005, SC-001
- **Verify**: `cargo test -p micold-core --test main mcp_policy`; `cargo test -p micold-daemon --test mcp mcp_role_rules`
- **Tier**: full
