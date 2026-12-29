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

## At the close, over all of PR #3134

`plan-drift.sh` for M2a to M3c with the parent of `37e10c28d` and `37e10c28d` itself. Paths that a task or a drift file names in short (`orch/`, `core/`, `board_store.rs`)
are recorded there. The rest:

| Path | Reason |
|---|---|
| `crates/micold-core/src/platform/client_api/flow_refusal.rs`, `packages/protocol/schema/client-api.schema.json`, `packages/protocol/src/generated/client-api.ts` | T049 names the folder `client_api/`: the reason's type, and what `api-types.sh` writes from it. |
| `apps/client/src/i18n/en.json`, `apps/client/src/i18n/pl.json`, `apps/client/tests/i18n/access-refusals.test.ts`, `apps/client/tests/features/coordination/board.test.tsx` | T050: the card's texts in both languages, and the tests of the catalogs and the card. |
| `crates/micold-orchestrator/src/trackers/issues.rs`, `crates/micold-orchestrator/tests/orchestrator/issues.rs` | The start follows a renamed repository; a write does not, and says so. |
| `crates/micold-core/tests/structured_wire.rs`, `crates/micold-core/tests/terminal_backend.rs`, `crates/micold-daemon/tests/agy_structured.rs`, `crates/micold-daemon/tests/hold_resume.rs`, `crates/micold-daemon/tests/mcp_default_prompt.rs`, `crates/micold-daemon/tests/one_session_per_worktree.rs`, `crates/micold-daemon/tests/session_identity_env.rs`, `crates/micold-daemon/tests/session_start.rs`, `crates/micold-daemon/tests/session_survival.rs`, `crates/micold-daemon/tests/sessions/session_isolation.rs`, `crates/micold-daemon/tests/structured_permission_mode.rs`, `crates/micold-daemon/tests/structured_resume.rs`, `crates/micold-daemon/tests/structured_session.rs`, `crates/micold-orchestrator/tests/orchestrator/workspace_peers.rs` | The new field `flow` of a session's start, `None` there. |
| `crates/micold-orchestrator/tests/orchestrator/access_gate.rs`, `crates/micold-orchestrator/tests/unreported_pr.rs` | A claim takes a flow; the daemon of the test takes one. |
| `crates/micold-orchestrator/tests/hold_and_first/auto_fix_e2e.rs` | The words of the pull request's method are part of a step now, so the message holds them and does not begin with them. |
| `crates/micold-orchestrator/tests/orchestrator/worker_tuning_script.rs`, `crates/micold-orchestrator/tests/orchestrator/worker_tuning_secrecy.rs` | The played GitHub takes tokens of one form, since a start reads it. |
| `crates/micold-e2e/tests/workers/flow/project/wordcount.py` | The project of T068. |
| `crates/micold-orchestrator/tests/orchestrator/auto_fix.rs` | A start reads the project's flow from GitHub: the test's project moved to `github.com` with a played repository, and its daemon keeps flows. |
| `scripts/tests/ci-plan.test.sh` | The `workers` suite reads the fake model too, so `fake_model.rs` also selects the `workers` shard. |
