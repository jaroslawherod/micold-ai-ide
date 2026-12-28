# Plan drift, M10

One row for each file that `scripts/autopilot/plan-drift.sh <feature-dir> M10 <base>` does not match to a path in tasks.md, and what became of a path that is gone.

| Path | Task | Reason |
|---|---|---|
| `orch/coordination/worker_status.rs` | T074 | not made: the seam is `worker_state.rs` of #2995 (D42) |
| `worker_resize.rs` (in `coordination/`) | T075 | unchanged: the mark and the report come out of M8 and #2995; the test is in `worker_tuning_resume.rs` |
| `tests/orchestrator/secrecy.rs` | T078 | the test is in `worker_tuning_secrecy.rs`, beside the stand with worker pods that it needs |
| `crates/micold-core/src/coordination/worker_tuning.rs` | T074 | a failure that waits for the message of the turn it cut off |
| `crates/micold-orchestrator/src/coordination/unit_supervision.rs` | T074 | `worker_interrupted` has the reason; whether a worker is in a turn |
| `crates/micold-orchestrator/src/coordination/queue.rs` | T074 | hands the failure to that message |
| `crates/micold-orchestrator/src/coordination/worker_diagnostics.rs` | T074 | a test value has the new field |
| `crates/micold-orchestrator/src/coordination/worker_proposals.rs` | T078 | the user's note is masked |
| `crates/micold-orchestrator/tests/orchestrator/messages.rs`, `crates/micold-orchestrator/tests/orchestrator/worker_pod_store.rs` | T074 | test values have the new fields |
| `crates/micold-orchestrator/tests/orchestrator/worker_pods.rs`, `crates/micold-orchestrator/tests/orchestrator/worker_pods/away.rs` | T074, T078 | the module, and a worker in its turn as a helper |
| `crates/micold-orchestrator/tests/orchestrator/worker_tuning_evidence.rs`, `crates/micold-orchestrator/tests/orchestrator/worker_tuning_resume.rs` | T074, T075 | the tests |
| `crates/micold-orchestrator/tests/orchestrator/worker_tuning_proposals.rs`, `crates/micold-orchestrator/tests/orchestrator/worker_tuning_changes.rs` | T078 | two helpers are shared |
| `docs/user-guide/agent-tools.md`, `.claude/skills/coordinator/SKILL.md` | T074 | what `worker_interrupted` says now |
| `crates/micold-e2e/tests/workers/proposals.rs`, `crates/micold-e2e/tests/workers/crew.rs`, `crates/micold-e2e/tests/workers/rows.rs`, `crates/micold-e2e/tests/workers/main.rs`, `crates/micold-e2e/src/fleet/cluster.rs` | T076, T077 | the helpers of `tuning.rs`: a proposal and its answer, tools opened again, a command in a kind node |
| `scripts/ci/ci-kube-shards.json`, `scripts/ci/ci-e2e-map.txt`, `.github/workflows/ci.yml`, `scripts/tests/ci-plan.test.sh`, `scripts/tests/e2e-inventory.test.sh`, `docs/development/kube-e2e.md` | T076, T077 | the shard `workers2`: the tests do not fit the time of `workers` (D87) |
| `scripts/ci/ci-kind-checks.txt`, `scripts/e2e/e2e-kind-workers.sh` | T076, T077 | the shard `workers2` runs the second part of the suite and is one of the kind checks (D87) |
| `quickstart.md` | T077 | named as what is run: its steps are the tests `tuning::t3` to `t6`; only the time of step 9 is corrected |
| `crates/micold-orchestrator/tests/orchestrator/worker_tuning_secrecy.rs` | T078 | the test (see `secrecy.rs` above) |
| `crates/micold-orchestrator/src/coordination/messages.rs`, `crates/micold-orchestrator/src/platform/runtime.rs` | T074 | hand over how often the daemon started in its pod (review A, A1) |
| `scripts/ci/ci-e2e-map.txt`, `scripts/ci/ci-kind-checks.txt` | T076 | found at close: the new shard `workers2` and the declaration that every kind test needs |
