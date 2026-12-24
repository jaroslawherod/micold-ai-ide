# Plan drift, M1

One row for each changed file that `scripts/autopilot/plan-drift.sh` does not match to a path in tasks.md, after the merge of
main at 53334a3d6. The script knows no `.tsx`, `.ts`, `.sql`, `.py`, `.json` or `.txt` path, so many of them are planned. *Task*
is the task that covers the file; `none` is real drift, with its reason.

| Path | Task | Reason |
|---|---|---|
| `apps/client/e2e/coordinator-board.spec.ts` | T019 | `.ts` is not in the script's list of endings |
| `apps/client/src/components/DocsLink.tsx` | T027 | the user guide link beside the refusal; its anchor moved to `TextLink.tsx` |
| `apps/client/src/components/TextLink.tsx` | T027 | new, the link in a sentence that both links of a refusal use |
| `apps/client/src/features/coordinators/BoardItem.tsx` | T027 | `.tsx` is not in the script's list of endings |
| `apps/client/src/features/coordinators/StartRefusal.tsx` | T027 | new, the refusal under a board item, split out of `BoardItem.tsx` |
| `apps/client/src/features/coordinators/board.ts` | T027 | the text keys of each missing item |
| `apps/client/src/features/settings/openProjectSettings.ts` | T027 | new, the link to the project's settings |
| `apps/client/src/platform/docs.ts` | T027 | `.ts` is not in the script's list of endings |
| `apps/client/tests/coordinators/board.test.tsx` | T019 | `.tsx` is not in the script's list of endings |
| `apps/client/tests/i18n/access-refusals.test.ts` | T019 | `.ts` is not in the script's list of endings |
| `crates/micold-core/src/mcp/policy.rs` | T024 | the policy row of `start_capacity` with a project, an exhaustive match |
| `crates/micold-core/src/orchestrator/board.rs` | T024 | `full_for`, taken out of the start's check so that `start_capacity` decides the same |
| `crates/micold-core/src/protocol/messages.rs` | T012 | `CoordinatorCallError.access`; the task names the type, not its file |
| `crates/micold-core/tests/protocol_roundtrip.rs` | T009 | pins the protocol version, which the task raises |
| `crates/micold-core/tests/schema_hash.rs` | T009 | pins the protocol version, which the task raises |
| `crates/micold-daemon/migrations/postgres/0029_start_refusal.sql` | T020 | `.sql` is not in the script's list of endings |
| `crates/micold-daemon/migrations/sqlite/0029_start_refusal.sql` | T020 | `.sql` is not in the script's list of endings |
| `crates/micold-daemon/src/mcp/peer.rs` | none | review A F1: a coordinator's call that starts a worker waits longer than a start takes |
| `crates/micold-daemon/src/orchestrator/coordinator_runtime.rs` | T009 | a `Candidate` literal: the new field |
| `crates/micold-daemon/src/orchestrator/db/board.rs` | T020 | the board's write of a task clears the stored refusal once it leaves TODO |
| `crates/micold-daemon/src/orchestrator/facts.rs` | T009 | a `DaemonFacts` literal in a test: the new field |
| `crates/micold-daemon/src/orchestrator/github_writes.rs` | T021 | `repository`, the read of `GET /repos/{owner}/{name}` through `GhRest` |
| `crates/micold-daemon/src/orchestrator/link.rs` | T009 | a `DaemonFacts` literal in a test: the new field |
| `crates/micold-daemon/src/orchestrator/messages.rs` | T004 | a directory made without the token store resumed a worker with no token (D19) |
| `crates/micold-daemon/src/orchestrator/mod.rs` | T021 | declares `project_access`; `token_changes`, so that an order and a token's replacement do not cross |
| `crates/micold-daemon/src/orchestrator/pr_watch.rs` | T004 | as `messages.rs`: a worker resumed by the pull request watch |
| `crates/micold-daemon/src/orchestrator_link/dial.rs` | none | review A F1: the end of the link ends the calls that wait on it |
| `crates/micold-daemon/src/orchestrator_link/facts.rs` | T009 | a `DaemonFacts` literal in a test: the new field |
| `crates/micold-daemon/src/state.rs` | T010 | the daemon's state holds what its configuration says of an author |
| `crates/micold-daemon/tests/fixtures/orchestrator/postgres/v0029.sql` | T020 | the store fixture every migration adds |
| `crates/micold-daemon/tests/fixtures/orchestrator/sqlite/v0029.sql` | T020 | the store fixture every migration adds |
| `crates/micold-daemon/tests/mcp/mcp_depth_limit.rs` | T017 | the fixture with a coordinator session that `mcp_start_capacity.rs` uses |
| `crates/micold-daemon/tests/mcp/mcp_start_capacity.rs` | T017 | the daemon's side of `start_capacity` with a project |
| `crates/micold-daemon/tests/orchestrator/access_start.rs` | T004, T017 | the hand-over to a started worker, and the orchestrator's side of `start_capacity` with a project |
| `crates/micold-daemon/tests/orchestrator/board.rs` | T012 | `CoordinatorCallError::new` in place of a literal: the new field |
| `crates/micold-daemon/tests/orchestrator/board_sessions.rs` | T009 | a `Candidate` literal: the new field |
| `crates/micold-daemon/tests/orchestrator/coordinator_calls.rs` | T015 | the `World` the gate's tests run in |
| `crates/micold-daemon/tests/orchestrator/main.rs` | T007, T015 to T018 | declares the new test modules |
| `crates/micold-daemon/tests/orchestrator/queue.rs` | T012 | as `board.rs`: the new field of `CoordinatorCallError` |
| `crates/micold-daemon/tests/orchestrator/start_flow.rs` | T009 | `Candidate` and `DaemonFacts` literals: the new field |
| `crates/micold-daemon/tests/orchestrator/ws_clone_token.rs` | T018 | a linked daemon with room, whatever the load of the test's machine |
| `crates/micold-daemon/tests/orchestrator/ws_facts.rs` | T009 | a `DaemonFacts` literal: the new field |
| `crates/micold-e2e/src/cluster.rs` | T003 | the hang fix of the last CI round: a port-forward has pipes of its own, and `ForwardsClosed` fails a test that leaves one |
| `crates/micold-e2e/tests/access/gh.rs` | T001 | starts the forwarder that lets `gh` reach the fake (D17, the fallback of R11) |
| `crates/micold-e2e/tests/access/gh_forward.py` | T001 | the forwarder itself, run with the daemon image's python3; `.py` is not in the script's list of endings |
| `crates/micold-e2e/tests/access/session.rs` | T003 | runs a command in the worker's own session (D18) |
| `crates/micold-e2e/tests/coordinator/board.rs` | T026 | named by its directory; its workers get a token and an author |
| `crates/micold-e2e/tests/coordinator/lost.rs` | T026 | main's new test (#2829) starts workers: they get a token and an author |
| `crates/micold-e2e/tests/coordinator/main.rs` | T026 | named by its directory; declares `rig`, which the `access` suite shares |
| `crates/micold-e2e/tests/coordinator/messages.rs` | T026 | named by its directory; its workers get a token and an author |
| `crates/micold-e2e/tests/coordinator/prs.rs` | T026 | named by its directory; its workers get a token and an author |
| `crates/micold-e2e/tests/coordinator/queue.rs` | T026 | named by its directory; its workers get a token and an author |
| `crates/micold-e2e/tests/coordinator/tools.rs` | T026 | named by its directory; its helpers moved to `rig.rs` |
| `docs/user-guide/agent-tools.md` | T024 | `start_capacity` with a project and the two new refusals; T028 names the other three pages only |
| `packages/protocol/schema/client-api.schema.json` | T012 | generated by `scripts/api-types.sh` |
| `packages/protocol/src/api.ts` | T012 | exports the generated types of the refusal |
| `packages/protocol/src/generated/client-api.ts` | T012 | generated by `scripts/api-types.sh` |
| `scripts/ci-kind-checks.txt` | T002 | main's new list (#2859): each kind test needs a row |
| `scripts/e2e-kind-daemons.sh` | T002 | main's new file (#2838): the `access` suite needs the provisioned daemons and no unit left `running` by the suites before it |
| `scripts/ci-e2e-map.txt` | T002 | which changed paths run the `access` shard; `.txt` is not in the script's list of endings |
| `scripts/ci-kube-shards.json` | T002 | the `access` shard: main moved the shards here from `ci.yml` (#2845) |
| `scripts/tests/ci-plan.test.sh` | T002 | the number of shards |

`scripts/ci-plan.sh` was changed too until main began to read the shards from `scripts/ci-kube-shards.json` (#2845); it has no
change of this branch now.

## `MISSING`

| Path | Why it is not changed |
|---|---|
| `.github/workflows/ci.yml` | T002 put the shard there; main moved the shards to `scripts/ci-kube-shards.json` |
| `crates/micold-daemon/src/credential_config.rs`, `crates/micold-daemon/src/gh_shim.rs`, `crates/micold-daemon/src/git_credential.rs`, `crates/micold-daemon/src/task_tokens.rs` | T004 names them as places the defect could be; it was in the start flow's directory (D19) |
| `crates/micold-daemon/src/orchestrator/link_start.rs` | T023, T025: the candidates are filtered before the start flow, and the directory it is given carries the actor |
| `crates/micold-daemon/src/orchestrator/projects.rs` | T025: `location_order` already took the actor; `directory.rs` passes it |
| `crates/micold-daemon/tests/orchestrator/start_capacity_access.rs` | T017: its cases are in `access_start.rs` and `tests/mcp/mcp_start_capacity.rs` |
| `crates/micold-e2e/tests/tokens/main.rs` | T002 names it as the layout to copy |
| `deploy/helm/micold/ci/tokens.yaml` | T001: not needed, the forwarder replaces the TLS listener (D17) |
| `docs/SUMMARY.md` | T028 adds no new page |
| `contracts/mcp-tools.md`, `data-model.md` | references; the script compares names without the feature's directory, and both were changed under it |
| `scripts/api-types.sh`, `scripts/autopilot/scoped-gate.sh`, `.test.sh` | commands the tasks run |
