# Plan drift, M2a

`plan-drift.sh specs/3060-project-flows M2a origin/main`. The tasks use short names (`orch/`, `core/`, `orch-tests/`), so their files are listed
as `MISSING` and `UNPLANNED` at once. What no task names:

| Path | Reason |
|---|---|
| `board_store.rs`, `queue_store.rs`, `service.rs`, `runtime.rs` | The row in the board's transaction, the refusal on the task, and the address of GitHub that the orchestrator's options hold. |
| `crd.rs`, `worker_pods.rs` | The names of the variables that the template gives a worker (FR-021). |
| `project_access.rs`, `create_worktree.rs`, `start_capacity.rs`, `worker_calls.rs` | The access check reads the same GitHub as the flow. |
| `pr_watch.rs` | A repository beside another harness was looked for at the harness's URL. |
| `github_writes.rs`, `github_http.rs` | The one read of the labels moved to `flow_source.rs`; a request has a deadline, a reader keeps its connections and follows a renamed repository, but not a transferred issue. |
| `mcp/errors.rs`, `sessions/provider.rs`, `Cargo.toml` | The two codes; the search for `python3`; `tempfile` is no longer for tests alone. |
| `tests/orchestrator/**`, `tests/bounce_limit.rs` | A start needs a GitHub that can be read, and `claim` a flow. |
| `micold-e2e/tests/access/refusal.rs`, `scripts/ci/ci-kind-checks.txt` | A silent GitHub refuses a start now (FR-023). |
| `coordinator_calls.rs`, `operations/mod.rs` | They call the access check and `claim`, whose arguments grew: the address of GitHub and the flow. |
| `core/coordination/mod.rs`, `orch/coordination/mod.rs`, `core/platform/client_api/mod.rs` | The new modules are declared there. |
| `core/platform/client_api/messages.rs`, and `task_row` in `queue.rs` | **T049 of M2b, built here.** T040 regenerates the client types, and `FlowRefusal` gets into them only through a message that has it. T049 is ticked; T048 sees its tests red by setting the field to `None` for one run. |
| `tests/fixtures/orchestrator/{sqlite,postgres}/v0043.sql` | The migration tests compare the schema after each migration with such a file. |
| `docs/user-guide/**`, `packages/protocol/**` | The guides that the plan's *Risks* ask for; generated types. |
