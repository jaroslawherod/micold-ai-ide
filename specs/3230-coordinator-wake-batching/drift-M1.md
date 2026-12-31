# Drift of M1 from its task list

`tasks.md` shortens `crates/micold-core/src/coordination/` to `C/`, `crates/micold-orchestrator/src/coordination/` to `O/` and
`crates/micold-orchestrator/tests/orchestrator/` to `T/`. `plan-drift.sh` does not resolve the short forms, so it reports each such
file twice.

## Named by a task in its short form

| Path | Task |
|---|---|
| `crates/micold-core/src/coordination/wake.rs`, `crates/micold-core/src/coordination/mod.rs` (`C/wake.rs`, `C/mod.rs`) | T001, T002, T005, T006 |
| `crates/micold-core/src/coordination/message.rs` (`C/message.rs`) | T004, T006 |
| `crates/micold-core/src/coordination/pr_monitor.rs` (`C/pr_monitor.rs`) | T003 |
| `crates/micold-core/src/coordination/briefing.rs` (`C/briefing.rs`) | T016 |
| `crates/micold-orchestrator/migrations/sqlite/0054_wake_classes.sql`, `crates/micold-orchestrator/migrations/postgres/0054_wake_classes.sql` | T004 |
| `crates/micold-orchestrator/tests/fixtures/orchestrator/sqlite/v0054.sql`, `crates/micold-orchestrator/tests/fixtures/orchestrator/postgres/v0054.sql` | T004 |
| `crates/micold-orchestrator/tests/orchestrator/store_migrations.rs`, `crates/micold-orchestrator/tests/orchestrator/store_suite.rs` (`T/store_migrations.rs`, `T/store_suite.rs`) | T004 |
| `crates/micold-orchestrator/src/coordination/messages_store.rs` (`O/messages_store.rs`) | T004 |
| `crates/micold-orchestrator/src/coordination/coordinator_wakes.rs` (`O/coordinator_wakes.rs`) | T007, T008, T010, T012, T014 |
| `crates/micold-orchestrator/src/coordination/operations/read_inbox.rs` (`O/operations/read_inbox.rs`) | T007, T009 |
| `crates/micold-orchestrator/src/coordination/coordinator_calls.rs`, `crates/micold-orchestrator/src/coordination/outbox.rs`, `crates/micold-orchestrator/src/coordination/queue.rs` (`O/coordinator_calls.rs`, `O/outbox.rs`, `O/queue.rs`) | T008 |
| `O/messages.rs`, `O/worker_pods.rs`, `O/worker_proposals.rs` | T003, T008 |
| `crates/micold-orchestrator/tests/orchestrator/coordinator_wake.rs` (`T/coordinator_wake.rs`) | T011, T013 |

## Changed, and no task names it

| Path | Why |
|---|---|
| `.gitattributes` | a test reads `docs/user-guide/agent-tools.md`, so CI must not take a change of that page for documentation only (T015) |
| `crates/micold-core/src/coordination/queue.rs` | its event type constants are variants of `CoordinatorEvent` now (T003) |
| `crates/micold-orchestrator/src/coordination/board.rs`, `crates/micold-orchestrator/src/coordination/pr_watch.rs`, `crates/micold-orchestrator/src/coordination/worker_evidence.rs`, `crates/micold-orchestrator/src/coordination/worker_place.rs`, `crates/micold-orchestrator/src/coordination/worker_resize.rs`, `crates/micold-orchestrator/src/coordination/operations/auto_start.rs` | senders to a coordinator that T003 does not list by name; they take `CoordinatorEvent` |
| `crates/micold-orchestrator/src/coordination/operations/monitor_unreported.rs`, `crates/micold-orchestrator/src/coordination/operations/send_session_input.rs` | senders to a worker; they use the text form that T003 splits off. `monitor_unreported.rs` passes over a unit without a session: on `main` its event then went to the coordinator, with a text that speaks to the worker. No event is stored for it, so a later look tells it once it has one. So `unreported_pr` is no event of a coordinator and has no class |
| `crates/micold-orchestrator/src/coordination/coordinator_runtime.rs` | `fresh` is visible to the module, for the tests of T010 |
| `crates/micold-orchestrator/tests/orchestrator/board.rs`, `crates/micold-orchestrator/tests/orchestrator/queue.rs`, `crates/micold-orchestrator/tests/orchestrator/worker_news.rs`, `crates/micold-orchestrator/tests/orchestrator/worker_pod_store.rs`, `crates/micold-orchestrator/tests/orchestrator/worker_pods/room.rs`, `crates/micold-orchestrator/tests/orchestrator/worker_tuning_evidence.rs` | expected a line when a grouped or quiet event was stored; they expect it when it is due (T009) |
| `crates/micold-orchestrator/tests/orchestrator/go_on.rs` | calls the worker form of `store_event_for` (T003) |

## Changed after the merge of `main` into the branch

| Path | Why |
|---|---|
| `crates/micold-orchestrator/src/coordination/main_ci_watch.rs`, `crates/micold-orchestrator/src/coordination/rules.rs` | senders to a coordinator that T003 does not list by name; they take `CoordinatorEvent` |
| `crates/micold-orchestrator/tests/orchestrator/main_ci.rs`, `crates/micold-orchestrator/tests/orchestrator/token_use_e2e.rs` | cases of those senders, changed for the times at which a line is typed |

## Named and not changed

- `T/main.rs`: `coordinator_wake` is a module of `worker_pods.rs`, whose rig it uses.
- `operations/record_parent_input.rs`, `data-model.md`: references in a task.
- `scripts/tests/documentation-set.test.sh`: T015 runs it.
