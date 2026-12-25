# Plan drift, M1

One row for each changed file that `scripts/autopilot/plan-drift.sh` does not match to a path in tasks.md. *Task* is the task
that covers the file; `planned` means that tasks.md names it by a short path; `none` is real drift, with its reason.

| Path | Task | Reason |
|---|---|---|
| `apps/client/e2e/coordinator-workers.spec.ts` | T043 | the script does not match this kind of path |
| `apps/client/src/components/ConfirmDialog.tsx` | T045 | a dialog's children had no translator, and focus goes back after it |
| `apps/client/src/components/UnsavedWorkList.tsx` | T045 | the script does not match this kind of path |
| `apps/client/src/features/coordinators/BoardItem.tsx` | T044 | the page of a worker's states; `WorkerPod.tsx`, `worker.ts` and `child.ts` are new |
| `apps/client/src/features/coordinators/BoardPane.tsx` | T044 | the page of a worker's states; `WorkerPod.tsx`, `worker.ts` and `child.ts` are new |
| `apps/client/src/features/coordinators/ChildrenPane.tsx` | T044 | the page of a worker's states; `WorkerPod.tsx`, `worker.ts` and `child.ts` are new |
| `apps/client/src/features/coordinators/CoordinatorPage.tsx` | T044 | the page of a worker's states; `WorkerPod.tsx`, `worker.ts` and `child.ts` are new |
| `apps/client/src/features/coordinators/Mark.tsx` | T044 | the page of a worker's states; `WorkerPod.tsx`, `worker.ts` and `child.ts` are new |
| `apps/client/src/features/coordinators/WorkerPod.tsx` | T044 | the page of a worker's states; `WorkerPod.tsx`, `worker.ts` and `child.ts` are new |
| `apps/client/src/features/coordinators/child.ts` | T044 | the page of a worker's states; `WorkerPod.tsx`, `worker.ts` and `child.ts` are new |
| `apps/client/src/features/coordinators/coordinatorCauseKey.ts` | T044 | the page of a worker's states; `WorkerPod.tsx`, `worker.ts` and `child.ts` are new |
| `apps/client/src/features/coordinators/worker.ts` | T044 | the page of a worker's states; `WorkerPod.tsx`, `worker.ts` and `child.ts` are new |
| `apps/client/src/features/session/errors.ts` | T041 | the text of the refusal `worker_daemon` and the like |
| `apps/client/src/features/settings/ProvisionedDaemons.tsx` | T045 | the script does not match this kind of path |
| `apps/client/src/i18n/en.json` | T044 | the page of a worker's states; `WorkerPod.tsx`, `worker.ts` and `child.ts` are new |
| `apps/client/src/i18n/pl.json` | T044 | the page of a worker's states; `WorkerPod.tsx`, `worker.ts` and `child.ts` are new |
| `apps/client/src/platform/returnFocus.ts` | T045 | a dialog's children had no translator, and focus goes back after it |
| `apps/client/tests/coordinators/coordinatorCauseKey.test.ts` | T044 | the page of a worker's states; `WorkerPod.tsx`, `worker.ts` and `child.ts` are new |
| `apps/client/tests/coordinators/workerPod.test.tsx` | T044 | the page of a worker's states; `WorkerPod.tsx`, `worker.ts` and `child.ts` are new |
| `apps/client/tests/i18n/refusal-reasons.test.ts` | T041 | the text of the refusal `worker_daemon` and the like |
| `apps/client/tests/settings/provisionedDaemons.test.tsx` | T045 | the script does not match this kind of path |
| `crates/micold-core/src/client_api/diff.rs` | T042 | a `ProvisionedSummary` literal: the new field |
| `crates/micold-core/src/daemon_instance/mod.rs` | T006 | exports the room reasons |
| `crates/micold-core/src/daemon_instance/room.rs` | T006 | new, the room reasons and `RoomPolicy`, split from `reconcile.rs` |
| `crates/micold-core/src/daemon_instance/workload.rs` | T007 | the Deployment of a worker instance |
| `crates/micold-core/src/mcp/errors.rs` | none | the refusals an agent can get had no row, so it was told "service error, retry later"; found by T046 |
| `crates/micold-core/src/naming.rs` | T016 | `is_valid_branch` is public, for the check of a start |
| `crates/micold-core/src/orchestrator/board.rs` | planned | tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `crates/micold-core/src/orchestrator/board/tests.rs` | T013 | the board's unit tests |
| `crates/micold-core/src/orchestrator/coordinator_pod.rs` | planned | tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `crates/micold-core/src/orchestrator/mod.rs` | T003, T010, T026, T040 | exports or wires a new module |
| `crates/micold-core/src/orchestrator/provisioning/failure.rs` | T006 | a refused pod is read as a room reason, in the supervisor both backends share |
| `crates/micold-core/src/orchestrator/provisioning/mod.rs` | T006 | a refused pod is read as a room reason, in the supervisor both backends share |
| `crates/micold-core/src/orchestrator/provisioning/state.rs` | T006 | a refused pod is read as a room reason, in the supervisor both backends share |
| `crates/micold-core/src/orchestrator/unit_ladder.rs` | planned | tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `crates/micold-core/src/orchestrator/unsaved.rs` | planned | tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `crates/micold-core/src/protocol/routing.rs` | T027 | protocol 130 and the routing of the new request |
| `crates/micold-core/src/protocol/version.rs` | T027 | protocol 130 and the routing of the new request |
| `crates/micold-core/src/work_order.rs` | T028 | the capability `unsaved-work/1`, and the check asked over the link |
| `crates/micold-core/tests/capacity_look.rs` | T040 | new, the tests of the tellable rule |
| `crates/micold-core/tests/main.rs` | T003, T010, T026, T040 | exports or wires a new module |
| `crates/micold-core/tests/schema_hash.rs` | T027 | protocol 130 and the routing of the new request |
| `crates/micold-daemon/migrations/postgres/0033_worker_pods.sql` | T001 | the script does not match this kind of path |
| `crates/micold-daemon/migrations/sqlite/0033_worker_pods.sql` | T001 | the script does not match this kind of path |
| `crates/micold-daemon/src/lib.rs` | T028 | declares and holds the keeper of what was not pushed |
| `crates/micold-daemon/src/listener/executor.rs` | planned | tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `crates/micold-daemon/src/orchestrator/announce.rs` | T040 | new, the look of research R7, split from `messages.rs` |
| `crates/micold-daemon/src/orchestrator/board.rs` | planned | tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `crates/micold-daemon/src/orchestrator/board_sessions.rs` | planned | tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `crates/micold-daemon/src/orchestrator/coordinator_calls.rs` | planned | tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `crates/micold-daemon/src/orchestrator/db/audit.rs` | T011 | the forms that take a transaction, and what is written beside the items (new) |
| `crates/micold-daemon/src/orchestrator/db/beside.rs` | T011 | the forms that take a transaction, and what is written beside the items (new) |
| `crates/micold-daemon/src/orchestrator/db/board.rs` | planned | tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `crates/micold-daemon/src/orchestrator/db/mod.rs` | T010 | declares the new store |
| `crates/micold-daemon/src/orchestrator/db/projects.rs` | planned | tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `crates/micold-daemon/src/orchestrator/db/provisioned.rs` | T011 | the forms that take a transaction, and what is written beside the items (new) |
| `crates/micold-daemon/src/orchestrator/db/units.rs` | T011 | the forms that take a transaction, and what is written beside the items (new) |
| `crates/micold-daemon/src/orchestrator/db/worker_pods.rs` | planned | tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `crates/micold-daemon/src/orchestrator/directory.rs` | T028 | the capability `unsaved-work/1`, and the check asked over the link |
| `crates/micold-daemon/src/orchestrator/mod.rs` | T018 | declares the new modules |
| `crates/micold-daemon/src/orchestrator/pod_ports.rs` | planned | tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `crates/micold-daemon/src/orchestrator/project_access.rs` | T016 | the access check with a limit of its own |
| `crates/micold-daemon/src/orchestrator/provisioning/crd.rs` | planned | tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `crates/micold-daemon/src/orchestrator/provisioning/fake_cluster.rs` | T006 | a refused pod is read as a room reason, in the supervisor both backends share |
| `crates/micold-daemon/src/orchestrator/provisioning/fake_instances.rs` | T002 | `FakeInstances`, which `PlayedListener` stands on |
| `crates/micold-daemon/src/orchestrator/provisioning/link_outcome.rs` | T018 | what the driver asks of the provisioner and of the link |
| `crates/micold-daemon/src/orchestrator/provisioning/mod.rs` | planned | tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `crates/micold-daemon/src/orchestrator/provisioning/service.rs` | T018 | what the driver asks of the provisioner and of the link |
| `crates/micold-daemon/src/orchestrator/provisioning/supervisor.rs` | T006 | a refused pod is read as a room reason, in the supervisor both backends share |
| `crates/micold-daemon/src/orchestrator/tokens.rs` | T016 | holds the worker service beside the coordinators' one |
| `crates/micold-daemon/src/orchestrator/unit_supervision.rs` | planned | tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `crates/micold-daemon/src/orchestrator/worker_calls.rs` | planned | tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `crates/micold-daemon/src/orchestrator/worker_loss.rs` | T035 | new, the unsaved work of a coordinator's workers, split from `coordinator_runtime.rs` |
| `crates/micold-daemon/src/orchestrator/worker_pods.rs` | planned | tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `crates/micold-daemon/src/orchestrator/ws.rs` | planned | tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `crates/micold-daemon/src/orchestrator_link/mod.rs` | T027 | protocol 130 and the routing of the new request |
| `crates/micold-daemon/src/server.rs` | T027 | protocol 130 and the routing of the new request |
| `crates/micold-daemon/src/state.rs` | T028 | declares and holds the keeper of what was not pushed |
| `crates/micold-daemon/src/unsaved_work.rs` | planned | tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `crates/micold-daemon/tests/fixtures/orchestrator/postgres/v0033.sql` | T001 | the store fixture every migration adds |
| `crates/micold-daemon/tests/fixtures/orchestrator/sqlite/v0033.sql` | T001 | the store fixture every migration adds |
| `crates/micold-daemon/tests/kube_adapters.rs` | T006 | the existing tests of the supervisor with the room policy |
| `crates/micold-daemon/tests/main.rs` | T003, T010, T026, T040 | exports or wires a new module |
| `crates/micold-daemon/tests/one_session_per_worktree.rs` | T028 | a test: only the orchestrator's link may ask what is unsaved |
| `crates/micold-daemon/tests/orchestrator/main.rs` | T003, T010, T026, T040 | exports or wires a new module |
| `crates/micold-daemon/tests/orchestrator/worker_pod_store.rs` | T010 | new, the store tests, instead of `store_suite.rs` |
| `crates/micold-daemon/tests/orchestrator/worker_pods/room.rs` | T037, T038, T039, T040 | the tests of room, split from `worker_pods.rs` |
| `crates/micold-daemon/tests/provisioned_store.rs` | T006 | the existing tests of the supervisor with the room policy |
| `crates/micold-daemon/tests/provisioning_client_api.rs` | T035 | the removal of a provisioned daemon asks for the loss |
| `crates/micold-daemon/tests/provisioning_failure.rs` | T006 | the existing tests of the supervisor with the room policy |
| `crates/micold-daemon/tests/provisioning_pod.rs` | T006 | the existing tests of the supervisor with the room policy |
| `crates/micold-daemon/tests/provisioning_secret_scan.rs` | T006 | the existing tests of the supervisor with the room policy |
| `crates/micold-daemon/tests/provisioning_stop_remove.rs` | T006 | the existing tests of the supervisor with the room policy |
| `crates/micold-daemon/tests/provisioning_supervisor.rs` | T006 | the existing tests of the supervisor with the room policy |
| `crates/micold-daemon/tests/provisioning_version.rs` | T006 | the existing tests of the supervisor with the room policy |
| `crates/micold-e2e/Cargo.toml` | T014 | the Rust suite behind the script's rows |
| `crates/micold-e2e/src/daemons.rs` | T014 | the Rust suite behind the script's rows |
| `crates/micold-e2e/tests/tokens/support.rs` | T014 | the Rust suite behind the script's rows |
| `crates/micold-e2e/tests/workers/crew.rs` | T014 | the Rust suite behind the script's rows |
| `crates/micold-e2e/tests/workers/main.rs` | T014 | the Rust suite behind the script's rows |
| `crates/micold-e2e/tests/workers/rows.rs` | T014 | the Rust suite behind the script's rows |
| `deploy/environments/e2e/workers.yaml` | T014 | the release of the shard, and the shard in the harness |
| `deploy/helmfile.yaml.gotmpl` | T014 | the environment `e2e-workers`: #2919 installs every kind release with helmfile, and came to main after the tasks were written |
| `docs/development/kube-e2e.md` | T014 | `e2e-workers` in the table of helmfile environments (#2919) |
| `docs/user-guide/agent-tools.md` | T046 | the script does not match this kind of path |
| `docs/user-guide/coordinators.md` | T046 | the script does not match this kind of path |
| `docs/user-guide/daemon-templates.md` | T046 | the script does not match this kind of path |
| `docs/user-guide/kubernetes-install.md` | T046 | the script does not match this kind of path |
| `docs/user-guide/provisioned-daemons.md` | T046 | the script does not match this kind of path |
| `packages/protocol/schema/client-api.schema.json` | T042 | the wire types and their generated and mocked forms |
| `packages/protocol/src/api.ts` | T042 | the wire types and their generated and mocked forms |
| `packages/protocol/src/generated/client-api.ts` | T042 | the wire types and their generated and mocked forms |
| `packages/protocol/src/mock/index.ts` | T042 | the wire types and their generated and mocked forms |
| `packages/protocol/src/real/RealOrchestratorApi.ts` | T042 | the wire types and their generated and mocked forms |
| `packages/protocol/tests/api.test.ts` | T042 | the wire types and their generated and mocked forms |
| `packages/protocol/tests/real/coordinators.test.ts` | T042 | the wire types and their generated and mocked forms |
| `scripts/e2e/e2e-kind.sh` | T014 | the release of the shard, and the shard in the harness |
| `scripts/tests/ci-plan.test.sh` | T014 | the release of the shard, and the shard in the harness |
| `scripts/tests/helmfile.test.sh` | T014 | renders `e2e-workers` like the other environments (#2919) |

One row for each path in tasks.md that the script does not match to a changed file.

| Path | Reason |
|---|---|
| `contracts/agent-tools.md` | a link to the contract, not a file to change |
| `contracts/client-api.md` | a link to the contract, not a file to change |
| `core/client_api/classify.rs` | changed: tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `core/client_api/messages.rs` | changed: tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `core/daemon_instance/reconcile.rs` | changed: tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `core/orchestrator/board.rs` | changed: tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `core/orchestrator/coordinator_pod.rs` | changed: tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `core/orchestrator/places.rs` | changed: tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `core/orchestrator/queue.rs` | changed: tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `core/orchestrator/unit_ladder.rs` | changed: tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `core/orchestrator/unsaved.rs` | changed: tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `core/orchestrator/worker_pod.rs` | changed: tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `core/protocol/messages.rs` | changed: tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `crates/micold-daemon/tests/clone_restart.rs` | T017 needed no protocol change (decision in the ledger): its tests are in `worker_pods.rs` |
| `crates/micold-daemon/tests/orchestrator/store_suite.rs` | T010: the store tests are in `worker_pod_store.rs` |
| `daemon/listener/executor.rs` | changed: tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `daemon/unsaved_work.rs` | changed: tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `data-model.md` | a link to the design, not a file to change |
| `deploy/helm/micold/README.md` | T008: the README does not name the number of places, so nothing in it was wrong |
| `orch/board_sessions.rs` | changed: tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `orch/coordinator_calls.rs` | changed: tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `orch/coordinator_hooks.rs` | changed: tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `orch/coordinator_runtime.rs` | changed: tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `orch/db/board.rs` | changed: tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `orch/db/projects.rs` | changed: tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `orch/db/worker_pods.rs` | changed: tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `orch/feed.rs` | T042: the feed sends what `view.rs` and the summaries hold, with no change |
| `orch/messages.rs` | changed: tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `orch/pod_ports.rs` | changed: tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `orch/provisioning/crd.rs` | changed: tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `orch/provisioning/mod.rs` | changed: tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `orch/queue.rs` | changed: tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `orch/unit_supervision.rs` | changed: tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `orch/view.rs` | T042: the view is built in `worker_calls.rs`, `ws.rs` and `coordinator_calls.rs` |
| `orch/worker_calls.rs` | changed: tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `orch/worker_pods.rs` | changed: tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |
| `orch/ws.rs` | changed: tasks.md writes the short prefix `orch/`, `daemon/` or `core/` |

## At the close, against the squash

Run again as `plan-drift.sh specs/2915-worker-pods M1 2af8aa09d^ 2af8aa09d`. Before the merge, main moved the code into product
folders and the orchestrator into its own crate (#2914, #2938), so the paths differ from those above and in tasks.md. The files are
the same ones, by name.

**Changed, listed above or in tasks.md under the earlier path:** `apps/client/src/features/coordination/BoardItem.tsx`, `apps/client/src/features/coordination/BoardPane.tsx`, `apps/client/src/features/coordination/ChildrenPane.tsx`, `apps/client/src/features/coordination/CoordinatorPage.tsx`, `apps/client/src/features/coordination/Mark.tsx`, `apps/client/src/features/coordination/WorkerPod.tsx`, `apps/client/src/features/coordination/child.ts`, `apps/client/src/features/coordination/coordinatorCauseKey.ts`, `apps/client/src/features/coordination/worker.ts`, `apps/client/src/features/fleet/ProvisionedDaemons.tsx`, `apps/client/src/platform/api/errors.ts`, `apps/client/src/ui/ConfirmDialog.tsx`, `apps/client/src/ui/UnsavedWorkList.tsx`, `apps/client/tests/features/coordination/coordinatorCauseKey.test.ts`, `apps/client/tests/features/coordination/workerPod.test.tsx`, `apps/client/tests/features/fleet/provisionedDaemons.test.tsx`, `crates/micold-core/src/coordination/board.rs`, `crates/micold-core/src/coordination/board/tests.rs`, `crates/micold-core/src/coordination/coordinator_pod.rs`, `crates/micold-core/src/coordination/mod.rs`, `crates/micold-core/src/coordination/unit_ladder.rs`, `crates/micold-core/src/coordination/work_order.rs`, `crates/micold-core/src/fleet/daemon_instance/mod.rs`, `crates/micold-core/src/fleet/daemon_instance/room.rs`, `crates/micold-core/src/fleet/daemon_instance/workload.rs`, `crates/micold-core/src/fleet/provisioning/failure.rs`, `crates/micold-core/src/fleet/provisioning/mod.rs`, `crates/micold-core/src/fleet/provisioning/state.rs`, `crates/micold-core/src/platform/client_api/diff.rs`, `crates/micold-core/src/platform/mcp/errors.rs`, `crates/micold-core/src/platform/protocol/routing.rs`, `crates/micold-core/src/platform/protocol/version.rs`, `crates/micold-core/src/workspaces/mod.rs`, `crates/micold-core/src/workspaces/naming.rs`, `crates/micold-core/src/workspaces/unsaved.rs`, `crates/micold-daemon/src/fleet/orchestrator_link/mod.rs`, `crates/micold-daemon/src/platform/server.rs`, `crates/micold-daemon/src/platform/state.rs`, `crates/micold-daemon/src/workspaces/mod.rs`, `crates/micold-daemon/src/workspaces/unsaved_work.rs`, `crates/micold-e2e/src/fleet/daemons.rs`, `crates/micold-orchestrator/migrations/postgres/0033_worker_pods.sql`, `crates/micold-orchestrator/migrations/sqlite/0033_worker_pods.sql`, `crates/micold-orchestrator/src/access/project_access.rs`, `crates/micold-orchestrator/src/coordination/announce.rs`, `crates/micold-orchestrator/src/coordination/board.rs`, `crates/micold-orchestrator/src/coordination/board_sessions.rs`, `crates/micold-orchestrator/src/coordination/coordinator_calls.rs`, `crates/micold-orchestrator/src/coordination/mod.rs`, `crates/micold-orchestrator/src/coordination/pod_ports.rs`, `crates/micold-orchestrator/src/coordination/unit_supervision.rs`, `crates/micold-orchestrator/src/coordination/worker_calls.rs`, `crates/micold-orchestrator/src/coordination/worker_loss.rs`, `crates/micold-orchestrator/src/coordination/worker_pods.rs`, `crates/micold-orchestrator/src/fleet/directory.rs`, `crates/micold-orchestrator/src/fleet/listener/executor.rs`, `crates/micold-orchestrator/src/fleet/provisioned_store.rs`, `crates/micold-orchestrator/src/fleet/provisioning/crd.rs`, `crates/micold-orchestrator/src/fleet/provisioning/fake_cluster.rs`, `crates/micold-orchestrator/src/fleet/provisioning/fake_instances.rs`, `crates/micold-orchestrator/src/fleet/provisioning/link_outcome.rs`, `crates/micold-orchestrator/src/fleet/provisioning/mod.rs`, `crates/micold-orchestrator/src/fleet/provisioning/service.rs`, `crates/micold-orchestrator/src/fleet/provisioning/supervisor.rs`, `crates/micold-orchestrator/src/platform/runtime.rs`, `crates/micold-orchestrator/src/platform/ws.rs`, `crates/micold-orchestrator/src/trackers/tokens.rs`, `crates/micold-orchestrator/tests/fixtures/orchestrator/postgres/v0033.sql`, `crates/micold-orchestrator/tests/fixtures/orchestrator/sqlite/v0033.sql`, `crates/micold-orchestrator/tests/kube_adapters.rs`, `crates/micold-orchestrator/tests/orchestrator/main.rs`, `crates/micold-orchestrator/tests/orchestrator/worker_pod_store.rs`, `crates/micold-orchestrator/tests/orchestrator/worker_pods.rs`, `crates/micold-orchestrator/tests/orchestrator/worker_pods/room.rs`, `crates/micold-orchestrator/tests/provisioned_store.rs`, `crates/micold-orchestrator/tests/provisioning_client_api.rs`, `crates/micold-orchestrator/tests/provisioning_failure.rs`, `crates/micold-orchestrator/tests/provisioning_pod.rs`, `crates/micold-orchestrator/tests/provisioning_secret_scan.rs`, `crates/micold-orchestrator/tests/provisioning_stop_remove.rs`, `crates/micold-orchestrator/tests/provisioning_supervisor.rs`, `crates/micold-orchestrator/tests/provisioning_version.rs`.

**Changed, listed nowhere above by name:**

| Path | Reason |
|---|---|
| `crates/micold-core/src/access/enroll.rs` | none: `revoke_if_enrolled`, for the pod of a start without room, whose daemon never enrolled (red kind row W4) |
| `crates/micold-core/src/platform/mcp/tools.rs` | named in tasks.md as `core/mcp/tools.rs` |
| `crates/micold-orchestrator/src/access/audit_store.rs` | was `audit.rs` in `crates/micold-daemon/src/orchestrator/db/` |
| `crates/micold-orchestrator/src/coordination/beside_store.rs` | was `beside.rs` in `crates/micold-daemon/src/orchestrator/db/` |
| `crates/micold-orchestrator/src/coordination/board_store.rs` | was `board.rs` in `crates/micold-daemon/src/orchestrator/db/` |
| `crates/micold-orchestrator/src/coordination/coordinator_runtime_store.rs` | was `coordinator_runtime.rs` in `crates/micold-daemon/src/orchestrator/db/` |
| `crates/micold-orchestrator/src/coordination/messages_store.rs` | was `messages.rs` in `crates/micold-daemon/src/orchestrator/db/` |
| `crates/micold-orchestrator/src/coordination/queue_store.rs` | was `queue.rs` in `crates/micold-daemon/src/orchestrator/db/` |
| `crates/micold-orchestrator/src/coordination/units_store.rs` | was `units.rs` in `crates/micold-daemon/src/orchestrator/db/` |
| `crates/micold-orchestrator/src/coordination/worker_pods_store.rs` | was `worker_pods.rs` in `crates/micold-daemon/src/orchestrator/db/` |
| `crates/micold-orchestrator/src/workspaces/projects_store.rs` | was `projects.rs` in `crates/micold-daemon/src/orchestrator/db/` |
| `crates/micold-orchestrator/tests/listener_reconcile.rs` | named in tasks.md under `crates/micold-daemon/tests/` |
| `crates/micold-orchestrator/tests/orchestrator/store_migrations.rs` | named in tasks.md under `crates/micold-daemon/tests/` |
| `docs/user-guide/daemon-configuration.md` | T046: auto-start came to main meanwhile, and the page says how it waits for a place |

**Named in tasks.md, moved:** `crates/micold-core/src/mcp/tools.rs`, `crates/micold-daemon/tests/crd_provisioner.rs`, `crates/micold-daemon/tests/listener_reconcile.rs`, `crates/micold-daemon/tests/orchestrator/store_migrations.rs`, `crates/micold-daemon/tests/orchestrator/worker_pods.rs`.
