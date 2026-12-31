# Drift of M2 from its task list

`tasks.md` shortens `crates/micold-core/src/coordination/` to `C/`, `crates/micold-orchestrator/src/coordination/` to `O/` and
`crates/micold-orchestrator/tests/orchestrator/` to `T/`. `plan-drift.sh` does not resolve the short forms, so it reports each such
file twice.

## Named by a task in its short form

| Path | Task |
|---|---|
| `crates/micold-core/src/coordination/queue.rs` (`C/queue.rs`) | T019, T020 |
| `crates/micold-core/src/coordination/unit_ladder.rs` (`C/unit_ladder.rs`) | T017, T018 |
| `crates/micold-orchestrator/src/coordination/announce.rs` (`O/announce.rs`) | T021, T022 |
| `crates/micold-orchestrator/src/coordination/beside_store.rs` (`O/beside_store.rs`) | T021, T022 |
| `crates/micold-orchestrator/src/coordination/capacity_offers_store.rs` (`O/capacity_offers_store.rs`) | T021, T022 |
| `crates/micold-orchestrator/src/coordination/coordinator_runtime.rs` (`O/coordinator_runtime.rs`) | T017, T018 |
| `crates/micold-orchestrator/src/coordination/coordinator_wakes.rs` (`O/coordinator_wakes.rs`) | T017, T018 |
| `crates/micold-orchestrator/src/coordination/messages.rs` (`O/messages.rs`) | T023, T024 |
| `crates/micold-orchestrator/src/coordination/queue.rs` (`O/queue.rs`) | T023, T024 |
| `crates/micold-orchestrator/src/coordination/unit_supervision.rs` (`O/unit_supervision.rs`) | T017, T018 |
| `crates/micold-orchestrator/tests/orchestrator/coordinator_wake.rs` (`T/coordinator_wake.rs`) | T017-T023 |
| `crates/micold-orchestrator/tests/orchestrator/queue.rs` (`T/queue.rs`) | T017-T023 |
| `crates/micold-orchestrator/tests/orchestrator/store_suite.rs` (`T/store_suite.rs`) | T017-T023 |

## Changed, and no task names it

| Path | Why |
|---|---|
| `crates/micold-orchestrator/src/coordination/coordinator_calls.rs` | T025 is done here, where `start_task` of a coordinator is served, and not in `operations/start_task.rs`: `auto_start` calls that one too and must keep the offers |
| `crates/micold-orchestrator/src/coordination/mod.rs`, `crates/micold-orchestrator/src/coordination/service.rs` | declare and hold the offer store (T022) |
| `crates/micold-orchestrator/src/coordination/host_room.rs`, `crates/micold-orchestrator/src/coordination/queue_store.rs` | the queue store keeps since when daemons are waited for and reaches the offers (T024) |
| `crates/micold-core/tests/capacity_look.rs` | tests of the judgement of offers (T019, T021) |
| `crates/micold-orchestrator/tests/orchestrator/worker_pods/room.rs` | the rig of the offer cases with worker pods (T021, T023) |
| `crates/micold-orchestrator/tests/orchestrator/board.rs` | its cases of a coordinator refused again call `forget_offers`, as the coordinator's `start_task` does; `mark_capacity_refused` alone keeps the offers |

## Named and not changed

- `crates/micold-orchestrator/src/coordination/operations/start_task.rs` (`O/operations/start_task.rs`, T025): see `coordinator_calls.rs` above.
