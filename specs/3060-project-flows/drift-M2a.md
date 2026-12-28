# Plan drift, M2a

`plan-drift.sh specs/3060-project-flows M2a origin/main`. The tasks use short names (`orch/`, `core/`, `orch-tests/`), so their files are listed
as `MISSING` and `UNPLANNED` at once. What no task names:

| Path | Reason |
|---|---|
| `board_store.rs`, `queue_store.rs`, `service.rs`, `runtime.rs` | The row in the board's transaction, the refusal on the task, and the address of GitHub that the orchestrator's options hold. |
| `crd.rs`, `worker_pods.rs` | The names of the variables that the template gives a worker (FR-021). |
| `project_access.rs`, `create_worktree.rs`, `start_capacity.rs`, `worker_calls.rs` | The access check reads the same GitHub as the flow. |
| `pr_watch.rs` | A repository beside another harness was looked for at the harness's URL. |
| `github_writes.rs`, `github_http.rs` | The one read of the labels moved to `flow_source.rs`; a request has a deadline. |
| `mcp/errors.rs`, `sessions/provider.rs`, `Cargo.toml` | The two codes; the search for `python3`; `tempfile` is no longer for tests alone. |
| `tests/orchestrator/**`, `tests/bounce_limit.rs` | A start needs a GitHub that can be read, and `claim` a flow. |
| `micold-e2e/tests/access/refusal.rs`, `scripts/ci/ci-kind-checks.txt` | A silent GitHub refuses a start now (FR-023). |
| `docs/user-guide/**`, `packages/protocol/**` | The guides that the plan's *Risks* ask for; generated types. |
