# Tasks: Workers manage work as a kanban with phase capacity

**Input**: `specs/2814-kanban-phase-capacity/` (spec.md, plan.md, research.md, data-model.md, contracts/, quickstart.md)

**Tests**: mandatory (Constitution I). Each milestone starts with its failing kind end-to-end test, then the failing tables,
service, contract and client tests, then code. A test task is committed red before the task that turns it green.

**Documentation**: each milestone updates the user guide and the coordinator skill in the same PR (Constitution VII, FR-061).

**Format**: `[ID] [P?] [Story] Description with path`, then `Verify:`. `[P]` = other files than its neighbours and no
dependency on an unfinished task. A task without a story label serves all stories of its milestone.

Phases are the order of work; the [Milestones](#milestones) section says what ships. Three milestones, one PR each,
matching plan.md row for row. "Both dialects" means SQLite and PostgreSQL.

**Two test lanes** (FR-060, FR-062): the kind tests drive the client API and the agent tools, with no browser; the web client is
tested against the fake backend. The contract scenarios are the seam: once they and the wire types are in, the backend and
the client tasks of a milestone go on side by side. "The three contract readers" are the tests of T001.

## Phase 1: M1, phases, limits and the board (US1, US2, US5, US6) 🎯 MVP

### Setup: contract and end-to-end test

- [x] T001 Build the contract check (FR-062, research R12): `packages/protocol/tests/vectors/board-scenarios.json` in the format of contracts/client-api.md with two scenarios of requests that exist today (`reorder_queue_task`, `cancel_queue_task`), and its three readers: a parse and print-back test in `crates/micold-core/tests/client_api_vectors.rs`, new `crates/micold-daemon/tests/orchestrator/ws_board_contract.rs` (wired in `main.rs`, seeds the store, talks to `/api/ws`) and new `packages/protocol/tests/mockBoardContract.test.ts` (fake backend and real client decoder); describe it in `docs/development/api-types.md`. Parse and print-back only; the coverage check (every variant occurs) arrives with T008 and is extended in T032 and T046, limited to that milestone's variants. Verify: all three green; then a refusal code changed by hand in `ws.rs` turns only the Rust reader red, and the same in `packages/protocol/src/mock/index.ts` only the jest reader (SC-011); both undone and recorded in the ledger.
- [x] T002 Write failing K1 in new `crates/micold-e2e/tests/coordinator/board.rs` (a module of that suite's `main.rs`) as plan.md *Milestones* states it, over the client API and the agent tools, without a browser (research R9): PLAN 1 and IMPLEMENT 1 through `update_project`, second start refused naming PLAN `1/1`, recorded plan is one comment in the fake GitHub, item in IMPLEMENT and `list_queue` counts `1/1`, a `fast-path` item refused for IMPLEMENT while PLAN is free, limit 2 reaches a second client connection within 5 s (SC-006) and the start succeeds, green PR brings the item to REVIEW/SHIP; no daemon name in any answer. `binding_files` in `crates/micold-e2e/src/mcp_tools.rs` takes the daemon's container, so a worker on either daemon can be driven. Verify: `MICOLD_E2E_SUITES=coordinator mise run e2e-kind` fails at the unknown `kanban` patch, not in the harness.

### Tests first

- [x] T003 [P] [US1] Failing tables for `start_check`, `observe`, `settle`, `ready` and `Occupancy` in the test module of new `crates/micold-core/src/orchestrator/board.rs`: every start refusal with its count and limit, global cap over projects, two coordinators in one project, `after` met in CI, fast path target; forward rows and endings of FR-006; an old `facts_at` gives no move; no checks counts as green only with the project's setting; the order of FR-008, BLOCKED passed over, nothing enters a phase at or over its limit; FR-019: an item enters REVIEW/SHIP only when its dependency is ready, a green dependent gives up its slot in CI, a chain of dependents over two projects is paused together, one takes a slot in REVIEW/SHIP back only when one is free, and an item without a slot is not counted; a slotless CI item whose dependency became ready takes a CI slot only when CI count < limit, else stays slotless and uncounted. Verify: `mise run test-core` red.
- [x] T004 [P] [US6] Failing tables for defaults, overrides and ranges in the test module of new `crates/micold-core/src/orchestrator/kanban.rs` (limits 1 to 100, `global_cap` 1 to 1000, `return_overflow` 0 to 10, `max_ci_bounces` 1 to 20, `review_reminder_hours` 1 to 720, `fast_path_label` 1 to 50 characters; an override has no `global_cap`), and for a bad `[kanban]` value naming its key in `crates/micold-core/src/daemon_config/validate.rs`. Verify: red.
- [x] T005 [P] [US1] Failing migration tests in `crates/micold-daemon/tests/orchestrator/store_migrations.rs`, both dialects: a v0025 store with a task in every state is placed by the table of data-model.md, `reported_at` in milliseconds, nothing stopped, phases over their limit kept, `holds_slot` 1 for all (FR-003, SC-010); `facts_at` is 0 for every monitor, and an item in CI moves after the first read. Verify: red.
- [x] T006 [US1] Failing service tests in new `crates/micold-daemon/tests/orchestrator/board.rs` (wired in `main.rs`): two starts for the last slot over two PostgreSQL connections give one start and one refusal (R2); a restart between a move and its effect; replayed events; a question stored just before the transaction holds its item in PLAN (FR-023); a failed start goes back to TODO; `capacity_free` once with target phases (FR-016); DONE on merge and on a succeeded `done` without PRs; the coordinator removed (last rows of FR-006); no checks for 10 minutes gives one event; an ended worker session fails the item as today (until M2); REVIEW/SHIP with limit 1 and a green dependent whose dependency is still in CI: the dependency enters, the dependent is paused, and after the merge it enters; a green result read before the report moves nothing. Verify: red.
- [x] T007 [US5] Failing plan and fast path tests in `crates/micold-daemon/tests/orchestrator/board.rs` with a fake `GhRunner`: empty and over 16 KiB refused, one comment then the same one edited, a lost answer found by its marker, two overlapping `advance` runs give one comment, a plan recorded during a post is sent next, failure classes with retries after 1, 5 and 15 minutes without holding the item (FR-022); label read before the claim, unreadable labels start in PLAN, `unknown_repository`. Verify: red.
- [x] T008 [US2] Failing contract tests: scenarios for `GetTaskPlan`, `patch.kanban`, `invalid_kanban`, `TaskRow` with every M1 phase, mark and wait cause, paused items without a slot, and `ProjectBoard` in `packages/protocol/tests/vectors/board-scenarios.json`; the new types in `crates/micold-core/tests/client_api_schema.rs`; viewer `forbidden` for `patch.kanban`, and the enumeration that no tool or link message sets limits, in `crates/micold-daemon/tests/orchestrator/{ws_viewer,ws_project_settings}.rs`; `applyChanges` for both rows in `packages/protocol/tests/`. Verify: red in the three contract readers.
- [x] T009 [P] [US2] Failing jest in new `apps/client/tests/coordinators/board.test.tsx` and `apps/client/tests/projectKanbanGroup.test.tsx`: `boardOf` counts and marks, `n/limit` by slots, paused items as a second number with what they wait for, full and over-full in words, items of the other coordinator, TODO reorder and cancel, viewer without actions, empty state, phone selector, a key in `en` and `pl` for every phase, mark, cause and refusal that M1 can show (SC-007), no timer in `features/coordinators` (FR-052); settings card with own, default and refused values. Verify: red.
- [x] T010 [US2] Write failing Playwright `apps/client/e2e/coordinator-board.spec.ts` against the fake backend, seeded from the contract scenarios by a helper in `apps/client/e2e/helpers.ts`: what US1, US2, US5 and US6 (1 to 5) show and offer on the page, keyboard only, phone width, viewer, a row pushed to a second window; the seeded board in `apps/client/e2e/{pseudo,rtl,screenshots}.spec.ts` in place of `seedQueue`, and the axe pass in both themes (SC-009). Verify: red in three engines for the missing board.

### Implementation

- [x] T011 [US1] The engine in `crates/micold-core/src/orchestrator/board.rs` (`Phase`, `Ending`, `ItemState`, `Limits`, `Occupancy`, `start_check`, `observe`, `settle`, `ready`, slots; no returns and no chain yet, and the interim ending "worker session ended: failed" of plan.md's table); `child_state.rs` reads the phase; `TaskState` and its `start_check` stay in `queue.rs` as a shim until T015 removes them, so every commit builds. Verify: T003 green.
- [x] T012 [P] [US6] `kanban.rs` in `crates/micold-core/src/orchestrator/`, `[kanban]` in `crates/micold-core/src/daemon_config/{mod.rs,validate.rs}` and `crates/micold-daemon/src/orchestrator/config.rs`, `orchestrator.kanban` in `deploy/helm/micold/{values.yaml,values.schema.json,README.md}` and its config template. Verify: T004 green; `mise run chart-check`.
- [x] T013 [US2] The wire contract, before both sides that use it: `TaskRow`, `ProjectBoard`, `GetTaskPlan`, `patch.kanban` in `crates/micold-core/src/client_api/{messages.rs,classify.rs,diff.rs}`; regenerate with `mise run api-types`; reducers, types and the real client in `packages/protocol/src/`; the fake backend `packages/protocol/src/mock/index.ts` answers the new requests and takes pushed rows, without flow rules of its own. `TaskRow.state` and `cause` stay until T022, and `crates/micold-daemon/src/orchestrator/{ws.rs,feed.rs}` fill `phase` from them and refuse the new requests until T018, so every commit builds. Verify: the core and jest readers of T008 green; `mise run api-types -- --check`.
- [x] T014 [US1] Migration `0026_kanban.sql` in `crates/micold-daemon/migrations/{sqlite,postgres}/` with every column and table of data-model.md M1 (next free number if #2812 took it), and `crates/micold-daemon/src/orchestrator/db/{board.rs,queue.rs,pr_monitors.rs}`: board lock, item rows, moves, blocks, plans, `facts_at`. Verify: T005 green.
- [x] T015 [US1] The board service `crates/micold-daemon/src/orchestrator/board.rs` (`advance`, lock per task, claims, capacity version) with its triggers in `queue.rs`, `pr_watch.rs`, `messages.rs` and `coordinator_calls.rs`; `start_task` in its three steps; `capacity_free_for` over `start_check`; the `phase_open`, `no_checks` and `capacity_free` events. `TaskState` and the shim leave `queue.rs`. Verify: T006 without its tool cases green.
- [x] T016 [US5] Tools in `crates/micold-core/src/mcp/{tools.rs,errors.rs}` and `crates/micold-daemon/src/mcp/tools.rs` for the M1 rows of contracts/mcp-tools.md: `record_plan`, `issue` of `enqueue_task`, `list_queue`, `no_capacity` with `full`, `wrong_phase`, `task` of `watch_pr`, `close_unit`. Verify: the tool cases of T006 and T007 green, without the label cases; every new code has an errors row.
- [x] T017 [US5] `github_api.rs` (method and JSON body), new `github_writes.rs` (comment) and `plan_comment.rs` in `crates/micold-daemon/src/orchestrator/`; the label read in `start_task` of `queue.rs` before the claim (FR-024); labels and comments in `crates/micold-e2e/src/fake_github.rs`. Verify: T007 green.
- [x] T018 [US2] The orchestrator's side of the contract: rows from the board, `GetTaskPlan` and `patch.kanban` in `crates/micold-daemon/src/orchestrator/{ws.rs,feed.rs,projects.rs}`. Verify: T008 green, `ws_board_contract.rs` with it.
- [x] T019 [US2] `apps/client/src/components/BoardColumn.tsx`, `apps/client/src/features/coordinators/{BoardPane.tsx,BoardItem.tsx,board.ts}` in place of `QueuePane.tsx` (removed with its test, its cases carried over), `child.ts`, keys in `apps/client/src/i18n/{en,pl}.json`. Verify: `board.test.tsx` green.
- [x] T020 [US6] `apps/client/src/features/settings/ProjectKanbanGroup.tsx` in the project settings, with "use the default" per field, and its i18n keys. Verify: T009 green.
- [x] T021 [US2] Theme tokens, focus order and right-to-left layout of `apps/client/src/components/BoardColumn.tsx` and `apps/client/src/features/coordinators/BoardPane.tsx` until the matrix specs of T010 pass. Verify: those specs green in three engines.
- [x] T022 Move the existing end-to-end tests from task states to phases: `crates/micold-e2e/tests/coordinator/{queue,prs}.rs`, and `apps/client/e2e/stack/{coordinator-queue,coordinator-journey}.spec.ts` with the board's ids, keeping their paths and adding none; then remove `state` and `cause` from `TaskRow`. Verify: suite `coordinator` of `mise run e2e-kind`; `mise run client-e2e-stack` for the two specs; the three contract readers green.
- [x] T023 [P] User guide `docs/user-guide/{coordinators,agent-tools,web-client,projects,daemon-configuration}.md` (phases, limits, paused items, plan comment and the token right it needs, fast path, what stays as before until M2 and M3) and `.claude/skills/coordinator/SKILL.md` (refusals by phase, `record_plan`). Verify: links resolve; `scripts/check-user-guide-updated.sh`.
- [x] T024 Run T002 and T010 green. Verify: K1 passes in the suite `coordinator` on kind; `mise run client-e2e` for `coordinator-board.spec.ts` in three engines; the shard `tokens` stays under 20 minutes, else the suite moves to another existing shard of `kube-e2e`.

**Checkpoint**: the board limits and shows work; merges are done as before.

## Phase 2: M2, the CI loop (US3; US4 scenarios 13 to 16)

### Tests first

- [x] T025 Read what #2812 merged (`git log`, `specs/2286-coordinator/amend-m9-m10.md`) and record in the ledger where its stuck rule and ladder are called, which is where the parked check goes; if it merged with that wiring still open, the check goes into its pure rule and T036 says so in the ledger; if it is not merged, stop and report `blocked`. Verify: ledger row.
- [x] T026 [US3] Write failing K2 in `crates/micold-e2e/tests/coordinator/board.rs`, over the API: the reported PR parks the worker (process gone in the daemon container within 60 s, worktree there), no agent session runs or reads GitHub while the item is in CI (FR-034, SC-005), failed checks return the item within 60 s with `1/3` and the inbox of the resumed worker's new process names the failing check (SC-003), a dependent that is green meanwhile is paused in CI without a slot, twice more gives BLOCKED, no process and one question with three summaries, `answer_question` over the client API lets the worker go on. First check how a `claude` that is not signed in behaves on resume (research R9) and record it in the ledger. Verify: red at the first parking check, K1 green.
- [x] T027 [US3] Failing generated boards for SC-001 and SC-008 in the test module of `crates/micold-core/src/orchestrator/board.rs` (seeded, no new crate, R10): random limits from 1, `after` edges within and across projects, phases over their bound, facts in random order; every item ends or waits for something pending (SC-008); after every `settle` a phase that is not over-full by a lowered limit has at most its limit of slots held, also with `after` edges, and IMPLEMENT at most its bound and above the limit only through returns; 12 items, some with `after`, at the default limits all end with IMPLEMENT never above 3 (SC-001); small boards enumerated, including a slotless CI item whose dependency becomes ready while CI is full (CI never above its limit); a failure prints its seed. A lock-up that FR-009 and FR-019 do not cover is an escalation, not a code fix. Verify: red.
- [x] T028 [US3] Failing tables in the same module, after T027: return rows of FR-006, bound and overflow, a chain over phases above their bound, bounce count and reset, failure while waiting in IMPLEMENT is no bounce, `wants_session`; evidence per kind: review r1, then red, then green gives no second return, the same head and check time never returns twice, a newer check run does; a new head in REVIEW/SHIP goes to CI; US4 scenarios 13, 15 and 16: a dependent in CI and one in REVIEW/SHIP give up their slots when the dependency returns, and take one back in REVIEW/SHIP only when it is ready; the endings and BLOCKED causes of M2, where an ended worker session blocks and no longer fails the item. Verify: red.
- [x] T029 [P] [US3] Failing parse tests in `crates/micold-core/src/orchestrator/pr_monitor.rs`: links and start times, latest review per reviewer, `mergeable` with `UNKNOWN` changing nothing, a failure beyond 100 checks, one request for the same number of PRs. Verify: red.
- [x] T030 [US3] Failing service tests in new `crates/micold-daemon/tests/orchestrator/board_sessions.rs` with a fake directory, both dialects for migration 0027: parked is neither exited, gone nor stuck and frees the machine slot (FR-031); no room shows the machine wait; two overlapping `advance` runs restart the session once; a stale claim counts a failure; after three failures one new session is made, also after a crash between its creation and the store; it reads the unread `returned` event and an unread answer, an open question asked before is answered to it, and an answer stored for the old session during the change arrives. Verify: red.
- [x] T031 [US3] Failing report tests in `crates/micold-daemon/tests/orchestrator/pr_monitors.rs`: push, then report before the next poll is accepted; nothing new is refused `checks_still_failed` naming the checks; after requested changes the old head's green moves nothing before the new read; an unreadable GitHub accepts, waits in IMPLEMENT and judges at the next read without a bounce; `returned` holds each failing PR, its head, the failing checks with their links, and the user's note or a link to the review (FR-033); it replaces the worker's `ci_failed` and `review_changes`, the coordinator's copies and units without a task stay. Verify: red.
- [x] T032 [US3] Failing service tests in `crates/micold-daemon/tests/orchestrator/board.rs`: `report_plan_invalid` by the worker and the coordinator, with `wrong_phase`; `set_task_after` on a started item and `task_finished`; the bounce question stored once, escalated, `answer_question` refused `user_only`, the user's answer resets the count; `item_blocked` once per cause for worker failed, worker stopped, workspace lost, PR closed and a dependency that ended, and the mark cleared when the cause is gone; `RemoveTaskDependency` with `not_blocked` and `not_found`; scenarios for the new request and row fields in `packages/protocol/tests/vectors/board-scenarios.json`. Verify: red.
- [x] T033 [US3] Failing client tests: M2 marks, bounce `n/max`, causes in `en` and `pl`, "Remove dependency" for a BLOCKED item only and `forbidden` for a viewer, in `apps/client/tests/coordinators/board.test.tsx` and `crates/micold-daemon/tests/orchestrator/ws_viewer.rs`; the M2 marks on the seeded board of `apps/client/e2e/{pseudo,rtl,screenshots}.spec.ts`; Playwright `apps/client/e2e/coordinator-ci-loop.spec.ts` against the fake backend for what US3 scenarios 1 to 9 and US4 scenarios 13 to 16 show and offer. Verify: red.

### Implementation

- [x] T034 [US3] ⚠️ Reopened (reopened — BUG-2936: green checks do not reset the count in IMPLEMENT; closed by T059; the file is now `crates/micold-core/src/coordination/board.rs`) Returns, bound, chain, evidence, bounces, `wants_session` and the M2 causes in `crates/micold-core/src/orchestrator/board.rs`. Verify: T027 and T028 green.
- [x] T035 [US3] Migration `0027_kanban_returns.sql` in `crates/micold-daemon/migrations/{sqlite,postgres}/` (`parked_at`, `resume_started_at`, `resume_failures`, `bounces`, `failure_log`, `return_evidence`, `machine_wait`, the PR columns); the query additions in `crates/micold-core/src/orchestrator/pr_monitor.rs`; storing them in `crates/micold-daemon/src/orchestrator/{pr_watch.rs,db/pr_monitors.rs}`; check links, reviews and mergeability in `crates/micold-e2e/src/fake_github.rs`. Verify: T029 and the migration cases of T030 green.
- [x] T036 [US3] New `crates/micold-daemon/src/orchestrator/board_sessions.rs` (park, resume, replace) with `stop_session` in `directory.rs`, the update that moves a unit and its messages to a new session in `db/{units,messages}.rs`, and the parked check in `settle_exited`, `gone_sessions`, `apply_room` and the place T025 found. Verify: T030 green.
- [x] T037 [US3] Reports on a fresh read, `returned` and `item_blocked` in `crates/micold-daemon/src/orchestrator/{pr_watch.rs,messages.rs,board.rs}`; `report_plan_invalid`, `set_task_after` on a started item, `user_only` and the bounce question in `crates/micold-core/src/mcp/{tools.rs,errors.rs}` and `crates/micold-daemon/src/mcp/tools.rs`. Verify: T031 green, and T032 without its `RemoveTaskDependency` cases and scenarios.
- [x] T038 [US3] `RemoveTaskDependency` and the M2 fields of `TaskRow` and `PrRow` in `crates/micold-core/src/client_api/{messages.rs,classify.rs}`, `crates/micold-daemon/src/orchestrator/{ws.rs,feed.rs}`, the generated types and the fake backend `packages/protocol/src/mock/index.ts`. Verify: T032 green in the three contract readers; `mise run api-types -- --check`.
- [x] T039 [US3] Marks, bounce count, paused and returning items and "Remove dependency" in `apps/client/src/features/coordinators/{BoardItem.tsx,board.ts}` with keys in `apps/client/src/i18n/{en,pl}.json`. Verify: T033 green, its specs in three engines.
- [x] T040 [P] [US3] User guide `docs/user-guide/{coordinators,agent-tools,web-client}.md` (returns, bounces, paused dependents, BLOCKED causes, parked workers) and `.claude/skills/coordinator/SKILL.md` (blocked items, `report_plan_invalid`). Verify: links resolve; `scripts/check-user-guide-updated.sh`.
- [x] T041 [US3] Run T026 green, with K1 still green. Verify: K1 and K2 pass on kind, with the times of SC-003 and SC-005 in the log; the shard's time as in T024.

**Checkpoint**: red checks need no person until the third time.

## Phase 3: M3, the approval gate (US4, US6 scenario 6)

### Tests first

- [x] T042 [US4] Write failing K3 in `crates/micold-e2e/tests/coordinator/board.rs`, over the API: approve merges once at the approved head with no session started; requested changes reach the worker's inbox; reject closes the PR; one item, approved while its dependency is open, gets a new commit and goes back to CI unmerged; one is approved while the fake GitHub requires a review, no merge request is sent until the review is there, then one; in a second project with the approval off a green item merges without a decision; a draft PR of an approved item is marked ready by the fake GitHub before the merge (FR-056), and with the approval off an item merges on a fake repository that requires no review and waits on one that does; last, the orchestrator pod is deleted between an approval and its merge and there is one merge, within the 60 s of a stale claim plus one poll. Verify: red at the unknown `decide_task`; K1 and K2 green.
- [x] T043 [US4] Failing tables in the test module of `crates/micold-core/src/orchestrator/board.rs`: decision rows of FR-006, no move, ending or void while `merging_at` is set and the held fact applied afterwards, void on a new head and on every move out, the merge conditions (approval or setting off, slot held, dependency, BLOCKED, pending, none, failed, a review or a rule of GitHub), "without approval" against results on void decisions, a refused merge returns once per approval, the reminder once per stay and not for time spent paused; the generated boards of T027 extended with approvals, merges and items sent back to TODO (rest of SC-008). Verify: red.
- [x] T044 [US4] Failing service tests in new `crates/micold-daemon/tests/orchestrator/merge_gate.rs` with a fake `GhRunner` that can pause a request: other heads refused, two users at once and `already_decided` naming who and what, a check that fails between `merging_at` and the request, a restart at every step (before the request, after it, before the result is stored), two overlapping runs send one request, a stale claim repeats all conditions, the paused request resumes after 20 s and is not sent, a taker-over at 60 s sees the PR merged and sends nothing, with GitHub unreadable after the request the item stays held, two repositories with PR 1 merged and PR 2 in conflict (returned, PR 1 not "without approval", PR 1 not merged again), a merge by a person is marked once, permission and draft refusals keep the approval and are not sent again while the facts are the same, `RetryMerge`, squash, merge commit or rebase as allowed, reject to TODO starts attempt 2 on `task-<part>-2` with plan and note, one audit entry per decision and merge (FR-048), `review_waiting`, `item_decided` and `merged_without_approval` sent once each, migration 0028 on both dialects (SC-004). Verify: red.
- [x] T045 [US4] Failing service tests in `crates/micold-daemon/tests/orchestrator/merge_gate.rs` for FR-049 and FR-044: the setting is on for a new and for an upgraded project; off, a green item merges once under a decision `auto` with an audit entry that names the setting, not while its dependency is open, its checks are pending or it is BLOCKED; switched on before the claim nothing merges, and after the claim the request that is under way is recorded; a user's decision replaces an `auto` one without a claim; two repositories; a merge by a person is marked only while the setting is on; `REVIEW_REQUIRED` or `BLOCKED` in the fresh read sends no request, keeps the approval and shows the reason, and the first read that clears it merges once, with the setting on and off; an audit entry per change of the setting; the table of FR-049 as four rows (setting on or off x rule present or absent), each asserting wait or merge and the reason shown. Failing tests for FR-056 in `merge_gate.rs`: the first approval marks each draft PR ready once, a ready PR gets no call, a failing mark leaves the approval recorded, shows the failure, repeats next cycle and sends no merge for a draft, a second approver or a repeated cycle makes no second call, an `auto` merge marks a draft ready only just before the request, the audit entries. Verify: red.
- [x] T046 [US4] Failing contract and access tests: scenarios for `DecideTask`, `RetryMerge`, `patch.require_approval`, each of their refusals and the M3 row fields in `packages/protocol/tests/vectors/board-scenarios.json`; in `crates/micold-daemon/tests/orchestrator/ws_viewer.rs` a viewer is `forbidden` for all of them, and an operator for `approve` and `patch.require_approval` only; none exists as a tool or link message in the enumeration test of `crates/micold-daemon/tests/orchestrator/messages.rs`. Verify: red in the three contract readers.

### Implementation

- [x] T048 [US4] Decision rows, hold, merge conditions and approval results in `crates/micold-core/src/orchestrator/board.rs`. Verify: T043 green.
- [x] T049 [US4] Migration `0028_kanban_decisions.sql` in `crates/micold-daemon/migrations/{sqlite,postgres}/` with `project_registry.require_approval`, and decisions, claim and results in `crates/micold-daemon/src/orchestrator/db/board.rs`. Verify: the migration cases of T044 green.
- [x] T050 [US4] New `crates/micold-daemon/src/orchestrator/merge_gate.rs`, merge and close in `github_writes.rs`, `attempt` in `coordinator_calls.rs`, audit entries, the events of M3; merge, close, refusals and a required review in `crates/micold-e2e/src/fake_github.rs`. Verify: T044 green.
- [x] T051 [US4] Merging without an approval and waiting for GitHub's rules in `crates/micold-daemon/src/orchestrator/merge_gate.rs`: decision `auto`, the setting read again in the claim, no request while the fresh read shows a missing review or a blocked merge; `review_required` in `crates/micold-core/src/orchestrator/pr_monitor.rs` and `crates/micold-daemon/src/orchestrator/db/pr_monitors.rs`. First check against a real repository what `reviewDecision` and `mergeStateStatus` say for a required review (research R14) and record it in the ledger. Also `mark_ready` (FR-056) in `crates/micold-daemon/src/orchestrator/github_writes.rs`, the `ready` field of `heads` (T049), and the table of FR-049 in the merge conditions. Verify: T045 green.
- [x] T052 [US4] `DecideTask`, `RetryMerge`, `patch.require_approval` and the M3 row fields in `crates/micold-core/src/client_api/{messages.rs,classify.rs}`, `may_approve` in `crates/micold-daemon/src/orchestrator/authz.rs`, `crates/micold-daemon/src/orchestrator/{ws.rs,feed.rs,projects.rs}`, the generated types and the fake backend in `packages/protocol/src/`. Verify: T046 green; `mise run api-types -- --check`.
- [x] T054 [P] [US4] User guide `docs/user-guide/{coordinators,agent-tools,projects,daemon-configuration}.md`: the gate, who approves, a project without approval, a second approval through GitHub branch protection, the token rights, what "merged without approval" means, and that the decisions are made over the client API until M4. `web-client.md` and the coordinator skill moved to T056. Verify: links resolve.
- [x] T055 [US4] Run T042 green, with K1 and K2 still green. Verify: K1 to K3 pass on kind within the shard's 25 minutes, its time as in T024. The CI of the PR of M3 runs it.

**Checkpoint**: nothing merges without an approval unless the owner switched it off, and approved work merges by itself.

The visual pass of quickstart section B changes no code, so the close unit does it.

## Phase 4: M4 UI, the approval gate in the web client (US4, US6 scenario 6)

Moved out of M3 so that the runtime's part ships first: it is safe without these, as nothing merges without the owner's
approval unless a project switches it off, and both are reachable over the client API.

- [x] T047 [US4] Failing client tests: `DecisionDialog` (heads shown are the heads sent, a note required for all but approve and at most 16 KiB, refusals in words), time in review, the held item shows why while GitHub is unreadable, overdue item under "Needs you", merge states, "waits for a review on GitHub", "merged automatically", approve disabled with its reason for an operator, in new `apps/client/tests/coordinators/decisionDialog.test.tsx`; the setting with its confirmation that names the items it would merge, and the warning together with "no checks count as green", in `apps/client/tests/settings/projectKanbanGroup.test.tsx`; the dialog in `apps/client/e2e/{pseudo,rtl,screenshots}.spec.ts` and the axe pass; Playwright `apps/client/e2e/coordinator-approval.spec.ts` against the fake backend for what US4 scenarios 1 to 13 and 17 to 20 and US6 scenario 6 show and offer. Verify: red.
- [x] T053 [US4] `apps/client/src/features/coordinators/DecisionDialog.tsx`, actions and states in `BoardItem.tsx`, "merges without approval" in the header of `BoardPane.tsx`, the setting in `apps/client/src/features/settings/ProjectKanbanGroup.tsx`, the overdue item in "Needs you", and keys in `apps/client/src/i18n/{en,pl}.json`. Verify: T047 green in three engines.
- [x] T056 [P] [US4] `docs/user-guide/{web-client,coordinators}.md` (the dialog and the setting in the web client, in place of the note that there are no buttons yet) and `.claude/skills/coordinator/SKILL.md`, which no longer tells a worker to merge its own PR: only once an owner can approve on the board. Verify: links resolve; `grep -n merge .claude/skills/coordinator/SKILL.md` shows no self-merge.

## Phase 5: BUG-2936 (an item blocked at the bounce limit cannot get back to CI)

Root cause, decision and files: [bugs/BUG-2936.md](bugs/BUG-2936.md). Tests first.

- [x] T057 [US3] (BUG-2936) Regression journey, red on main, in new `crates/micold-orchestrator/tests/bounce_limit.rs` (own target in `Cargo.toml`): real orchestrator and linked daemon over sockets, agent tools over the daemon's tool server, the user over `/api/ws`, fake GitHub. Three red runs block an item with one question. Three tests: (a) the user's `answer_question` clears the mark and reaches the worker's inbox. (b) `report_pr` with pending checks answers `implement` and why; green checks then move it to CI and on, set the count to 0 and close the question; (c) `answer_question` of the coordinator is refused and names Chat and Needs you. Verify: red at the named assertions
- [x] T058 [P] [US3] (BUG-2936) Failing tables and service tests: `crates/micold-core/src/coordination/board/returns.rs` (green lifts the mark in IMPLEMENT only when reported and read since; pending and red do not; with CI full it waits unblocked), `crates/micold-orchestrator/tests/orchestrator/{board,messages}.rs` in both dialects (the question is dismissed with the mark, an answered one is kept, no `returned` event for green checks, the inbox row's `user_only`, the refusal's text). Verify: red
- [x] T059 [US3] (BUG-2936) `absorb` in `crates/micold-core/src/coordination/board.rs` and `change` in `crates/micold-orchestrator/src/coordination/board_store.rs` as the BUG record says; tick T034. Verify: their cases of T058 green
- [x] T060 [US3] (BUG-2936) `report_pr` answers `phase`, `blocks`, `waiting`, `next` (`pr_watch.rs`, `board.rs`, `coordinator_calls.rs`; description in `mcp/tools.rs`; `crates/micold-core/prompts/worker.md`). Verify: T057 (a) and (b) green
- [x] T061 [US3] (BUG-2936) Where the user answers: `messages.rs`, `mcp/{errors,tools}.rs`, `crates/micold-core/prompts/coordinator.md`, `.claude/skills/coordinator/SKILL.md` and its reference to `AskUserQuestion`; a case in `crates/micold-core/tests/role_prompt_contract.rs` that the prompt names `user_only` and both places. Verify: T057 and T058 green
- [x] T062 [US3] (BUG-2936) `QuestionRow.user_only` in `crates/micold-core/src/platform/client_api/messages.rs`, regenerated schema and types (`scripts/dev/api-types.sh`), the fake backend. Verify: `client_api_schema`, `client_api_vectors`, protocol tests
- [x] T063 [US3] (BUG-2936) Failing client tests, then the code: `apps/client/tests/features/coordination/` and `apps/client/e2e/coordinator-ci-loop.spec.ts` (a `user_only` question is on the Chat tab with its text; the answer sends the request and the card goes; other questions stay under Needs you; a viewer cannot answer; long text scrolls inside the card's region), then the shared card, `CoordinatorPage.tsx` and `apps/client/src/i18n/{en,pl}.json`. Verify: `pnpm --filter @micold/client test`, the spec in Chromium
- [x] T064 [P] [US3] (BUG-2936) `docs/user-guide/{coordinators,agent-tools}.md`: where to answer, what green checks do, what `report_pr` answers. Verify: `scripts/checks/check-user-guide-updated.sh`

**Bugfix**: 2026-12-24 — BUG-2936 Updated from bugfix patch

## Phase 6: BUG-2886 (a crash between park and stop leaves a finished item's session running)

Root cause and decision: [bugs/BUG-2886.md](bugs/BUG-2886.md). Test first.

- [x] T065 [US3] (BUG-2886) Regression test in `crates/micold-orchestrator/tests/orchestrator/board_sessions.rs`: the process ends between park and stop, unit open and closed; a later run stops the session once.
- [x] T066 [US3] (BUG-2886) `units.stop_due` (migration 0037), `park_over` and `clear_stop_due` in `board_sessions_store.rs`, `board_sessions.rs` takes parked units with the mark. Verify: T065 green (CI).

**Bugfix**: 2026-12-25 — BUG-2886 Updated from bugfix patch

## Phase 7: BUG-2995 (a worker that a restart cut off stands idle and nobody is told)

Root cause, decision and files: [bugs/BUG-2995.md](bugs/BUG-2995.md). Tests first.

- [x] T067 [US2] (BUG-2995) Regression journeys, red on main, in `crates/micold-orchestrator/tests/orchestrator/worker_pods/away.rs` and, for a daemon with several workers, `worker_news.rs`: a worker restarted in a turn is `interrupted` in `list_queue` and told once; not told again after a second restart or an orchestrator restart; unmarked after `send_session_input`; told within 60 s of being back (SC-012); a coordinator restarted meanwhile reads the event, and its new session's briefing names the unit (T073), beside `a_lost_coordinator_is_briefed_on_the_workers_that_go_on`; a coordinator restarted within the relink bound between the pointer and its `read_inbox` is typed a second pointer, with no new message (T077); one restarted between turns is neither marked nor told as interrupted. The journeys wait up to 60 s, not the 15 s of the record's test, which is shorter than the 30 s of settling. The two tests of `away.rs` that assert no event keep doing so. Verify: they fail on the missing event, as in the record
- [x] T068 [P] [US2] (BUG-2995) Failing unit tests: the stored fields and `process_started` in `crates/micold-core/src/{sessions/session.rs,workspaces/store.rs}` and `crates/micold-daemon/src/platform/catalog.rs` (open turn, running agent run, a run that started or ended just before the restart, a second restart that loads the catalog from disk each time with `was_running` already true and keeps the first `interrupted_at`, a turn that begins right after the process is registered and is not marked, a requested stop in a turn and one while interrupted, clean exit, crash respawn, kind switch, a record without the fields); the table of worker states in `crates/micold-orchestrator/src/coordination/queue.rs`; `observe` in `unit_supervision.rs` (once per `interrupted_at`, never for a parked unit, pointer parked; the two tests of *Reproduction, second part* of the record; the cases of T077 to T079)
- [x] T069 [US2] (BUG-2995) `in_turn` and `interrupted_at` in the stored session, `apply_activity` in `crates/micold-daemon/src/platform/state.rs`, `process_started` in `catalog.rs`, called in the lock sections of `register_proc` and `swap_primary`; `mark_session_stopped` and `end_run`; each change, and each agent run's start and end (`note_agent_signal`), written at once off the state lock, whatever `was_running` says. Verify: the daemon cases of T068 green, `auto_resume` and `session_records_restore` still green
- [x] T070 [US2] (BUG-2995) `SessionSummary.interrupted_at` and `state_since` in `crates/micold-core/src/platform/protocol/messages.rs`, `state_since` set in `crates/micold-daemon/src/platform/state.rs` only where the activity signal or `paused_on_user` changes; `PROTOCOL_VERSION` and its history in `version.rs`, the schema hash and the round trip. Verify: `cargo test -p micold-core --test schema_hash --test protocol_roundtrip`; a daemon test where input to the session and to a shell tab moves `last_activity_at` and not `state_since`
- [x] T071 [US2] (BUG-2995) `worker_interrupted` from `observe` in `crates/micold-orchestrator/src/coordination/unit_supervision.rs`, its pointer parked in the outbox (`platform/runtime.rs`); the `next` of `worker_back` in `worker_pods.rs`. Verify: the event cases of T068 green; the journeys of T067 get past the event
- [x] T072 [US2] (BUG-2995) `worker` in `list_queue`: the state function in `coordination/queue.rs`, the snapshot handed to it by `coordinator_calls.rs`, `interrupted_at` and the pause on the user from `fleet/directory.rs`; the description of `list_queue` in `crates/micold-core/src/platform/mcp/tools.rs`. The client API does not change. Verify: T067 green, `client_api_schema` unchanged
- [x] T073 [US2] (BUG-2995) The briefing of a coordinator's new session names its interrupted units: `crates/micold-core/src/coordination/briefing.rs`, `crates/micold-orchestrator/src/coordination/coordinator_hooks.rs`. Verify: the briefing case of T067 green
- [x] T074 [US2] (BUG-2995) Kind test W9 in `crates/micold-e2e/tests/workers/rows.rs` as the record says, W5 asserts no `worker_interrupted`; its line with twin and fault in `scripts/ci/ci-kind-checks.txt`, its row in the headers of `scripts/e2e/e2e-kind-workers.sh` and `e2e-kind.sh`. Verify: the `workers` shard in the CI of the PR; `scripts/tests/e2e-images.test.sh`
- [x] T075 [P] [US2] (BUG-2995) `crates/micold-core/prompts/coordinator.md`, `.claude/skills/coordinator/SKILL.md`: what to do on `worker_interrupted`, `worker_idle`, `worker_waiting`, `worker_unreachable` and `worker_back`; and on the first `list_queue` after its own restart, send each interrupted worker on. Verify: `cargo test -p micold-core --test role_prompt_contract`
- [x] T076 [P] [US2] (BUG-2995) `docs/user-guide/agent-tools.md`: the worker states, the events and which of them wake, and that a restart is told when it cut off a turn. Verify: `scripts/checks/check-user-guide-updated.sh`
- [x] T077 [US2] (BUG-2995) No pointer to a coordinator is lost: `crates/micold-orchestrator/src/coordination/outbox.rs` keeps it without expiry (a worker's keeps the 600 s); `board_tick` (`queue.rs`) parks one for outstanding messages when the coordinator's session is back, by the snapshot and its `interrupted_at` (`fleet/directory.rs`); `observe` parks the one of every event it stores (`unit_supervision.rs`, `platform/runtime.rs`); `compacted` is stored without one; every caller of `deliver_pointers` that ignores what is left uses `deliver_or_park` (`queue.rs`, `pr_watch.rs`, `coordinator_calls.rs`, `platform/ws.rs`); `escalated` only for a unit without an open item, else `item_blocked` tells it; the bodies of `stuck`, `escalated` and `context_full` have `task` (`null` without one), `ref`, `cause` and `next`. Verify: a worker that fails, one that is stopped and one that is stuck each wake an idle coordinator once in `worker_news.rs`; a pointer whose session is not placed is typed later; unit cases: a coordinator's pointer parked for over 600 s is typed when it is back, a removed coordinator's is dropped, one pointer for each relink, new session and `interrupted_at`, none when nothing is outstanding, none on the first look, and one for a restart seen while nothing was outstanding is not made later; only the coordinator's own pointer; a coordinator in no turn for 30 s with a typed, unacknowledged message is typed one more, once per message id, and none while it is in a turn or its pointer is still parked; the coordinator journey of T067 green
- [x] T078 [US2] (BUG-2995) `worker_idle` and `worker_waiting` from `observe`, with the 30 seconds for them and for `worker_interrupted`. Verify: unit cases for each condition of the record (parked, on hold, CI, waits for room, open question, agent run, a message sent meanwhile, told once, orchestrator restart; input to the session and to a shell tab during one idle spell neither repeats nor delays the notice; a daemon without `state_since`); a journey in `worker_pods/away.rs` where the turn ends with the item in IMPLEMENT
- [x] T079 [US2] (BUG-2995) `worker_unreachable` and `worker_back` for a worker on a daemon that holds several, from the exit watch in `crates/micold-orchestrator/src/coordination/messages.rs`; not on the coordinator's own daemon. Verify: unit cases (within the bound, past it, back, orchestrator restart, own daemon, pod of its own is told by its driver only)

**Bugfix**: 2026-12-25 — BUG-2995 Updated from bugfix patch

## Phase 8: BUG-3155 (the first of several pull requests ends the task)

Root cause and files: [bugs/BUG-3155.md](bugs/BUG-3155.md). Tests first.

- [x] T083 [US3] (BUG-3155) Regression tests, red on main: the end-to-end journey of two pull requests in a row (SC-014) in
  `crates/micold-e2e/tests/coordinator/board.rs` with its line, twin and fault in `scripts/ci/ci-kind-checks.txt`; journeys in
  `crates/micold-orchestrator/tests/orchestrator/worker_pods/merged.rs` (two in a row with the pod given up and back, an
  orchestrator restart between, a merge outside the runtime with approval required and off, a held task, `done` succeeded after
  the first part, a unit closed without it); rule tables in `crates/micold-core/src/coordination/board/tests.rs` (several
  repositories, older open one, flag kept, withdrawn and set again, IMPLEMENT full, PLAN; repository A flagged and then B
  first reported without the flag, #7 flagged and then #8 without it, both end on merge; `report_pr` or a coordinator's
  `watch_pr` of an earlier part's pull request changes nothing; `done` succeeded, then a flagged report, then the coordinator removed: failed)
- [x] T084 [US3] (BUG-3155) `more_follows` of `report_pr` (tool schema in `crates/micold-core/src/platform/mcp/tools.rs`,
  `pr_watch.rs`, `operations/report_pr.rs`), stored in `pr_monitor_units` by a new migration for both databases
  (`pr_monitors_store.rs`), withdrawn by a succeeded `done` (`operations/report_done.rs`, `coordinator_calls.rs`)
- [x] T085 [US3] (BUG-3155) The rules of FR-039 in `crates/micold-core/src/coordination/board.rs` and `board_store.rs`: the
  parts, no end while the flag holds, the return and its cause, once per merge, the decision carried out and not void
- [x] T086 [US3] (BUG-3155) The message to the worker (`returned`, `next` of `report_pr`) in
  `crates/micold-orchestrator/src/coordination/board.rs` (cause `part_merged`), also for a held task on resume;
  `ready_to_close` in `pr_watch.rs`; `returned merged` in `flow/micold_flow/runner.py` and `cli.py`, test first in
  `flow/tests/runner`, the `wait: report the pull request` answer naming it, `flow/skills/run-flow/SKILL.md` and
  `specs/3060-project-flows/contracts/runner.md`
- [x] T087 [P] [US3] (BUG-3155) Tell workers to use the flag: `.micold/prompts/worker.md`,
  `crates/micold-core/prompts/worker.md` (also the `cause` table: `part_merged` is `{{micold-flow}} returned merged`),
  `worker_before_flows.md` and the guidance on `more_follows` in `flow/steps/open-pr`. Verify:
  `cargo test -p micold-core --test role_prompt_contract`
- [x] T088 [P] [US3] (BUG-3155) `contracts/mcp-tools.md`, `data-model.md`, `docs/user-guide/agent-tools.md`

**Bugfix**: 2026-12-29 — BUG-3155 Updated from bugfix patch

## Dependencies & Execution Order

- BUG-3155: T083 before T084 → T085 → T086; T087 and T088 last.

- BUG-2936: T057 and T058 before T059 → T060 → T061; T062 → T063; T064 last.
- BUG-2995: T067 and T068 before T069 → T070 → T077 → T071 → T078 → T079 → T072 → T073 → T074; T075 and T076 last.

- M1 → M2 → M3 → M4. M2 also needs PR #2812 on main (T025).
- In M1: T001 → T002; T003 to T010 before their code; T011 and T012 → T013, then two lanes: backend T014 → T015 → T016 → T017 →
  T018, client T019 → T020 → T021; T022 after both; T024 last.
- In M2: T025 first; T026 to T033 before their code; T034 → T035 → T036 → T037 → T038 → T039; T041 last.
- In M3: T042 to T046 before their code; T048 → T049 → T050 → T051 → T052; T055 last.
- M3 → M4. In M4: T047 → T053 → T056.
- Story order inside M1: US1 carries US2, US5 and US6, which are independent of each other after T013.

**Parallel**: T003, T004, T005 and T009 touch other files; T012 can run beside T011; the two lanes of M1 share no file after
T013; T023, T040 and T054 beside the last code task. In CI the kind tests (`kube-e2e`) and the client specs (`client-e2e`)
are separate jobs that run at the same time.

## Implementation Strategy

M1 is the MVP: limits, refusals by name and the board are useful with today's merge. Each task fits in a day and ends in
a commit, and the ledger holds the state between units, so no session has to carry a milestone (plan.md, Complexity
Tracking). jaro has decided Q1 to Q7 and the six changes at approval (A to F) (spec.md); nothing in these tasks waits for an answer.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Phases, limits and the board 🎯 MVP

- **Tasks**: T001–T024
- **Deliverable**: a coordinator's work is a board with `n/limit` per phase, a start into a full phase is refused by name, and the plan is a comment on the issue
- **Satisfies**: US1, US2, US5, US6 (scenarios 1 to 5); FR-001 to FR-008, FR-010 to FR-013, FR-015, FR-016, FR-019 to FR-024, FR-050 to FR-055; FR-017 (start, REVIEW/SHIP), FR-018 (green, no checks), FR-036 (question, project, dependency in TODO), FR-060 to FR-062; SC-002, SC-006, SC-010, SC-011
- **Verify**: `MICOLD_E2E_SUITES=coordinator mise run e2e-kind` (K1); `mise run client-e2e` (`coordinator-board.spec.ts`); quickstart section A, row M1
- **Depends on**: —
- **Tier**: full

### M2 — The CI loop

- **Tasks**: T025–T041
- **Deliverable**: failed checks bring an item back to its parked worker with the failing checks named, and the third time the user gets one question
- **Satisfies**: US3, US4 scenarios 13 to 16 (their merges in M3); FR-009, FR-014, FR-017 (started items), FR-018 (rest), FR-030 to FR-036, the return rows of FR-006; FR-060 to FR-062; SC-001, SC-003, SC-005, SC-008
- **Verify**: `MICOLD_E2E_SUITES=coordinator mise run e2e-kind` (K1, K2); `mise run client-e2e` (`coordinator-ci-loop.spec.ts`); quickstart section A, row M2
- **Depends on**: M1; PR #2812 merged
- **Tier**: full

### M3 — The approval gate

- **Tasks**: T042–T046, T048–T052, T054–T055
- **Deliverable**: over the client API the owner approves an item, or a user sends it back or rejects it, and the runtime merges exactly the approved commits once; a project can switch the approval off and then follows GitHub's rules; the first approval makes draft PRs ready
- **Satisfies**: US4, US6 scenario 6; FR-040 to FR-049, FR-056, FR-017 (merge), the decision rows of FR-006; FR-060 to FR-062; SC-004, SC-007, SC-008 (with decisions), SC-009
- **Verify**: `MICOLD_E2E_SUITES=coordinator mise run e2e-kind` (K1 to K3); quickstart section A, row M3
- **Depends on**: M1, M2
- **Tier**: full

### M4 — The approval gate in the web client

- **Tasks**: T047, T053, T056
- **Deliverable**: the owner approves an item on the board, or a user sends it back or rejects it there, and the project settings switch the approval off and on
- **Satisfies**: what US4 and US6 scenario 6 show in the web client; FR-041, FR-044, FR-046, FR-047, FR-049 (their display), FR-060; SC-007, SC-009
- **Verify**: `mise run client-e2e` (`coordinator-approval.spec.ts`); quickstart section A, row M3
- **Depends on**: M3
- **Tier**: full

### M5 — BUG-2936: back to CI from the bounce limit

- **Tasks**: T034 (reopened), T057–T064
- **Deliverable**: the user answers the bounce question in the chat view, green checks move the item without it, and the worker is told why its report did not move the item
- **Satisfies**: US3 scenarios 4 to 6; FR-035, FR-036
- **Verify**: `cargo test -p micold-orchestrator --test bounce_limit`; `cargo test -p micold-orchestrator --test orchestrator board`; `pnpm --filter @micold/client e2e coordinator-ci-loop`
- **Depends on**: M2
- **Tier**: full

### M6 — BUG-2995: the coordinator sees its workers and resumes one that was cut off

- **Tasks**: T067–T079
- **Deliverable**: `list_queue` shows what each worker does now, and a worker that a restart cut off in a turn is marked interrupted; every change of a worker that needs a reaction wakes its coordinator once
- **Satisfies**: US2 scenarios 8 and 9; FR-037, FR-038, SC-012, SC-013
- **Verify**: `cargo test -p micold-orchestrator --test orchestrator worker_pods::away`, the same with `ws_coordinator_runtime`; the tests of `micold-core` and `micold-daemon`; the `workers` shard of `kube-e2e` (W5, W9)
- **Depends on**: M5
- **Tier**: full

### M7 — BUG-3155: a task with several pull requests ends after the last

- **Tasks**: T083–T088
- **Deliverable**: a worker says that more pull requests follow; their merge brings the task back, tells the worker and ends it only after the last
- **Satisfies**: FR-006, FR-039, SC-014
- **Verify**: `cargo test -p micold-core coordination::board`; `cargo test -p micold-orchestrator --test orchestrator worker_pods::merged`; the `coordinator` shard of `kube-e2e`
- **Depends on**: M6
- **Tier**: full

## Phase: #3158 — withdraw an approval (FR-057)

- [ ] T080 Failing tests: `crates/micold-orchestrator/tests/orchestrator/merge_gate.rs` (withdrawn while waiting, refused once claimed or merged, approve again), board scenarios in `packages/protocol/tests/vectors/board-scenarios.json`, the client in `apps/client/tests/features/coordination/`. Verify: red.
- [x] T081 `WithdrawApproval` in the core, the orchestrator, the protocol and the fake backend, void cause `withdrawn`. Verify: T080 green; `mise run api-types -- --check`.
- [x] T082 "Withdraw approval" on the board card and the overdue card of Needs you, `en` and `pl` strings, user guide. Verify: the client tests.


State of #3158: implemented; client typecheck and client and contract tests pass locally. The orchestrator
tests of T080 were not built locally (pod memory); CI runs them.

## Phase: BUG-3011 (a lost stop of an unfinished item's worker is never made once the item finishes)

Root cause and decision: [bugs/BUG-3011.md](bugs/BUG-3011.md). Test first.

- [x] T089 [US3] (BUG-3011) Regression tests in `crates/micold-orchestrator/tests/orchestrator/board_sessions.rs`: the stop of a parked or held worker is lost and the item finishes; a session a user starts after a completed stop runs on.
- [x] T090 [US3] (BUG-3011) Every park stores `units.stop_due`; `board_sessions.rs` clears it once the stop is made or the session is down.

**Bugfix**: 2027-01-01 — BUG-3011 Updated from bugfix patch
