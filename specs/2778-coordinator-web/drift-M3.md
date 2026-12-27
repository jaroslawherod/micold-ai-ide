# Drift of M3 (#2778)

Paths the diff touches that no task line of M3 names, with the reason each is needed, and task-line paths the diff does not touch.

## UNPLANNED

- `crates/micold-core/src/client_api/diff.rs`: T042 `Entity::Question`: question rows take part in the snapshot diff (upsert and remove).
- `crates/micold-core/src/mcp/errors.rs`: T041 refusal codes (`already_answered`, `asker_gone`, `dismissed`, `request_mismatch`) for the new tools.
- `crates/micold-core/src/mcp/policy.rs`: T041 role rows for the six new tools (worker or coordinator only).
- `crates/micold-core/src/mcp/tools.rs`: T041 tool schemas live in core; the daemon's `mcp/tools.rs` only dispatches.
- `crates/micold-core/src/orchestrator/mod.rs`, `crates/micold-daemon/src/orchestrator/mod.rs`, `crates/micold-daemon/src/orchestrator/db/mod.rs`: module wiring for T038 to T040.
- `crates/micold-core/tests/mcp_tools_catalog.rs`: the shipped-tool list pins the six T041 tools.
- `crates/micold-daemon/migrations/{sqlite,postgres}/0023_coordinator_messages.sql`, `crates/micold-daemon/tests/fixtures/orchestrator/{sqlite,postgres}/v0023.sql`: T039 migration, named by number in the task; fixtures for the schema snapshot tests.
- `crates/micold-daemon/src/orchestrator/coordinator_calls.rs`: T041 cross-daemon delivery: a worker's tool call reaches the orchestrator as a `coordinator_call` routed here (replaces the planned `mcp/peer.rs` route, see MISSING).
- `crates/micold-daemon/src/orchestrator/coordinator_runtime.rs`: T040 removal closes questions and units (FR-036), called where the coordinator is removed.
- `crates/micold-daemon/src/orchestrator/directory.rs`: T042 the directory snapshot lists the coordinators' questions (FR-032), which is how they reach clients.
- `crates/micold-daemon/src/orchestrator/tokens.rs`: T039 the store bundle holds the `SqlMessageStore` beside the other stores on the same database.
- `crates/micold-daemon/tests/orchestrator/{main.rs,store_support.rs,coordinator_calls.rs,start_flow.rs,project_repositories.rs}`: `mod messages;`, dialect helpers shared with the T037 tests, and fixture updates for migration 0023 and the new env field.
- `crates/micold-e2e/tests/coordinator/{main.rs,tools.rs}`: T034 `mod messages;` and the tool list the e2e pins.
- `packages/protocol/**` (`schema/client-api.schema.json`, `src/generated/client-api.ts`, `src/order.ts`, `src/types.ts`, `src/wire.ts`, `tests/questions.test.ts`, `tests/vectors/sidebar-order.json`): T042 "regenerate protocol types" and the client-side order and wire helpers the new entity needs.
- `specs/2778-coordinator-web/{autopilot.yml,tasks.md,drift-M3.md,tdd/cycle-log.md}`: run bookkeeping.

## MISSING

- `crates/micold-core/src/mcp/peer.rs` (T041): cross-daemon delivery reuses the M2 `coordinator_call` link message (`coordinator_calls.rs`), so no new peer route was needed.
- `crates/micold-daemon/src/orchestrator/feed.rs` (T042): question rows reach clients in the directory snapshot (`directory.rs`) and its diff (`client_api/diff.rs`); `feed.rs` needed no change.
