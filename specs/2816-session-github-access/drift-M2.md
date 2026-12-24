# Plan drift, M2

One row for each changed file that `scripts/autopilot/plan-drift.sh` does not match to a path in tasks.md, after the merge of
main at baccf52c6. The script knows no `.tsx`, `.ts` or `.sql` path, so some of them are planned. *Task* is the task that covers
the file; `none` is real drift, with its reason.

| Path | Task | Reason |
|---|---|---|
| `.claude/skills/coordinator/SKILL.md` | T060 | tells a coordinator which tools it has for issues |
| `apps/client/e2e/issue-confirmation.spec.ts` | none | the visual pass of T054's dialog, kept as a browser test |
| `apps/client/src/features/session/ConfirmationHost.tsx` | T054 | the existing dialog; the task names it by what it is, and `.tsx` is not in the script's list of endings |
| `apps/client/tests/coordinators/issueConfirmation.test.tsx` | T049 | `.tsx` is not in the script's list of endings |
| `apps/client/tests/i18n/issue-confirmation.test.ts` | T049 | `.ts` is not in the script's list of endings |
| `crates/micold-core/src/coordinator_permissions.rs` | none | main's new file (#2888): the four tools are allowed without Claude Code's own prompt, or that prompt would undo the rule of one confirmation per session (D34) |
| `crates/micold-core/src/git.rs` | T042 | the daemon's own git registers its pid, so that the peer check answers it |
| `crates/micold-core/src/github_token_store.rs` | T045 | reads every stored value for the mask |
| `crates/micold-core/src/mcp/policy.rs` | T051, T059 | the policy rows of the issue tools, an exhaustive match |
| `crates/micold-core/src/process.rs` | T042 | as `git.rs` |
| `crates/micold-core/src/provider.rs` | T044 | where each CLI keeps the files of a session |
| `crates/micold-core/src/socket_peers.rs` | T042 | new, the walk from a peer's pid to a session root |
| `crates/micold-core/tests/mcp_tools_catalog.rs` | T051, T059 | the list of the tools |
| `crates/micold-core/tests/protocol_roundtrip.rs` | T038, T053 | round trips of the new messages; pins the protocol version |
| `crates/micold-core/tests/schema_hash.rs` | T038, T053 | pins the protocol version |
| `crates/micold-daemon/Cargo.toml` | T036 | declares the test target `secret_mask` |
| `crates/micold-daemon/migrations/postgres/0030_issue_writes.sql` | T052 | `.sql` is not in the script's list of endings |
| `crates/micold-daemon/migrations/sqlite/0030_issue_writes.sql` | T052 | `.sql` is not in the script's list of endings |
| `crates/micold-daemon/src/github_reads.rs` | T059 | the read behind the web client's list, shared with the tool |
| `crates/micold-daemon/src/lib.rs` | T042, T044 | declares the new modules |
| `crates/micold-daemon/src/mcp/peer.rs` | T053 | an issue tool waits for GitHub's answer, which may take longer than the 20 s of other calls |
| `crates/micold-daemon/src/ops.rs` | none | review A F6: a removed worktree's sessions end off the async threads |
| `crates/micold-daemon/src/orchestrator/db/audit.rs` | T045 | the audit writer masks each detail |
| `crates/micold-daemon/src/orchestrator/db/issue_writes.rs` | T052 | the new store; the task names the file it stands beside |
| `crates/micold-daemon/src/orchestrator/db/mod.rs` | T045, T052 | declares the store; holds the mask of the stored values |
| `crates/micold-daemon/src/orchestrator/github_writes.rs` | T052 | the reading of GitHub's refusals, used by the issue tools too |
| `crates/micold-daemon/src/orchestrator/link_start.rs` | T039 | the start hands over the access of each repository |
| `crates/micold-daemon/src/orchestrator/mod.rs` | T052 | declares `issues` |
| `crates/micold-daemon/src/orchestrator/project_access.rs` | T039 | the check of every repository of a project |
| `crates/micold-daemon/src/orchestrator/tokens.rs` | T039, T052 | the token of each repository; the store of the issue writes |
| `crates/micold-daemon/src/orchestrator/watch.rs` | T053 | carries a prompt's draft from the daemon to the web client |
| `crates/micold-daemon/src/orchestrator_link/mod.rs` | T038 | the capability `workspace-access/1` |
| `crates/micold-daemon/src/platform/mod.rs` | T043 | the wrapper's part that depends on the platform |
| `crates/micold-daemon/src/platform/unix.rs` | T043 | the wrapper collects detached processes and passes signals on |
| `crates/micold-daemon/src/repo_clone.rs` | T042 | the daemon's own git registers its pid |
| `crates/micold-daemon/src/secrets.rs` | T044 | new, the values a daemon handed over and the scrub of a CLI's files |
| `crates/micold-daemon/src/setup.rs` | T042 | as `repo_clone.rs`: the setup's processes ask the socket |
| `crates/micold-daemon/src/work_orders.rs` | none | a removed author was remembered (gate removed-author-forgotten), a fault older than this branch |
| `crates/micold-daemon/src/workspace_root.rs` | T040 | the grants of a workspace root and its hold after a restart |
| `crates/micold-daemon/tests/fixtures/orchestrator/postgres/v0030.sql` | T052 | the store fixture every migration adds |
| `crates/micold-daemon/tests/fixtures/orchestrator/sqlite/v0030.sql` | T052 | the store fixture every migration adds |
| `crates/micold-daemon/tests/gh_shim.rs` | T041 | the shim sends the repository |
| `crates/micold-daemon/tests/git_identity.rs` | none | review A F8: another project's author is not remembered |
| `crates/micold-daemon/tests/mcp/main.rs` | T053 | declares the new test module |
| `crates/micold-daemon/tests/mcp/mcp_issue_writes.rs` | T053 | new, the daemon's side of the confirmation |
| `crates/micold-daemon/tests/mcp_audit_log.rs` | T051, T059 | a case for each tool |
| `crates/micold-daemon/tests/mcp_binding_spawn.rs` | T051, T059 | the list of the tools |
| `crates/micold-daemon/tests/mcp_create_session.rs` | T043 | sessions start below the wrapper |
| `crates/micold-daemon/tests/mcp_cross_session.rs` | none | review A F5: what another session reads of a terminal is masked |
| `crates/micold-daemon/tests/mcp_read_latency.rs` | T051, T059 | the list of the tools |
| `crates/micold-daemon/tests/one_session_per_worktree.rs` | T038, T042, T043 | literals with the new fields; sessions start below the wrapper |
| `crates/micold-daemon/tests/orchestrator/access_gate.rs` | T039 | several repositories are no longer refused |
| `crates/micold-daemon/tests/orchestrator/access_placement.rs` | T039 | as `access_gate.rs` |
| `crates/micold-daemon/tests/orchestrator/access_start.rs` | T039 | as `access_gate.rs`; a removed author is forgotten |
| `crates/micold-daemon/tests/orchestrator/coordinator_calls.rs` | T039 | the `World` gives each repository a token |
| `crates/micold-daemon/tests/orchestrator/main.rs` | T033 to T036, T048 | declares the new test modules |
| `crates/micold-daemon/tests/orchestrator/secrecy.rs` | T036 | the orchestrator's part of the mask, which needs its `World` |
| `crates/micold-daemon/tests/orchestrator/task_tokens_git.rs` | T042 | asks the socket as a registered process |
| `crates/micold-daemon/tests/orchestrator/ws_session_token.rs` | T042 | as `task_tokens_git.rs` |
| `crates/micold-daemon/tests/orchestrator/ws_stateless_restart.rs` | T042 | as `task_tokens_git.rs` |
| `crates/micold-daemon/tests/session_records_restore.rs` | T040 | a coordinator's session comes back after its daemon restarts |
| `crates/micold-daemon/tests/support/structured.rs` | T035 | the stand-in CLI runs a line, so that a test asks the socket from inside a session |
| `crates/micold-e2e/src/lib.rs` | T031 | declares `session_runner` |
| `crates/micold-e2e/src/mcp_tools.rs` | T043 | finds a session's CLI, not the wrapper above it |
| `crates/micold-e2e/src/session_runner.py` | T031, T032 | runs a line inside a session: the peer check refuses any other process |
| `crates/micold-e2e/src/session_runner.rs` | T031, T032 | as `session_runner.py` |
| `crates/micold-e2e/tests/access/main.rs` | T031, T032, T047 | declares the test modules |
| `crates/micold-e2e/tests/access/refusal.rs` | T031 | T031 replaces the refusal of several repositories (T013 d) |
| `crates/micold-e2e/tests/access/restart.rs` | T031 | asks from inside the session |
| `crates/micold-e2e/tests/access/session.rs` | T031, T032, T047 | helpers of the three new files |
| `crates/micold-e2e/tests/coordinator/rig.rs` | T047 | a coordinator with a session, shared with the `access` suite |
| `crates/micold-e2e/tests/tokens/resume.rs` | T042 | asks from inside the session |
| `crates/micold-e2e/tests/tokens/support.rs` | T042 | as `resume.rs` |
| `docs/user-guide/agent-tools.md` | T055, T060 | the tools' arguments, answers and refusals |
| `packages/protocol/schema/client-api.schema.json` | T053 | generated by `scripts/api-types.sh` |
| `packages/protocol/src/api.ts` | T053 | the prompt's draft in the client's type |
| `packages/protocol/src/generated/client-api.ts` | T053 | generated by `scripts/api-types.sh` |
| `packages/protocol/src/real/RealOrchestratorApi.ts` | T053 | reads the draft from the wire |
| `packages/protocol/tests/real/confirmations.test.ts` | T053 | its test |
| `scripts/ci-kind-checks.txt` | T031, T032, T047, T057 | declares each new kind test for pull requests |
| `scripts/local-stack-session-probe.sh` | T042 | asks for the token from inside the session |
| `scripts/tests/local-stack-session-probe.test.sh` | T042 | its suite |

Main moved the `access` suite from a shard of its own into the `core` shard (#2852). *The `access` shard* of T056 and of the
milestone's **Verify** is that job now: it runs each test `scripts/ci-kind-checks.txt` declares `pr`, which every test of this
milestone is.

## `MISSING`

| Path | Why it is not changed |
|---|---|
| `contracts/mcp-tools.md` | a reference; the script compares names without the feature's directory, and it was changed there |
| `crates/micold-daemon/src/credential_config.rs` | T041: `useHttpPath` was set already; `git_credential.rs` reads the path git then sends |
| `crates/micold-daemon/src/history.rs` | T044: the history is masked by its caller in `state.rs`, before it is handed to be written |
| `crates/micold-daemon/src/orchestrator/db/coordinator_runtime.rs` | T052 names it as the file the new store stands beside |
| `crates/micold-daemon/src/orchestrator/queue.rs` | T039: it holds no refusal of several repositories of its own; that was in `project_access.rs` |
| `scripts/api-types.sh`, `scripts/autopilot/scoped-gate.sh` | commands the tasks run |
