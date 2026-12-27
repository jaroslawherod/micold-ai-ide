# Plan drift, M2

One row for each file that `scripts/autopilot/plan-drift.sh <feature-dir> M2 a76a8230` does not match to a path in tasks.md. `planned`:
tasks.md names it by a short path (`core/`, `orch/`, `{a,b}`); the `MISSING` lines are those short paths, the contract that T012 links,
and the names of files inside the config Secret (`daemon.toml`, `worker.toml`).

| Path | Task | Reason |
|---|---|---|
| `crates/micold-core/src/fleet/daemon_instance/{reconcile,spec,worker_settings,workload}.rs` | T012 to T015, T018 | planned |
| `crates/micold-core/src/fleet/daemon_instance/mod.rs` | T018 | exports the new status type |
| `crates/micold-core/src/fleet/daemon_instance/room.rs` | T015 | here the condition `PodScheduled=False` is read, so here `SchedulingGated` is told from `Unschedulable` |
| `crates/micold-core/src/fleet/provisioning/pod.rs` | T014 | planned; its seed container takes `worker.toml` along to where the daemon reads |
| `crates/micold-orchestrator/src/fleet/listener/{executor,store}.rs` | T017, T018 | planned; `run.rs` needed no change: a pass already ends with the shortest wait that `plan` asked for |
| `crates/micold-orchestrator/src/fleet/listener/mod.rs` | T017 | the watches are started here; with a backoff, for a cluster whose new CRD is not applied yet |
| `crates/micold-orchestrator/src/fleet/provisioning/{cluster,cluster_rest,fake_cluster}.rs` | T016, T017 | planned |
| `crates/micold-orchestrator/src/fleet/provisioning/pod.rs`, `tests/pod_unreachable.rs` | T014 | the new input of the pod builder, which is no worker's there |
| `crates/micold-orchestrator/tests/{kube_adapters,provisioning_cluster_rest}.rs` | T017 | the adapters' own tests: values that are not read, a pod's age and its time to go |
| `crates/micold-orchestrator/tests/orchestrator/worker_pods.rs`, `worker_pods/{away,room}.rs` | T018 | the status has grown, so clippy wants it boxed in a test's enum; nothing else |
| `deploy/helm/micold/crds/daemoninstances.yaml` | T018 | planned |
| `scripts/ci/{ci-kind-checks.txt,ci-kube-shards.json}` | T019 | the declaration that every kind test needs |
| `crates/micold-orchestrator/src/workspaces/projects_store.rs`, `docs/user-guide/daemon-templates.md` | T008, T010 (M1) | the last two MINOR findings of M1's round 2: a test, and an upgrade note that said too much |
