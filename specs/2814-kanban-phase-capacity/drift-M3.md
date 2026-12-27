# Plan drift, M3

As in [drift-M2.md](drift-M2.md): one row for each changed file that the script does not match to a path in tasks.md.

| Path | Task | Reason |
|---|---|---|
| `apps/client/e2e/coordinator-board.spec.ts` | T046 | the texts of the new wait causes on the seeded board |
| `crates/micold-daemon/src/orchestrator/board_sessions.rs` | T050 | stops the worker of an item that was decided before it was parked (D70) |
| `crates/micold-daemon/src/orchestrator/db/board_sessions.rs` | T050 | `park_closed`, for the same (D70) |
| `crates/micold-daemon/tests/orchestrator/board_sessions.rs` | T044 | its test (D70) |
| `apps/client/src/features/coordinators/board.ts` | T052 | the generated `WaitCause` has five new values; the map must name each |
| `apps/client/src/features/session/errors.ts` | T052 | the texts of the new refusals: the contract asks for one per code |
| `apps/client/src/i18n/en.json` | T052 | the texts of the new refusals and causes |
| `apps/client/src/i18n/pl.json` | T052 | the texts of the new refusals and causes |
| `apps/client/tests/coordinators/board.test.tsx` | T046 | every cause has a text in both languages |
| `apps/client/tests/i18n/refusal-reasons.test.ts` | T046 | lists the new refusals |
| `crates/micold-core/src/orchestrator/board/approval.rs` | T043 | new test module of the engine |
| `crates/micold-core/src/orchestrator/board/decision.rs` | T048 | new module of the engine, `gate()` (D54) |
| `crates/micold-core/src/orchestrator/board/returns.rs` | T043 | the generated boards |
| `crates/micold-core/src/orchestrator/board/tests.rs` | T043 | the test module |
| `crates/micold-core/tests/client_api_vectors.rs` | T046 | a contract reader |
| `crates/micold-daemon/migrations/postgres/0028_kanban_decisions.sql` | T049 | named in a brace list |
| `crates/micold-daemon/migrations/sqlite/0028_kanban_decisions.sql` | T049 | named in a brace list |
| `crates/micold-daemon/src/orchestrator/board.rs` | T050 | the events of M3 |
| `crates/micold-daemon/src/orchestrator/coordinator_calls.rs` | T050 | the branch and first prompt of a later attempt |
| `crates/micold-daemon/src/orchestrator/db/decisions.rs` | T049 | the decisions, a new file beside db/board.rs |
| `crates/micold-daemon/src/orchestrator/db/mod.rs` | T049 | names the new module |
| `crates/micold-daemon/src/orchestrator/db/queue.rs` | T049 | the new columns of a task |
| `crates/micold-daemon/src/orchestrator/github_api.rs` | T050 | sends `PUT` |
| `crates/micold-daemon/src/orchestrator/mod.rs` | T050 | names the new module |
| `crates/micold-daemon/src/orchestrator/pr_watch.rs` | T050 | the gate stores its fresh read as the poller does; `head_full` (T052) |
| `crates/micold-daemon/src/orchestrator/queue.rs` | T050, T052 | the run of the gate in the tick, the row fields |
| `crates/micold-daemon/src/orchestrator/tokens.rs` | T050 | the lock of the one run |
| `crates/micold-daemon/tests/fixtures/orchestrator/postgres/v0028.sql` | T049 | migration fixture |
| `crates/micold-daemon/tests/fixtures/orchestrator/sqlite/v0028.sql` | T049 | migration fixture |
| `crates/micold-daemon/tests/orchestrator/board.rs` | T044 | its fixtures are used by merge_gate.rs |
| `crates/micold-daemon/tests/orchestrator/main.rs` | T044 | names the new test file |
| `crates/micold-daemon/tests/orchestrator/ws_board_contract.rs` | T046 | a contract reader |
| `docs/user-guide/agent-tools.md` | T054 | named in a brace list |
| `docs/user-guide/coordinators.md` | T054 | named in a brace list |
| `docs/user-guide/daemon-configuration.md` | T054 | named in a brace list |
| `docs/user-guide/projects.md` | T054 | named in a brace list |
| `packages/protocol/schema/client-api.schema.json` | T052 | generated |
| `packages/protocol/src/api.ts` | T052 | the types and the fake backend |
| `packages/protocol/src/generated/client-api.ts` | T052 | generated |
| `packages/protocol/src/mock/index.ts` | T052 | the fake backend |
| `packages/protocol/src/real/RealOrchestratorApi.ts` | T052 | sends the new requests |
| `packages/protocol/tests/api.test.ts` | T046 | a stub of the whole API |
| `packages/protocol/tests/mockBoardContract.test.ts` | T046 | a contract reader |
| `packages/protocol/tests/queue.test.ts` | T046 | a board row has the new field |

Planned and not touched:

| Path | Reason |
|---|---|
| `feed.rs` | the rows it sends are built in `queue.rs` and `pr_watch.rs`; it needed no change |
| `web-client.md` | moved to M4 with the web client's part (T056) |
