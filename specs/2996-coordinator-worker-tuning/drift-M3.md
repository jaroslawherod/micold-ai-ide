# Plan drift, M3

One row for each file that `scripts/autopilot/plan-drift.sh <feature-dir> M3 ed28d9307` does not match to a path in tasks.md. `planned`:
tasks.md names it by a short path (`core/`, `daemon/`, `orch/`, `{a,b}`); the `MISSING` lines are those short paths and `data-model.md`,
which T024 links.

| Path | Task | Reason |
|---|---|---|
| `crates/micold-core/src/fleet/daemon_instance/spec.rs`, `deploy/helm/micold/crds/daemoninstances.yaml` | T020 | planned |
| `crates/micold-core/src/fleet/daemon_instance/{mod,termination}.rs` | T020 | the reading of an end and the count of restarts have a file of their own: `reconcile.rs` is long already |
| `crates/micold-orchestrator/src/fleet/listener/executor.rs` | T021 | planned |
| `crates/micold-orchestrator/src/fleet/provisioning/fake_cluster.rs` | T019 (M2) | the last MINOR of M2's round 2: an ended pod holds back no `Recreate` |
| `crates/micold-core/src/platform/memory.rs`, `crates/micold-daemon/src/platform/memory.rs` | T022 | planned |
| `crates/micold-core/src/fleet/facts.rs`, `crates/micold-daemon/src/fleet/orchestrator_link/facts.rs` | T023 | planned |
| `crates/micold-daemon/src/fleet/facts_readings.rs`, `crates/micold-daemon/src/platform/server.rs` | T023 | here the readings of a report are taken, and here a daemon in a pod counts its start |
| `crates/micold-core/src/coordination/placement.rs`, `crates/micold-core/src/platform/protocol/messages.rs`, `crates/micold-orchestrator/src/fleet/link.rs`, `crates/micold-orchestrator/tests/orchestrator/{board,board_sessions,start_flow,ws_facts}.rs` | T023 | tests that write out a `DaemonFacts`, which has one field more |
| `crates/micold-orchestrator/migrations/{sqlite,postgres}/0040_worker_tuning.sql` | T024 | planned |
| `crates/micold-orchestrator/tests/fixtures/orchestrator/{sqlite,postgres}/v0040.sql` | T024 | the fixture that every migration needs |
| `crates/micold-core/src/coordination/{mod,worker_tuning}.rs` | T025 | planned |
| `crates/micold-orchestrator/src/coordination/{mod,worker_evidence_store}.rs`, `src/trackers/tokens.rs` | T026 | planned; the store hangs where the other stores do |
| `crates/micold-orchestrator/tests/orchestrator/worker_pod_store.rs` | T026 | in place of `store_suite.rs`: the rig with worker rows on both databases is here; the task line says so now |
| `crates/micold-orchestrator/src/workspaces/projects_store.rs` | T026 | the evidence goes with the project's row, in its transaction |
| `crates/micold-orchestrator/src/coordination/{beside_store,messages_store}.rs` | T027 | the insertion of a message into a transaction is one function now, which both stores use |
| `crates/micold-orchestrator/src/coordination/{worker_evidence,worker_pods}.rs`, `src/fleet/facts.rs` | T027 | planned; the driver reads one daemon's last report |
| `crates/micold-orchestrator/tests/orchestrator/worker_pods.rs`, `worker_pods/away.rs` | T027, T028 | the stand of the worker tests, which the two new files are modules of |
| `crates/micold-orchestrator/src/coordination/{board,messages}.rs` | T027 | fix of review A, round 1: the messages of one transaction have one pointer for each reader |
| `crates/micold-orchestrator/tests/orchestrator/worker_pods/room.rs` | T027 | the count of typed pointers is a helper that both use |
| `crates/micold-core/src/fleet/daemon_instance/reconcile.rs` | T020 | one function keeps the ends and restarts, also for a write that failed |

`worker_pods_store.rs`, which T027 named, is not touched: `worker_evidence_store.rs` (T026) holds the new columns of `worker_pods`. The task line
says so now.
