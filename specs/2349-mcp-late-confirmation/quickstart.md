# Quickstart: validate late confirmation and outcome reporting

**Feature**: 2349-mcp-late-confirmation | Contracts: [mcp-follow-up.md](./contracts/mcp-follow-up.md),
[protocol-delta.md](./contracts/protocol-delta.md) | States: [data-model.md](./data-model.md)

## Prerequisites

`mise trust` once in the worktree; `mise run check` builds. Tests use paused tokio time, so none
waits for real minutes.

## Automated

| Scenario (spec) | Command | Expect | Result (2026-12-13, Linux, head after M3) |
|---|---|---|---|
| Registry phases, retained period, ended outcomes, id seed (US1 s1-s2, US2 s3, FR-011, FR-012) | `scripts/build-lock.sh cargo test -p micold-daemon --lib mcp::confirm` | pass | 15 passed |
| Over the wire: 60 s → `pending` with id; prompt re-announced `retained`; late allow; follow-up performs once; second follow-up `expired`; decline after 60 s; expiry withdraws; target gone; wrong id / other caller / other args → `invalid_input`; connection close after `pending` keeps the prompt (US1, US2, edge cases) | `scripts/build-lock.sh cargo test -p micold-daemon --test mcp confirmations` | pass | 34 passed |
| `send_session_input` follow-up at Confirm each send (US1 s3) | `scripts/build-lock.sh cargo test -p micold-daemon --test mcp_cross_session confirm_each_send` | pass | 8 passed |
| `delete_worktree`: changed flag → `invalid_input` (US1 s6); changed loss → `conflict`, allow spent (US1 s7) | `scripts/build-lock.sh cargo test -p micold-daemon --test mcp delete_worktree` | pass | 5 passed |
| Binding: target session restarted during retention → `conflict`, allow spent; `send_parent_input` whose parent resolves to another session → `conflict` | `scripts/build-lock.sh cargo test -p micold-daemon --test mcp_cross_session follow_up` | pass | 9 passed |
| Audit line carries `confirmation=` and `confirmation_outcome=` on `pending` and on a follow-up (FR-016) | `scripts/build-lock.sh cargo test -p micold-daemon --test mcp_audit_log` | pass | 12 passed |
| Error shape and argument parsing (FR-009, FR-010, *Empty input*) | `mise run test-core` | pass | 47 lib tests pass; the only failure is `terminal_history_store::unix::the_directory_is_0700_and_the_file_0600` (sandbox file modes, not this feature); `--no-fail-fast` ran all other core targets green |
| Orchestrator relays `retained` (FR-013) | `scripts/build-lock.sh cargo test -p micold-daemon --lib orchestrator::watch` | pass | 8 passed |
| Client API round trip and checked-in schema | `scripts/build-lock.sh cargo test -p micold-core --test client_api_schema` | pass | 5 passed (`--test main client_api_schema`; the schema test lives in the `main` binary, not its own) |
| Dialog: retained wording and countdown (US3) | `pnpm --filter @micold/client test ConfirmationHost` | pass | 7 passed (`ConfirmationHost`) |
| Everything, before push | `mise run gate` | green | CI `ci complete` SUCCESS on #2488, #2493 and #2501; not run locally (see T037) |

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
