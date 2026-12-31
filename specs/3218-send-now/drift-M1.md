# Files of milestone M1 that its tasks do not name

Checked with `scripts/autopilot/plan-drift.sh specs/3218-send-now M1`.

The tasks name some files in a short form (`{messages,classify}.rs`), which the check cannot read; these are planned:
`crates/micold-core/src/platform/client_api/classify.rs`, `crates/micold-core/src/platform/client_api/messages.rs`,
`crates/micold-core/src/platform/protocol/version.rs`, `crates/micold-daemon/src/platform/server.rs`, and
`data-model.md` and `research.md`, which are in this directory and which the check does not compare.

| File | Why it changed |
|---|---|
| `packages/protocol/src/generated/client-api.ts`, `packages/protocol/schema/client-api.schema.json` | generated from the wire types by `api-types.sh`; T004 names the first |
| `crates/micold-core/src/sessions/structured/mod.rs` | exports the new types of T002, T006 and T018 |
| `crates/micold-core/src/sessions/structured/history.rs` | T019 keeps a stop's mark until its turn ends; a restored history must then end a stopped turn, or the mark passes to the next one (review A) |
| `crates/micold-core/src/sessions/terminal_history/store.rs`, `crates/micold-core/tests/terminal_history_store.rs` | the store's queue holds `SavedMessage`, with its mark, since T018; its test's unknown version is now 3 |
| `crates/micold-core/tests/fixtures/stream-json/golden/user-messages.txt` | the pinned bytes of T001's `structured_golden.rs`, now with `uuid` |
| `crates/micold-core/tests/structured_wire.rs` | an older daemon's message without the fields of T003 |
| `crates/micold-daemon/src/sessions/input_driver.rs` | passes a reader's report on a message sent now to the state (T009) |
| `crates/micold-daemon/src/sessions/structured/backend/acp.rs`, `crates/micold-daemon/tests/structured_backend.rs` | the `uuid` argument of T002 |
| `crates/micold-daemon/tests/structured_effort.rs` | reads the driver's feed, whose type T009 changed |
| `crates/micold-daemon/tests/structured_session.rs` | the write order of T009, at the process itself |
| `crates/micold-orchestrator/tests/orchestrator/board_sessions.rs` | `send_now` in its list of the operations that wake a session (T011) |
| `crates/micold-orchestrator/tests/orchestrator/ws_support.rs` | a daemon without `send-now/1`, for T010 |
| `crates/micold-orchestrator/tests/orchestrator/ws_turn_queue.rs` | its rig is shared with `ws_send_now.rs` instead of copied (T010) |
| `crates/micold-daemon/src/platform/write_order.rs`, `crates/micold-daemon/src/platform/mod.rs`, `crates/micold-daemon/src/platform/runtime.rs` | `WriteOrder` keeps hand-over writes in the order they were decided (R5), its module line, and the `InputFeed` type alias |
