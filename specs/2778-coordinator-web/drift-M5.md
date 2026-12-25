# M5 drift from plan and tasks

- **Queue tools and roles (T063).** The six queue tools ship as `Operation::Message` (as the M3
  messaging tools, D21/D22); a worker's call is refused by the orchestrator with the refusal row
  `worker_queue` instead of a configurable `RoleRow` (ledger D25).
- **Reorder (T065).** The queue pane moves a task with Up and Down buttons per row instead of drag;
  each press is one `reorder_queue_task`. Reachable by keyboard and screen reader.
- **Capacity watch (T062).** Capacity transitions besides a unit's end (a coordinator turning
  `running`, an online daemon set change, a selection change) are found by the orchestrator's own
  2 s look (`messages::watch_worker_exits`), which compares a fingerprint and bumps the capacity
  version on a change; the coordinator never polls. The first look after a boot counts as a
  transition, so a waiting coordinator hears `capacity_free` after a restart (nothing starts).
- **A worker ended from a window (M4 follow-up).** A running unit whose session is missing from an
  online daemon's snapshot on two looks in a row (10 s apart) is settled as exited
  (`messages::gone_sessions`); a session that the snapshot has not caught up with is never ended.
- **Kind queue e2e coverage (T057).** `coordinator/queue.rs` covers enqueue order and refusals,
  reorder starts nothing, each `start_task` refusal but `no_capacity`, at most one start for two
  calls at once, one `capacity_free` on a unit's end not doubled while unacknowledged, and
  `task_blocked` on a cancelled prerequisite. Gate N with `no_capacity` and the orchestrator restart are on kind too (PR #2808,
  `start_task_stops_at_the_gate_and_leaves_the_rest_queued`, `an_orchestrator_restart_keeps_the_queue_and_starts_nothing`;
  `coordinator/harness.rs` sets `per_unit_mib` in each daemon's config and restarts it). Not on
  kind: the stopped coordinator (the runtime stays `running` when its session is ended, and there
  is no stop request, so the capacity watch sees no transition; the SQL store tests and the stack
  spec cover it) and the unreachable-repository cause (the fake GitHub has no repository one
  daemon cannot clone; `tests/orchestrator/start_flow.rs` covers it).

## Paths the plan check lists (one branch for M5 and M6)

M5 and M6 ship in one branch and one PR (ledger `scope_note`), so `plan-drift.sh` run for either
milestone lists the other milestone's files as well. Each path below says which task it serves.

### UNPLANNED

- `crates/micold-core/src/orchestrator/queue.rs`, `crates/micold-daemon/src/orchestrator/queue.rs`, `crates/micold-daemon/src/orchestrator/db/queue.rs`, `crates/micold-daemon/migrations/sqlite/0024_queue_tasks.sql`, `crates/micold-daemon/migrations/postgres/0024_queue_tasks.sql`, `crates/micold-daemon/tests/orchestrator/queue.rs`, `crates/micold-e2e/tests/coordinator/queue.rs`: M5 T057-T062 (the tasks name them by file name or folder; the script matches whole paths).
- `crates/micold-core/src/orchestrator/pr_monitor.rs`, `crates/micold-daemon/src/orchestrator/pr_watch.rs`, `crates/micold-daemon/src/orchestrator/db/pr_monitors.rs`, `crates/micold-daemon/migrations/sqlite/0025_pr_monitors.sql`, `crates/micold-daemon/migrations/postgres/0025_pr_monitors.sql`, `crates/micold-daemon/tests/orchestrator/pr_monitors.rs`, `crates/micold-e2e/tests/coordinator/prs.rs`, `crates/micold-e2e/src/fake_github.rs`: M6 T068-T073.
- `crates/micold-core/src/orchestrator/mod.rs`, `crates/micold-daemon/src/orchestrator/mod.rs`, `crates/micold-daemon/src/orchestrator/db/mod.rs`, `crates/micold-daemon/tests/orchestrator/main.rs`, `crates/micold-e2e/tests/coordinator/main.rs`: the `mod` lines and the migration list for the new modules above.
- `crates/micold-core/src/mcp/errors.rs`, `crates/micold-core/src/mcp/tools.rs`, `crates/micold-core/tests/mcp_tools_catalog.rs`: T063, T074 refusal rows (`worker_queue`, `worker_pr`, `coordinator_report_pr`, the PR codes) and the ten tools' catalog entries; the catalog test lists them. `crates/micold-core/src/mcp/policy.rs` is not touched (see MISSING).
- `crates/micold-daemon/tests/mcp_audit_log.rs`, `crates/micold-daemon/tests/mcp_binding_spawn.rs`: both pin the full tool list, which gains the six queue and four PR tools.
- `crates/micold-daemon/src/orchestrator/coordinator_calls.rs`: T062, T063, T074: the queue and PR tools reach the orchestrator here as the M3 messaging tools do (`serve_queue`, `serve_prs`); `start_task` runs `create_worktree`'s start and links the unit; `slot_free` is the start gate `capacity_free` waits for.
- `crates/micold-daemon/src/orchestrator/messages.rs`: T062 the capacity watch (fingerprint, `reselect_all`) runs in the worker-exit watch; T074 `report_done`'s PR links.
- `crates/micold-daemon/src/orchestrator/coordinator_runtime.rs`: FR-068, FR-075: removing a coordinator cancels its queue and removes its PR monitors.
- `crates/micold-daemon/src/orchestrator/directory.rs`: T064, T075 the snapshot carries `tasks` and `prs`, as M4's children (`feed.rs` itself needs no change).
- `crates/micold-daemon/src/orchestrator/tokens.rs`: the queue store, the PR store and the poller's wake live on `TokenService` beside the message store.
- `crates/micold-daemon/tests/orchestrator/messages.rs`: T062 the exit watch's gone-session case (M4 follow-up recorded in drift above).
- `crates/micold-e2e/tests/coordinator/messages.rs`: `worker_on_first_daemon` made `pub(crate)` for the queue and PR suites.
- `crates/micold-e2e/tests/tokens/support.rs`: T068 `fake_control`, the fake GitHub's `/__pr` control endpoint (T072), shared by the coordinator suite.
- `deploy/helm/micold/ci/tokens.yaml`: T068 `MICOLD_PR_POLL_SECS=5` on kind so a merge is seen within the 30 s case.
- `deploy/helm/micold/files/seed-catalog.sh`, `scripts/local-stack.sh`, `scripts/tests/chart-local.test.sh`: T056 `SEED_START_GATE_PER_UNIT_MIB` / `MICOLD_LOCAL_START_GATE_PER_UNIT_MIB` (gate of one worker for the stack spec, ledger `start_gate_note`); the chart test strips the new lines as it does the gate mode.
- `crates/micold-core/src/client_api/classify.rs`, `crates/micold-core/src/client_api/diff.rs`: T064, T075 `Entity::Task`, `Entity::Pr` in the snapshot diff and the request classification.
- `packages/protocol/schema/client-api.schema.json`, `packages/protocol/src/generated/client-api.ts`, `packages/protocol/src/api.ts`, `packages/protocol/src/types.ts`, `packages/protocol/src/wire.ts`, `packages/protocol/src/real/RealOrchestratorApi.ts`, `packages/protocol/src/mock/index.ts`, `packages/protocol/src/order.ts`, `packages/protocol/tests/api.test.ts`, `packages/protocol/tests/queue.test.ts`, `packages/protocol/tests/vectors/sidebar-order.json`: T064, T075 regenerated types, API methods, the mock (reorder counts unfinished tasks as the orchestrator does), per-entity keys (`task`, `pr` by `key`).
- `apps/client/src/features/coordinators/QueuePane.tsx`, `apps/client/src/features/coordinators/PrChip.tsx`, `apps/client/src/features/coordinators/ChildrenPane.tsx`, `apps/client/src/features/coordinators/CoordinatorPage.tsx`, `apps/client/tests/coordinators/queuePane.test.tsx`, `apps/client/tests/coordinators/prChip.test.tsx`: T065, T075 (the tasks name the folder).
- `apps/client/src/features/session/errors.ts`, `apps/client/src/i18n/en.json`, `apps/client/src/i18n/pl.json`, `apps/client/tests/i18n/refusal-reasons.test.ts`: the new refusal codes' texts (`task_running`, `task_finished`) and the queue and PR strings; the test pins the codes.
- `apps/client/e2e/helpers.ts`, `apps/client/e2e/pseudo.spec.ts`, `apps/client/e2e/rtl.spec.ts`, `apps/client/e2e/screenshots.spec.ts`: T066 the matrix specs seed a queue and PRs.
- `apps/client/e2e/stack/coordinator-queue.spec.ts`, `apps/client/e2e/stack/coordinator-prs.spec.ts`, `apps/client/e2e/stack/coordinator-journey.spec.ts`, `apps/client/e2e/stack/coordinator-children.spec.ts`, `apps/client/e2e/stack/coordinatorSteps.ts`, `apps/client/e2e/stack/stackProcess.ts`, `apps/client/e2e/stack/fake-cli/claude`: T058, T069 stack specs, their shared steps, the process stack's start gate, and the fake CLI's `start_task`/`report_pr` steps.
- `.claude/skills/coordinator/SKILL.md`, `docs/user-guide/web-client.md`: T076, T077.

### MISSING

- `feed.rs` (T064, T075): the feed diffs the snapshot the directory builds; adding `tasks` and `prs` to the snapshot (`directory.rs`) was enough, so `feed.rs` is unchanged.
- `start_flow.rs` (T062): `start_task` reuses the start flow unchanged through `coordinator_calls.rs`; the claim and link live in `queue.rs`.
- `github_reads.rs` (T073): the poller builds its one GraphQL read per token in `pr_monitor::read_query` and runs it through the existing `GhRunner`; no change to `github_reads.rs`.
- `crates/micold-core/src/mcp/policy.rs` (T063): the queue tools are `Operation::Message` (D21/D25), so no new `RoleRow`; role refusals are `errors.rs` rows.

## Review round 1 fixes (part 6)

- **An edge to a task that already failed or was cancelled (F4).** `enqueue_task` and `set_task_after` accept it and block the task at once (`blocked(dependency)`) with its `task_blocked` event, as if the prerequisite had ended after the edge (`queue::block_if_after_ended`), instead of refusing the edge; the coordinator can change the edge or cancel.
- **Enqueue position (F2).** A new task's position is one past the largest of its queue, finished tasks included; reorder renumbers only the unfinished ones, so finished tasks keep their places.
- **`capacity_free` and the start gate (F6).** It goes out only while some online daemon passes the gate `start_task` meets (`coordinator_calls::slot_free`, the placement room); whether a slot is free is part of the capacity watch's fingerprint, so a daemon regaining room is a transition. A unit's end still frees a slot without the check.
- **`start_task` links the unit its start recorded (F7).** The start answers with the unit id; a refused start, or a link that fails, puts the task back to `queued` (`queue::link_start`).
- **Unreachable repository (T057).** No kind case: the start flow's `no_capacity` names a repository, which `start_task` passes through; the cause is covered by `tests/orchestrator/start_flow.rs`. Recorded on T057.

- **TDD evidence.** M5 and M6 parts 2 to 4 are test-after (tdd/cycle-log.md, *Test-after exception*); the part 6 fixes are test-first.
- `crates/micold-daemon/tests/fixtures/orchestrator/sqlite/v0024.sql`, `crates/micold-daemon/tests/fixtures/orchestrator/sqlite/v0025.sql`, `crates/micold-daemon/tests/fixtures/orchestrator/postgres/v0024.sql`, `crates/micold-daemon/tests/fixtures/orchestrator/postgres/v0025.sql`: the migration chain test needs a seed per shipped version (FR-013); added in part 6 for 0024 and 0025.
