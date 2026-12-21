# M6 drift from plan and tasks

- **Events before the record (T073).** A read's events are stored first, keyed by the record's next
  `version`, then the record is saved from the version it was read at (`pr_watch::apply_read`). Not one
  SQL transaction across the two stores: a crash between them replays the same keys, so nothing is
  stored twice (FR-077), which is what the single transaction was for.
- **Rate limit wait (R15).** A `rate_limited` read records `ci: unknown (rate_limited)` and one
  notice; the poller does not yet hold that token's PRs until `rateLimit.resetAt`, it reads again on
  the next 20 s cycle.
- **Refusal rows.** The PR tools' role refusals are the rows `worker_pr` (a worker calling
  `watch_pr`, `list_prs`, `get_pr`) and `coordinator_report_pr`, as D21/D25 did for messages and
  the queue; `invalid_pr`, `not_in_unit`, `pr_watched_elsewhere`, `unknown_pr`,
  `unknown_repository` are new rows in `mcp/errors.rs`.
- **`report_done` PR links.** The done's result gains `prs: [{repository, number, pr_link}]` only
  when it carries PRs; a PR of a project other than the unit's is `not_linked` (the done is stored).
- **Poll interval.** `MICOLD_PR_POLL_SECS` overrides the 20 s cycle (tests).
- **`PrRow` (T075).** The row carries `key` (`<project>/<repository>#<number>`, the feed key, as
  `EntityRef::Pr`) and `ended` beyond data-model.md; `head` is the first 7 characters. The schema
  names the review enum `PrReview` (the client API already has a `ReviewDecision` with
  `review_required`). A child's `prs` come from its linked monitors (the latest per repository)
  when it has any, else from its `done`.
- **Read-only view (T075).** The PR list sits under the children on the coordinator page (no new
  tab); a chip opens the PR's GitHub page only when the record has a `url` (FR-079).
- **Answer rows (T069).** A worker's `read_inbox` answer and a coordinator's notice carry the
  question's `request_id` (the one the asker gave); the stored answer's own key stays
  `reply:<question id>` (D21) and is not shown.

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

- **The failed head (F3).** A monitor's record keeps `failed_head` (column added to migration 0025, unshipped), the last head read failing; an unreadable read keeps it, so the same failing head read again after one sends no second `ci_failed`.
- **A PR registered again after its monitor ended (F5).** The new monitor starts from the ended one's record and version (`SqlPrStore::register`), so `pr_merged` or a failing head already reported is not sent again, and the version keeping the event keys moves on.

- **TDD evidence.** M5 and M6 parts 2 to 4 are test-after (tdd/cycle-log.md, *Test-after exception*); the part 6 fixes are test-first.
- `crates/micold-daemon/tests/fixtures/orchestrator/sqlite/v0024.sql`, `crates/micold-daemon/tests/fixtures/orchestrator/sqlite/v0025.sql`, `crates/micold-daemon/tests/fixtures/orchestrator/postgres/v0024.sql`, `crates/micold-daemon/tests/fixtures/orchestrator/postgres/v0025.sql`: the migration chain test needs a seed per shipped version (FR-013); added in part 6 for 0024 and 0025.
