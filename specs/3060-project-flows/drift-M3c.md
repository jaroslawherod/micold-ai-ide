# Plan drift, M3c

`plan-drift.sh specs/3060-project-flows M3c <the merge of main>`. What M3c adds and no task of it names:

| Path | Reason |
|---|---|
| `crates/micold-e2e/src/trackers/fake_github.rs`, `src/sessions/fake_model.rs` | The fake GitHub answers as the model on kind (`/__model`), by the rules and the code of `micold-fake-model` (D80). T068 names `micold-fake-model` as the server: that would be another image, chart value and exception of the network policy, for the same answers. The helper `pull` scripts a pull request from a test of the same process. |
| `crates/micold-e2e/tests/coordinator/rig.rs`, `board.rs`, `prs.rs` | The owner's decision and the count of merge requests move from `board.rs` into the rig, which the `workers` suite has too. |
| `crates/micold-e2e/tests/tokens/support.rs` | A way to the fake GitHub, for the push of a project. |
| `scripts/ci/ci-kind-checks.txt`, `ci-kube-shards.json`, `ci-e2e-map.txt` | Each kind test is declared with its faster twins; the model's rules select the shard `workers`. |
| `crates/micold-orchestrator/src/coordination/pr_watch.rs`, `merge_gate.rs`, `queue.rs`, `coordinator_calls.rs`, `service.rs` | One address of GitHub for the coordination (D82): T066 goes to the merge in a process that sets no environment. |
| `crates/micold-orchestrator/tests/orchestrator/worker_pods.rs`, `worker_pods/done.rs`, `merged.rs` | With D82 their monitors read the fake GitHub too; the test of a merged pull request makes those reads fail, as they did before. |
| `crates/micold-core/tests/documentation_is_not_read.rs` | The two tests write a `README.md` of a project, which is not this repository's. |
| `docs/development/kube-e2e.md` | How the model of that test works, and what to do when a new CLI says things differently. |

`crates/micold-e2e/tests/workers/flow.rs` and the folder `flow/` are the test of T068: a module of its own beside `rows`, with the project's files and the rules as files, so
that both can be tried without a cluster.
