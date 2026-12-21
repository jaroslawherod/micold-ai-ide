# Implementation Plan: Role policy rows (M3 of #2286)

**Spec**: [spec.md](spec.md) · **Epic plan**: `specs/2286-coordinator/plan.md` (M3) · **Builds on**: spec 2414 (M1b, stored role), 2415 (M2)

## Design

- **Core `mcp/policy.rs`.** `Caller` gains `role` and `rules` (the `RoleRules` in force for the request). `RoleRow` names each row (`code`, `reason`, `refusal`); `RuleMode {Warn, Block}`; `RoleRules` deserializes `[session.role_rules]` (`deny_unknown_fields`, every key defaults to `warn`). `role_rows` is pure; `decide` refuses the first blocked row before its other arms; `role_warnings` lists the warning rows. `writes_repo` is an exhaustive match, false for every tool today.
- **Core `mcp/errors.rs`.** `OpError::refused_by_role(code, reason)`.
- **Core `daemon_config`.** `Session.role_rules`.
- **Daemon `mcp/tools.rs`.** `resolve_caller` reads the stored role (`session_standings`, default worker) and the config's rules; `policy_for` logs warnings (`tracing::warn!`). The literal `create_worktree` path passed `parent: None` to policy: it now passes the agent's parent.
- **Not touched.** `mcp/confirm.rs` (a blocked row refuses before any confirmation is opened, so nothing changes there), the wire, the protocol version, pod creation.

## Tests

Core `tests/mcp_policy.rs` (rows in block and warn, self-stop, parent, coordinator, codes are setting keys), `daemon_config/tests.rs` (parse); daemon `tests/mcp/mcp_role_rules.rs` (in-process refusal over the real tool server, nothing created; warn lets it through).

## Risks

- The kind e2e cannot change a running daemon's configuration from the test; the in-process daemon test is the end-to-end row. Warn mode on the real stack is covered by `tokens::mcp_depth`, whose worker passes `parent`.
