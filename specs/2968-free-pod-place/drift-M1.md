# Plan drift, M1

tasks.md writes paths with the prefixes `core/`, `orch/`, `e2e/` and `client/`, which the check does not expand: a file that a task names
with one is listed as `UNPLANNED` and its short name as `MISSING`. The paths below are what remains once they are expanded.

Files that no task names:

| Path | Reason |
|---|---|
| `crates/micold-core/src/coordination/worker_resize.rs`, `crates/micold-orchestrator/src/coordination/worker_resize.rs` | T008: a changed size (#2996) and a pod given back use the same stop; a row without a pod is not resized, and the resize shares the check for a session that begins. |
| `crates/micold-orchestrator/src/coordination/pod_ports.rs`, `daemons.rs`, `coordinator_hooks.rs` | T018: the driver's ports for stop, "is it away", "was it revoked" and restarting a session. |
| `crates/micold-orchestrator/src/coordination/announce.rs` | T009: room is announced by the same reckoning as a start. |
| `crates/micold-orchestrator/src/coordination/coordinator_pods.rs` | Red CI of d12326cf7: a look is dated after its link was read, so a clock leap between them replaces no healthy coordinator. |
| `crates/micold-orchestrator/src/workspaces/projects_store.rs` | Red CI of d12326cf7: a provisioned daemon that was removed places nothing. |
| `crates/micold-orchestrator/tests/orchestrator/worker_tuning_diagnostics.rs` | Red CI of d12326cf7: the test is adjusted to the pod being given back at once. |
| `crates/micold-orchestrator/src/coordination/worker_state.rs` | T031: the agent's view of a worker is made here, not in `host_room.rs`. |
| `crates/micold-core/src/access/enroll.rs` | T026: whether a daemon was revoked, which is the cause that its row shows. |
| `crates/micold-orchestrator/src/fleet/provisioning/fake.rs` | T011: the double answers `enrolled` as unknown. |
| `crates/micold-{core,orchestrator}/src/coordination/mod.rs`, `crates/micold-core/tests/main.rs` | The new modules. |
| `crates/micold-core/tests/{places,worker_place,worker_pod,worker_resize}.rs`, `crates/micold-core/src/coordination/board/room/tests.rs` | T003 to T005, T017: the crate keeps the tests of these modules in `tests/`, not beside the code. |
| `crates/micold-orchestrator/tests/orchestrator/{board,worker_pod_store,worker_tuning_resume}.rs`, `tests/fixtures/orchestrator/*/v0046.sql` | T002: the new columns and fields. |
| `apps/client/src/i18n/{en,pl}.json`, `apps/client/eslint-suppressions.json`, `apps/client/e2e/coordinator-workers.spec.ts` | T029, T032: the texts, three suppressions that are no longer needed, the geometry test. |
| `packages/protocol/` | T031: the regenerated types, their exports, and the mock's answer to **Start session**. |
| `crates/micold-e2e/tests/workers/rows.rs`, `scripts/ci/ci-kind-checks.txt` | T034: the kind test is row W3 of the suite that the script starts. |
| `specs/2968-free-pod-place/mockups/` | T032: the mockup. |
| `crates/micold-orchestrator/src/platform/runtime.rs`, `tests/orchestrator/ws_support.rs` | Review round 1: the test of a revoked daemon needs the real enrollment service. |
| `apps/client/src/features/coordination/ChildrenPane.tsx` | Review round 1: one time of the last activity in a row without a pod. After the merge with #3101 it stands in the table's column **Last activity**, as a relative time. |
| `docs/user-guide/web-client.md` | Review round 1: it said that a finished worker keeps its pod. |
| `specs/2968-free-pod-place/tdd/` | Review round 1: the record of the red runs. |

Paths of a task that did not change:

| Path | Reason |
|---|---|
| `crates/micold-orchestrator/src/fleet/directory.rs` | T019: what the daemon holds was already readable from it. |
| `crates/micold-core/src/fleet/daemon_instance/crd.rs` | T010: it generates the CRD from `spec.rs`, which has the field. |
| `crates/micold-orchestrator/tests/orchestrator/coordinator_calls.rs` | T030: there is no tool `list_children`. A worker's row is told by `list_queue` and `get_worker_diagnostics`; `worker_pods/done.rs` tests it on a pod that was given back. |

T034 says `maxInstances` 1. The kind test uses 2, because the coordinator's own pod takes one of them: one is left for workers.
