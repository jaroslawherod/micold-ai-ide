# Plan drift, M3a

`plan-drift.sh specs/3060-project-flows M3a origin/main` also lists all of M2a and M2b, which are on the same branch (drift-M2a.md, drift-M2b.md). What
M3a adds and no task of it names:

| Path | Reason |
|---|---|
| `orch/coordination/daemons.rs`, `start_flow.rs`, `operations/create_worktree.rs`, `orch/fleet/link_start.rs`, `orch/fleet/directory.rs` and `directory/for_coordination.rs`, `orch/sessions/create_session.rs` | Both kinds of starts, in a pod of its own and on a shared daemon, go through one start path; the flow is handed there, before anything is made. T057 names only the pod's caller. |
| `orch/coordination/board_sessions.rs`, `queue.rs` | The session that replaces one that does not come back runs by the same flow. |
| `orch/fleet/link.rs` | The daemon's report of a missing flow is answered when it links. |
| `orch/coordination/service.rs` | It holds the store of the flows. |
| `core/platform/mcp/errors.rs` | The refusals `daemon_too_old`, which names the release that is needed, and `flow_refused`, which passes on what the host said of a flow it does not take. |
| `docs/user-guide/agent-tools.md` | Its table of the refusals has both, as a coordinator gets them from `start_task` (Principle VII). |
| `core/workspaces/project.rs` | The name that a workspace root is listed by, which the daemon wrote alone, is read by the board and the resume too (review round 2). |
| `daemon/sessions/resume.rs` | A worker over several repositories is resumed after a restart once the daemon knows them again (review round 2). |
| `core/coordination/work_order.rs` | `CAP_TASK_FLOW`, the capability `task-flow/1`, beside the other capabilities. |
| `core/platform/protocol/routing.rs` | `PutTaskFlow` has a route, as every message; its test builds each message. |
| `core/platform/protocol/version.rs` | The protocol is 136, with what changed. |
| `crates/micold-daemon/Cargo.toml` | The test target `task_flows`. |
| `daemon/coordination/mod.rs`, `daemon/platform/mod.rs` | They name the new modules. |
| `orch/sessions/restart_session.rs` | The flow is given after the access, before the restart (review round 1). |
| `orch-tests/board_sessions.rs`, `start_flow.rs`, `ws_session_token.rs`, `coordinator_calls.rs`, `support.rs` | The replaced session, the refusals of a flow, the order of access and flow, the hook receiver of a daemon in the test's process (review round 1). |
| `orch-tests/ws_clone_token.rs` | Its helper `daemon_set_up` is visible to `ws_session_token.rs`, whose test of the order of access and flow needs the same daemon (review round 1). |
| `core/coordination/role_prompt.rs` | The worker's text from the flow. M3b rewrites the words. |
| `core/sessions/session.rs`, `core/workspaces/store.rs`, `daemon/platform/catalog.rs` | A session keeps the name of its flow over a restart of the daemon. |
| `daemon/sessions/hooks.rs` | `env` of the `--settings` file. |
| `daemon/platform/server.rs`, `daemon/workspaces/ops.rs`, `workspace_root.rs`, `daemon/fleet/orchestrator_link/mod.rs` | The message, the flow's end with its workspace, the capability `task-flow/1`. |
| `crates/micold-daemon/tests/task_flows.rs` | What the daemon answers over its connection, and the settings file, which the stand of `flow_worker.rs` has not. A target of its own, because it changes `PATH`. |
| `orch-tests/worker_pods.rs`, `hold_and_first.rs`, `worker_news.rs`, `ws_default_models.rs` | Daemons that run in the test's process are given who keeps the flows, as `server.rs` does; one can be of a release that runs none. |
| `core/tests/documentation_is_not_read.rs` | `flow_start.rs` of M2a writes a `README.md` into a repository of its own; the check failed on the branch since then. |
| `core/sessions/terminal.rs` | `LaunchSpec.flow`, the digest that tells one launch from another. |
| `orch/platform/ws.rs`, and the test modules in `orch/fleet/watch.rs`, `orch/sessions/host.rs`, `core/sessions/provider.rs` | They build the changed messages: `flow: None`, `flow_missing: None`. |
| Tests of core, the daemon and the orchestrator that build the changed messages, `schema_hash.rs`, `protocol_roundtrip.rs` | `flow: None`, `flow_missing: None`; the version is 136. |

The check resolves no short name of tasks.md (`core/…`, `daemon/…`, `orch/…`, `orch-tests/…`, `contracts/runtime.md`), so it lists such a file as `MISSING` and
as `UNPLANNED` at once; each of them is in the diff. `.claude/settings.json` and `CLAUDE.md` are what T058 says of a branch in the guide, no files to change here.
