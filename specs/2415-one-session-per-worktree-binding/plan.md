# Implementation Plan: One session per worktree binding (M2 of #2286)

**Spec**: [spec.md](spec.md) · **Epic plan**: `specs/2286-orchestrator-bots/plan.md` (M2) · **Builds on**: feature 776 (`specs/776-one-session-per-worktree`), spec 2414 (M1b)

## Summary

Feature 776 already holds one session per location: `occupancy` (core) names the occupant, the daemon refuses a second `create_session` and a `start_session` beside a live session, a resume and a `/clear` keep the one session. What it left open is the soft limit: `allow_additional_session: true` lifts the rule, and the tool text invites an agent to set it. M2 closes that for agents. A pure policy row refuses the flag on `create_session` and `start_session` for every MCP caller; the agent-facing refusals stop naming the flag; the existing fixtures that used the flag as a shortcut build their legacy pairs through the daemon's own creation path.

## Constitution check

| Principle | Result |
|---|---|
| I. Tests first | each behaviour has a red test: the policy table, the daemon refusal, the resume and `/clear` pin |
| II. Multi-session | the binding is decided in the pure `decide`, so concurrent creates stay serial through the catalog lock (776) |
| III. Worktrees | one session per worktree is the principle's own wording; the soft person-only flag stays on the wire (776 FR-015) |
| VII. User guide | `docs/user-guide/agent-tools.md` and the orchestrator-bot skill change in this PR |

## Design

- **Where the rule lives.** `micold-core` `mcp/policy.rs` `decide`: a first arm refuses `Operation::CreateSession` and `StartSession` whose `additional` is `Yes` with `RefusedByPolicy`. `decide` runs from `check_policy` on every tool call after validation and scope, before the occupancy check, the CLI check and any record (daemon `mcp/tools.rs`, `create_session`, `start_session`), so nothing is created, spawned or confirmed. No new state: the binding is `SessionLocation` read by `occupancy` (`session.rs`, `occupancy.rs`), unchanged.
- **Words.** `occupancy::agent_refusal_text` and `agent_start_block_text` are the existing refusals without the flag hint; `refusal_text` and `start_block_text` build on them, so the wire (a person) is unchanged. The daemon's MCP `occupied()` and `start_session` use the agent forms (`DaemonState::start_refusal_in` takes the wording function).
- **Tool text.** `create_session` and `start_session` descriptions and the flag property descriptions (core `mcp/tools.rs`), the user guide and the skill state the binding.
- **Not touched.** `ops.rs` and `state.rs` start/create paths (`Additional::Yes` there is the daemon's own and a person's), the wire, persistence, the protocol version.

## Modules touched

core `mcp/policy.rs`, `mcp/tools.rs`, `occupancy.rs`; daemon `mcp/tools.rs`, `state.rs` (`start_refusal_in`); tests in core (`mcp_policy`, `mcp_tools_catalog`, `occupancy` unit) and daemon (`mcp_create_session`, `mcp_cross_session`, `mcp_audit_log`, `mcp/mcp_lifecycle_tools`, `mcp/mcp_depth_limit`, `support/mcp.rs`); `micold-e2e` `tokens/mcp_structured.rs`; docs and the skill.

## Test fixtures

Tests that used the agent flag to put two sessions in one worktree now call `support::mcp::add_session_beside` (the daemon's `create_session_with_prompt` with the explicit request) or `start_beside` (`ops::start_session` with it). The lifecycle fixture gives the unresumable session a worktree of its own.

## Risks

- Existing callers that pass the flag through MCP (the orchestrator bot skill does not) now get `refused_by_policy`: stated in the skill, the guide and the tool text.
- The kind e2e `mcp_structured` cannot run on the host; it is compiled by clippy and left to CI's on-demand job.
