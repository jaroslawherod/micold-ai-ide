# Quickstart: validate late confirmation and outcome reporting

**Feature**: 2349-mcp-late-confirmation | Contracts: [mcp-follow-up.md](./contracts/mcp-follow-up.md),
[protocol-delta.md](./contracts/protocol-delta.md) | States: [data-model.md](./data-model.md)

## Prerequisites

`mise trust` once in the worktree; `mise run check` builds. Tests use paused tokio time, so none
waits for real minutes.

## Automated

| Scenario (spec) | Command | Expect |
|---|---|---|
| Registry phases, retained period, ended outcomes, id seed (US1 s1-s2, US2 s3, FR-011, FR-012) | `scripts/build-lock.sh cargo test -p micold-daemon --lib mcp::confirm` | pass |
| Over the wire: 60 s → `pending` with id; prompt re-announced `retained`; late allow; follow-up performs once; second follow-up `expired`; decline after 60 s; expiry withdraws; target gone; wrong id / other caller / other args → `invalid_input`; connection close after `pending` keeps the prompt (US1, US2, edge cases) | `scripts/build-lock.sh cargo test -p micold-daemon --test mcp confirmations` | pass |
| `send_session_input` follow-up at Confirm each send (US1 s3) | `scripts/build-lock.sh cargo test -p micold-daemon --test mcp_cross_session confirm_each_send` | pass |
| `delete_worktree`: changed flag → `invalid_input` (US1 s6); changed loss → `conflict`, allow spent (US1 s7) | `scripts/build-lock.sh cargo test -p micold-daemon --test mcp delete_worktree` | pass |
| Binding: target session restarted during retention → `conflict`, allow spent; `send_parent_input` whose parent resolves to another session → `conflict` | `scripts/build-lock.sh cargo test -p micold-daemon --test mcp_cross_session follow_up` | pass |
| Audit line carries `confirmation=` and `confirmation_outcome=` on `pending` and on a follow-up (FR-016) | `scripts/build-lock.sh cargo test -p micold-daemon --test mcp_audit_log` | pass |
| Error shape and argument parsing (FR-009, FR-010, *Empty input*) | `mise run test-core` | pass |
| Orchestrator relays `retained` (FR-013) | `scripts/build-lock.sh cargo test -p micold-daemon --lib orchestrator::watch` | pass |
| Client API round trip and checked-in schema | `scripts/build-lock.sh cargo test -p micold-core --test client_api_schema` | pass |
| Dialog: retained wording and countdown (US3) | `pnpm --filter @micold/client test ConfirmationHost` | pass |
| Everything, before push | `mise run gate` | green |

## Manual (optional, local stack)

1. Start a local orchestrator and daemon and open the web client; open a project with two sessions,
   A and B, A running Claude Code with the micold tools.
2. In A, ask the agent to delete session B. Do not answer for 60 seconds.
3. The agent's tool reply is `needs_confirmation` naming request `<id>` and outcome `pending`. The
   dialog stays, now saying the agent is no longer waiting, with a countdown from 10:00.
4. Click **Confirm**. The dialog closes; B still exists.
5. Ask the agent to repeat the call with `confirmation_id: <id>`. B is deleted, no dialog appears,
   the call succeeds. Repeating it again answers `expired`.
6. Repeat steps 2-3, then click **Deny**: the follow-up answers `refused_by_policy`, outcome
   `declined`.
