---
feature: 3110-memory-request
loop: inside-out
profile: .specify/memory/tdd-profile.md
planned_at: 723f1d2f3
updated_at: 723f1d2f3
suite_baseline: green
---

# Test List: Tune a pod's memory request separately from its limit

The behaviors are the test tasks of [tasks.md](../tasks.md), which name each case; this list keeps their state. Evidence:
[cycle-log.md](cycle-log.md). A task that implements one is ticked with it.

| id | behavior | traces | tasks | state | test |
|---|---|---|---|---|---|
| U1 | A listener upgrade over unchanged values changes no hash and makes no action | FR-007 | T001 | BASELINE | `daemon_instance/spec.rs`, `listener_reconcile.rs` |
| U2 | A role's memory limit above its request reaches the pod; one below it is refused | FR-001, FR-002 | T002, T003 | DONE | `daemon_instance/spec.rs`, `provisioning/{pod,settings}.rs`, `chart-listener.test.sh` |
| U3 | The request in force is the project's, the template's or the limit, never above the limit | FR-003 to FR-007 | T004, T005 | DONE | `daemon_instance/worker_settings.rs`, `worker_tuning/proposal.rs` |
| U4 | Both numbers go into a pod and are read back; a placed pod stays | FR-001, FR-008 | T006, T007 | DONE | `daemon_instance/{reconcile,workload}.rs`, `listener_reconcile.rs` |
| U5 | An eviction for want of memory is told from another one, with the request | FR-018 | T008, T009 | DONE | `daemon_instance/termination.rs` |
| U6 | Room is asked for by the request, by the limit only for a quota that counts it | FR-009 | T010, T011 | DONE | `daemon_instance/room.rs`, `tests/worker_resize.rs` |
| U7 | The rules between the two values, and what a raise of the request needs | FR-013, FR-017 | T013, T014 | DONE | `worker_tuning/proposal.rs` |
| U8 | Evidence is kept per request in force | FR-018 | T015 to T017 | DONE | `worker_tuning.rs`, `worker_pod_store.rs`, `worker_tuning_evidence.rs`, `store_migrations.rs` |
| U9 | A request is confirmed, written, reverted and listed apart from the limit | FR-006, FR-014 to FR-016 | T018, T019 | DONE | `worker_tuning_{write,changes}.rs`, `kube_adapters.rs` |
| U10 | Diagnostics, the feed and the wait for room say both values | FR-008 to FR-012 | T020, T021 | DONE | `tests/worker_resize.rs`, `worker_settings_view.rs`, `worker_pods/resize.rs`, `worker_tuning_{proposals,diagnostics}.rs` |
| U11 | The tools and the prompt say what each value does | FR-019 | T022 | DONE | `role_prompt_contract.rs`, `mcp_tools_catalog.rs` |
| A1 | A request and a larger limit are confirmed, and a revert of the limit cuts the request | FR-013, FR-014 | T024 | DONE | `worker_tuning_e2e.rs` |
| A2 | The app shows both values and both proposals | FR-010 to FR-012 | T026 to T028 | DONE | cycle 7, 8 |
| A3 | On kind a template's and a project's two values are in the pod, and room goes by the request | FR-021 | T030, T031 | in CI | T7 and T8 need a cluster; their twins were seen red (cycle 9) |

## Verification commands

- `scripts/dev/build-lock.sh cargo test -p micold-core --lib` and `--test main -- worker_resize daemon_instance_crd`
- `scripts/dev/build-lock.sh cargo test -p micold-orchestrator --test listener_reconcile`
- `bash scripts/tests/chart-listener.test.sh` (needs helm)
- `scripts/dev/build-lock.sh cargo test -p micold-orchestrator --test orchestrator -- worker_ store_migrations` and `--test main -- kube_`;
  with `MICOLD_TEST_POSTGRES_URL` set at build time on PostgreSQL too
