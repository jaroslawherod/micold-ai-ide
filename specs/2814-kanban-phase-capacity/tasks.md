# Tasks: Workers manage work as a kanban with phase capacity

**Input**: `specs/2814-kanban-phase-capacity/` (spec.md, plan.md, research.md, data-model.md, contracts/, quickstart.md)

**Tests**: mandatory (Constitution I). Each milestone starts with its failing kind end-to-end test, then the failing tables
and service tests, then code. A test task is committed red before the task that turns it green.

**Documentation**: each milestone updates the user guide and the coordinator skill in the same PR (Constitution VII, FR-061).

**Format**: `[ID] [P?] [Story] Description with path`, then `Verify:`. `[P]` = other files than its neighbours and no
dependency on an unfinished task. A task without a story label serves all stories of its milestone.

Phases are the order of work; the [Milestones](#milestones) section says what ships. Three milestones, one PR each,
matching plan.md row for row. "Both dialects" means SQLite and PostgreSQL.

## Phase 1: M1, phases, limits and the board (US1, US2, US5, US6) 🎯 MVP

### Setup: the kind harness

- [ ] T001 Build the kind harness (research R9): `scripts/e2e-kind-board.sh` starts the kind stack with `MICOLD_LOCAL_FAKES=1`, copies the stand-in CLI and its fixtures into the pods, forwards web, API and fake GitHub, runs Playwright with the new `apps/client/playwright.kind.config.ts` (Chromium) and has one check call per row; `MICOLD_PR_POLL_SECS` 5 in `deploy/helm/micold/ci/local-fakes.yaml`; shard `board` in job `kube-prod-e2e` of `.github/workflows/ci.yml` (Playwright installed there, 25 minute limit kept); row `K1|board|...` in `scripts/e2e-inventory.txt`; `scripts/tests/e2e-inventory.test.sh` copies the new script in `copy_tree` and keeps `board` in its matrix cases; new `scripts/tests/e2e-kind-board.test.sh`. First check that the coordinator's own pod sees `/tmp/fake-bin`, and record the result in the ledger. Verify: both shell tests green; the script reaches Playwright on kind.
- [ ] T002 Write failing K1 in `apps/client/e2e/kind/board.spec.ts` as plan.md *Milestones* states it: PLAN 1 and IMPLEMENT 1 set in the project settings, second start refused naming PLAN `1/1`, recorded plan is one comment in the fake GitHub, item moves to IMPLEMENT `1/1`, a `fast-path` item refused for IMPLEMENT while PLAN is free, limit 2 shows `1/2` in a second window within 5 s and the start succeeds, green PR brings the item to REVIEW/SHIP; no daemon name on the page. Verify: `scripts/e2e-kind-board.sh` fails at the first missing board element, not in the harness.

### Tests first

- [ ] T003 [P] [US1] Failing tables for `start_check`, `observe`, `settle`, `needed` and `Occupancy` in the test module of new `crates/micold-core/src/orchestrator/board.rs`: every start refusal with its count and limit, global cap over projects, two coordinators in one project, `after` met in CI, fast path target; forward rows and endings of FR-006; an old `facts_at` gives no move; no checks counts as green only with the project's setting; the order of FR-008, BLOCKED passed over, an item over its limit, needed items through several edges and projects (FR-019). Verify: `mise run test-core` red.
- [ ] T004 [P] [US6] Failing tables for defaults, overrides and ranges in the test module of new `crates/micold-core/src/orchestrator/kanban.rs` (limits 1 to 100, `global_cap` 1 to 1000, `return_overflow` 0 to 10, `max_ci_bounces` 1 to 20, `review_reminder_hours` 1 to 720, `fast_path_label` 1 to 50 characters; an override has no `global_cap`), and for a bad `[kanban]` value naming its key in `crates/micold-core/src/daemon_config/validate.rs`. Verify: red.
- [ ] T005 [P] [US1] Failing migration tests in `crates/micold-daemon/tests/orchestrator/store_migrations.rs`, both dialects: a v0025 store with a task in every state is placed by the table of data-model.md, `reported_at` in milliseconds, nothing stopped, phases over their limit kept (FR-003, SC-010); `facts_at` is 0 for every monitor, and an item in CI moves after the first read. Verify: red.
- [ ] T006 [US1] Failing service tests in new `crates/micold-daemon/tests/orchestrator/board.rs` (wired in `main.rs`): two starts for the last slot over two PostgreSQL connections give one start and one refusal (R2); a restart between a move and its effect; replayed events; a question stored just before the transaction holds its item in PLAN (FR-023); a failed start goes back to TODO; `capacity_free` once with target phases (FR-016); DONE on merge and on a succeeded `done` without PRs; the coordinator removed (last rows of FR-006); no checks for 10 minutes gives one event; an ended worker session fails the item as today (until M2); an item in TODO that becomes needed gives one `capacity_free`; a green result read before the report moves nothing. Verify: red.
- [ ] T007 [US5] Failing plan and fast path tests in `crates/micold-daemon/tests/orchestrator/board.rs` with a fake `GhRunner`: empty and over 16 KiB refused, one comment then the same one edited, a lost answer found by its marker, two overlapping `advance` runs give one comment, a plan recorded during a post is sent next, failure classes with retries after 1, 5 and 15 minutes without holding the item (FR-022); label read before the claim, unreadable labels start in PLAN, `unknown_repository`. Verify: red.
- [ ] T008 [US2] Failing contract tests: `TaskRow`, `ProjectBoard`, `GetTaskPlan`, `patch.kanban` and `invalid_kanban` in `crates/micold-core/tests/client_api_schema.rs`; viewer `forbidden` for `patch.kanban`, and the enumeration that no tool or link message sets limits, in `crates/micold-daemon/tests/orchestrator/{ws_viewer,ws_project_settings}.rs`; `applyChanges` for both rows in `packages/protocol/tests/`. Verify: red.
- [ ] T009 [P] [US2] Failing jest in new `apps/client/tests/coordinators/board.test.tsx` and `apps/client/tests/projectKanbanGroup.test.tsx`: `boardOf` counts and marks, `n/limit`, full and over-full in words, items of the other coordinator, TODO reorder and cancel, viewer without actions, empty state, phone selector, a key in `en` and `pl` for every phase, mark, cause and refusal that M1 can show (SC-007), no timer in `features/coordinators` (FR-052); settings card with own, default and refused values. Verify: red.
- [ ] T010 [US2] Write failing Playwright `apps/client/e2e/stack/coordinator-board.spec.ts` with `github: true` in `apps/client/e2e/stack/fixtures.ts` and `stackProcess.ts` starting `micold-fake-github`: US1, US2, US5 and US6 scenarios through the page, keyboard only, phone width, viewer, second window; the seeded board in `apps/client/e2e/{pseudo,rtl,screenshots}.spec.ts` and the axe pass in both themes (SC-009); add the fake's build to task `client-e2e-stack` in `mise.toml` and the CI job. Verify: red in three engines for the missing board.

### Implementation

- [ ] T011 [US1] The engine in `crates/micold-core/src/orchestrator/board.rs` (`Phase`, `Ending`, `ItemState`, `Limits`, `Occupancy`, `start_check`, `observe`, `settle`, `needed`; no returns and no chain yet, and the interim ending "worker session ended: failed" of plan.md's table); `child_state.rs` reads the phase; `TaskState` and its `start_check` stay in `queue.rs` as a shim until T014 removes them, so every commit builds. Verify: T003 green.
- [ ] T012 [P] [US6] `kanban.rs` in `crates/micold-core/src/orchestrator/`, `[kanban]` in `crates/micold-core/src/daemon_config/{mod.rs,validate.rs}` and `crates/micold-daemon/src/orchestrator/config.rs`, `orchestrator.kanban` in `deploy/helm/micold/{values.yaml,values.schema.json,README.md}` and its config template. Verify: T004 green; `mise run chart-check`.
- [ ] T013 [US1] Migration `0026_kanban.sql` in `crates/micold-daemon/migrations/{sqlite,postgres}/` with every column and table of data-model.md M1 (next free number if #2812 took it), and `crates/micold-daemon/src/orchestrator/db/{board.rs,queue.rs,pr_monitors.rs}`: board lock, item rows, moves, blocks, plans, `facts_at`. Verify: T005 green.
- [ ] T014 [US1] The board service `crates/micold-daemon/src/orchestrator/board.rs` (`advance`, lock per task, claims, capacity version) with its triggers in `queue.rs`, `pr_watch.rs`, `messages.rs` and `coordinator_calls.rs`; `start_task` in its three steps; `capacity_free_for` over `start_check`; the `phase_open`, `no_checks` and `capacity_free` events. `TaskState` and the shim leave `queue.rs`. Verify: T006 without its tool cases green.
- [ ] T015 [US5] Tools in `crates/micold-core/src/mcp/{tools.rs,errors.rs}` and `crates/micold-daemon/src/mcp/tools.rs` for the M1 rows of contracts/mcp-tools.md: `record_plan`, `issue` of `enqueue_task`, `list_queue`, `no_capacity` with `full`, `wrong_phase`, `task` of `watch_pr`, `close_unit`. Verify: the tool cases of T006 and T007 green, without the label cases; every new code has an errors row.
- [ ] T016 [US5] `github_api.rs` (method and JSON body), new `github_writes.rs` (comment) and `plan_comment.rs` in `crates/micold-daemon/src/orchestrator/`; the label read in `start_task` of `queue.rs` before the claim (FR-024); labels and comments in `crates/micold-e2e/src/fake_github.rs`. Verify: T007 green.
- [ ] T017 [US2] `TaskRow`, `ProjectBoard`, `GetTaskPlan`, `patch.kanban` in `crates/micold-core/src/client_api/{messages.rs,classify.rs,diff.rs}` and `crates/micold-daemon/src/orchestrator/{ws.rs,feed.rs,projects.rs}`; regenerate with `mise run api-types`; `packages/protocol/src/` reducers and mock. Verify: T008 green; `mise run api-types -- --check`.
- [ ] T018 [US2] `apps/client/src/components/BoardColumn.tsx`, `apps/client/src/features/coordinators/{BoardPane.tsx,BoardItem.tsx,board.ts}` in place of `QueuePane.tsx` (removed with its test, its cases carried over), `child.ts`, keys in `apps/client/src/i18n/{en,pl}.json`. Verify: `board.test.tsx` green.
- [ ] T019 [US6] `apps/client/src/features/settings/ProjectKanbanGroup.tsx` in the project settings, with "use the default" per field, and its i18n keys. Verify: T009 green.
- [ ] T020 [US2] Theme tokens, focus order and right-to-left layout of `apps/client/src/components/BoardColumn.tsx` and `apps/client/src/features/coordinators/BoardPane.tsx` until the matrix specs of T010 pass. Verify: those specs green in three engines.
- [ ] T021 Move `crates/micold-e2e/tests/coordinator/{queue,prs}.rs` from task states to phases. Verify: suite `coordinator` of `mise run e2e-kind` in CI.
- [ ] T022 [P] User guide `docs/user-guide/{coordinators,agent-tools,web-client,projects,daemon-configuration}.md` (phases, limits, plan comment and the token right it needs, fast path, what stays as before until M2 and M3) and `.claude/skills/coordinator/SKILL.md` (refusals by phase, `record_plan`). Verify: links resolve; `scripts/check-user-guide-updated.sh`.
- [ ] T023 Run T002 and T010 green. Verify: `scripts/e2e-kind-board.sh` passes row K1; `mise run client-e2e-stack` for `coordinator-board.spec.ts`; the PR has the label `run-e2e`.

**Checkpoint**: the board limits and shows work; merges are done as before.

## Phase 2: M2, the CI loop (US3; US4 scenario 14)

### Tests first

- [ ] T024 Read what #2812 merged (`git log`, `specs/2286-coordinator/amend-m9-m10.md`) and record in the ledger where its stuck rule and ladder are called, which is where the parked check goes; if it merged with that wiring still open, the check goes into its pure rule and T035 says so in the ledger; if it is not merged, stop and report `blocked`. Verify: ledger row.
- [ ] T025 [US3] Write failing K2 in `apps/client/e2e/kind/board.spec.ts` with row `K2|board|...` in `scripts/e2e-inventory.txt` and its check call in `scripts/e2e-kind-board.sh`: the reported PR parks the worker (process gone in the daemon pod within 60 s, worktree there), no agent session runs or reads GitHub while the item is in CI (FR-034, SC-005), failed checks return the item within 60 s with `1/3` and the resumed worker names the failing check in its first reply, twice more gives BLOCKED, no process and one question with three summaries, the answer under "Needs you" lets the worker go on. Verify: red at the first parking check.
- [ ] T026 [US3] Failing generated boards for SC-001 and SC-008 in the test module of `crates/micold-core/src/orchestrator/board.rs` (seeded, no new crate, R10): random limits from 1, `after` edges within and across projects, phases over their bound, facts in random order; every item ends or waits for something pending (SC-008); after every `settle` a phase that is not over-full by a lowered limit or a needed item holds at most its limit, and IMPLEMENT at most its bound and above the limit only through returns; 12 items without `after` at the default limits all end with IMPLEMENT never above 3 (SC-001); small boards enumerated; a failure prints its seed. A lock-up that FR-009 and FR-019 do not cover is an escalation, not a code fix. Verify: red.
- [ ] T027 [US3] Failing tables in the same module, after T026: return rows of FR-006, bound and overflow, a chain over phases above their bound, bounce count and reset, failure while waiting in IMPLEMENT is no bounce, `wants_session`; evidence per kind: review r1, then red, then green gives no second return, the same head and check time never returns twice, a newer check run does; a new head in REVIEW/SHIP goes to CI; the endings and BLOCKED causes of M2, where an ended worker session blocks and no longer fails the item. Verify: red.
- [ ] T028 [P] [US3] Failing parse tests in `crates/micold-core/src/orchestrator/pr_monitor.rs`: links and start times, latest review per reviewer, `mergeable` with `UNKNOWN` changing nothing, a failure beyond 100 checks, one request for the same number of PRs. Verify: red.
- [ ] T029 [US3] Failing service tests in new `crates/micold-daemon/tests/orchestrator/board_sessions.rs` with a fake directory, both dialects for migration 0027: parked is neither exited, gone nor stuck and frees the machine slot (FR-031); no room shows the machine wait; two overlapping `advance` runs restart the session once; a stale claim counts a failure; after three failures one new session is made, also after a crash between its creation and the store; it reads the unread `returned` event and an unread answer, an open question asked before is answered to it, and an answer stored for the old session during the change arrives. Verify: red.
- [ ] T030 [US3] Failing report tests in `crates/micold-daemon/tests/orchestrator/pr_monitors.rs`: push, then report before the next poll is accepted; nothing new is refused `checks_still_failed` naming the checks; after requested changes the old head's green moves nothing before the new read; an unreadable GitHub accepts, waits in IMPLEMENT and judges at the next read without a bounce; `returned` holds each failing PR, its head, the failing checks with their links, and the user's note or a link to the review (FR-033); it replaces the worker's `ci_failed` and `review_changes`, the coordinator's copies and units without a task stay. Verify: red.
- [ ] T031 [US3] Failing service tests in `crates/micold-daemon/tests/orchestrator/board.rs`: `report_plan_invalid` by the worker and the coordinator, with `wrong_phase`; `set_task_after` on a started item and `task_finished`; the bounce question stored once, escalated, `answer_question` refused `user_only`, the user's answer resets the count; `item_blocked` once per cause for worker failed, worker stopped, workspace lost, PR closed and a dependency that ended, and the mark cleared when the cause is gone; `RemoveTaskDependency` with `not_blocked` and `not_found`; new requests and row fields in `crates/micold-core/tests/client_api_schema.rs`. Verify: red.
- [ ] T032 [US3] Failing client tests: M2 marks, bounce `n/max`, causes in `en` and `pl`, "Remove dependency" for a BLOCKED item only and `forbidden` for a viewer, in `apps/client/tests/coordinators/board.test.tsx` and `crates/micold-daemon/tests/orchestrator/ws_viewer.rs`; the M2 marks on the seeded board of `apps/client/e2e/{pseudo,rtl,screenshots}.spec.ts`; Playwright `apps/client/e2e/stack/coordinator-ci-loop.spec.ts` for US3 scenarios 1 to 9 and US4 scenario 14. Verify: red.

### Implementation

- [ ] T033 [US3] Returns, bound, chain, evidence, bounces, `wants_session` and the M2 causes in `crates/micold-core/src/orchestrator/board.rs`. Verify: T026 and T027 green.
- [ ] T034 [US3] Migration `0027_kanban_returns.sql` in `crates/micold-daemon/migrations/{sqlite,postgres}/` (`parked_at`, `resume_started_at`, `resume_failures`, `bounces`, `failure_log`, `return_evidence`, `machine_wait`, the PR columns); the query additions in `crates/micold-core/src/orchestrator/pr_monitor.rs`; storing them in `crates/micold-daemon/src/orchestrator/{pr_watch.rs,db/pr_monitors.rs}`; check links, reviews and mergeability in `crates/micold-e2e/src/fake_github.rs`. Verify: T028 and the migration cases of T029 green.
- [ ] T035 [US3] New `crates/micold-daemon/src/orchestrator/board_sessions.rs` (park, resume, replace) with `stop_session` in `directory.rs`, the update that moves a unit and its messages to a new session in `db/{units,messages}.rs`, and the parked check in `settle_exited`, `gone_sessions`, `apply_room` and the place T024 found. Verify: T029 green.
- [ ] T036 [US3] Reports on a fresh read, `returned` and `item_blocked` in `crates/micold-daemon/src/orchestrator/{pr_watch.rs,messages.rs,board.rs}`; `report_plan_invalid`, `set_task_after` on a started item, `user_only` and the bounce question in `crates/micold-core/src/mcp/{tools.rs,errors.rs}` and `crates/micold-daemon/src/mcp/tools.rs`. Verify: T030 green, and T031 without its `RemoveTaskDependency` and schema cases.
- [ ] T037 [US3] `RemoveTaskDependency` and the M2 fields of `TaskRow` and `PrRow` in `crates/micold-core/src/client_api/{messages.rs,classify.rs}`, `crates/micold-daemon/src/orchestrator/{ws.rs,feed.rs}` and the generated types; marks and the action in `apps/client/src/features/coordinators/{BoardItem.tsx,board.ts}` with i18n keys. Verify: the `RemoveTaskDependency` cases of T031, the unit tests and matrix specs of T032 green; `mise run api-types -- --check`.
- [ ] T038 [US3] The stand-in CLI `apps/client/e2e/stack/fake-cli/claude`: started with `--resume`, it answers the first message pointer by reading its inbox, acknowledging it and replying with the failing checks or the answer. Every other prompt works as before. Verify: `coordinator-ci-loop.spec.ts` of T032 green in three engines; the other stack specs stay green.
- [ ] T039 [P] [US3] User guide `docs/user-guide/{coordinators,agent-tools,web-client}.md` (returns, bounces, BLOCKED causes, parked workers) and `.claude/skills/coordinator/SKILL.md` (blocked items, `report_plan_invalid`). Verify: links resolve; `scripts/check-user-guide-updated.sh`.
- [ ] T040 [US3] Run T025 green, with K1 still green. Verify: `scripts/e2e-kind-board.sh` passes K1 and K2, with the times of SC-003 and SC-005 in its log.

**Checkpoint**: red checks need no person until the third time.

## Phase 3: M3, the approval gate (US4)

### Tests first

- [ ] T041 [US4] Write failing K3 in `apps/client/e2e/kind/board.spec.ts` with its row and check call as in T025: four green items; approve merges once at the approved head with no session started; requested changes reach the worker; reject closes the PR; the fourth, approved while its dependency is open, gets a new commit and goes back to CI unmerged; the orchestrator pod is deleted between an approval and its merge and there is one merge, within the 60 s of a stale claim plus one poll. Verify: red at the missing decision action.
- [ ] T042 [US4] Failing tables in the test module of `crates/micold-core/src/orchestrator/board.rs`: decision rows of FR-006, no move, ending or void while `merging_at` is set and the held fact applied afterwards, void on a new head and on every move out, the merge conditions (dependency, BLOCKED, pending, none, failed), "without approval" against results on void decisions, a refused merge returns once per approval, the reminder once per stay; the generated boards of T026 extended with approvals, merges and items sent back to TODO (rest of SC-008). Verify: red.
- [ ] T043 [US4] Failing service tests in new `crates/micold-daemon/tests/orchestrator/merge_gate.rs` with a fake `GhRunner` that can pause a request: other heads refused, two users at once and `already_decided` naming who and what, a check that fails between `merging_at` and the request, a restart at every step (before the request, after it, before the result is stored), two overlapping runs send one request, a stale claim repeats all conditions, the paused request resumes after 20 s and is not sent, a taker-over at 60 s sees the PR merged and sends nothing, with GitHub unreadable after the request the item stays held, two repositories with PR 1 merged and PR 2 in conflict (returned, PR 1 not "without approval", PR 1 not merged again), a merge by a person is marked once, permission, protection and draft refusals keep the approval, `RetryMerge`, squash, merge commit or rebase as allowed, reject to TODO starts attempt 2 on `task-<part>-2` with plan and note, one audit entry per decision and merge (FR-048), `review_waiting`, `item_decided` and `merged_without_approval` sent once each, migration 0028 on both dialects (SC-004). Verify: red.
- [ ] T044 [US4] Failing contract and access tests: viewer `forbidden` for `DecideTask` and `RetryMerge` in `crates/micold-daemon/tests/orchestrator/ws_viewer.rs`, the new requests and row fields in `crates/micold-core/tests/client_api_schema.rs`, and neither exists as a tool or link message in the enumeration test of `crates/micold-daemon/tests/orchestrator/messages.rs`. Verify: red.
- [ ] T045 [US4] Failing client tests: `DecisionDialog` (heads shown are the heads sent, a note required for all but approve and at most 16 KiB, refusals in words), time in review, the held item shows why while GitHub is unreadable, overdue item under "Needs you", merge states, in new `apps/client/tests/coordinators/decisionDialog.test.tsx`; the dialog in `apps/client/e2e/{pseudo,rtl,screenshots}.spec.ts` and the axe pass; Playwright `apps/client/e2e/stack/coordinator-approval.spec.ts` for US4 scenarios 1 to 13. Verify: red.

### Implementation

- [ ] T046 [US4] Decision rows, hold, merge conditions and approval results in `crates/micold-core/src/orchestrator/board.rs`. Verify: T042 green.
- [ ] T047 [US4] Migration `0028_kanban_decisions.sql` in `crates/micold-daemon/migrations/{sqlite,postgres}/` and decisions, claim and results in `crates/micold-daemon/src/orchestrator/db/board.rs`. Verify: the migration cases of T043 green.
- [ ] T048 [US4] New `crates/micold-daemon/src/orchestrator/merge_gate.rs`, merge and close in `github_writes.rs`, `attempt` in `start_flow.rs`, audit entries, the events of M3; merge, close and refusals in `crates/micold-e2e/src/fake_github.rs`. Verify: T043 green.
- [ ] T049 [US4] `DecideTask`, `RetryMerge` and the M3 row fields in `crates/micold-core/src/client_api/{messages.rs,classify.rs}`, `crates/micold-daemon/src/orchestrator/{ws.rs,feed.rs}` and the generated types and mock in `packages/protocol/src/`. Verify: T044 green; `mise run api-types -- --check`.
- [ ] T050 [US4] `apps/client/src/features/coordinators/DecisionDialog.tsx`, actions and states in `BoardItem.tsx`, the overdue item in "Needs you", and i18n keys. Verify: T045 green in three engines.
- [ ] T051 [P] [US4] User guide `docs/user-guide/{coordinators,agent-tools,web-client}.md` (the gate, the token rights for merge and close, what "merged without approval" means) and `.claude/skills/coordinator/SKILL.md`, which no longer tells a worker to merge its own PR. Verify: links resolve; `grep -n merge .claude/skills/coordinator/SKILL.md` shows no self-merge.
- [ ] T052 [US4] Run T041 green, with K1 and K2 still green. Verify: `scripts/e2e-kind-board.sh` passes K1 to K3 within 25 minutes.

**Checkpoint**: nothing merges without an approval, and approved work merges by itself.

The visual pass of quickstart section B changes no code, so the close unit does it.

## Dependencies & Execution Order

- M1 → M2 → M3. M2 also needs PR #2812 on main (T024).
- In M1: T001 → T002; T003 to T010 before their code; T011 and T012 → T013 → T014 → T015 → T016 → T017 → T018 → T019 → T020;
  T021 after T015; T023 last.
- In M2: T024 first; T025 to T032 before their code; T033 → T034 → T035 → T036 → T037; T038 before the stack spec of T032
  can pass; T040 last.
- In M3: T041 to T045 before their code; T046 → T047 → T048 → T049 → T050; T052 last.
- Story order inside M1: US1 carries US2, US5 and US6, which are independent of each other after T017.

**Parallel**: T003, T004, T005 and T009 touch other files; T012 can run beside T011; T022, T039 and T051 beside the last code task.

## Implementation Strategy

M1 is the MVP: limits, refusals by name and the board are useful with today's merge. Each task fits in a day and ends in
a commit, and the ledger holds the state between units, so no session has to carry a milestone (plan.md, Complexity
Tracking). Q1 to Q7 of the spec are open to jaro: check for his answers before T003, T024 and T041, the first
tasks that build on them.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Phases, limits and the board 🎯 MVP

- **Tasks**: T001–T023
- **Deliverable**: a coordinator's work is a board with `n/limit` per phase, a start into a full phase is refused by name, and the plan is a comment on the issue
- **Satisfies**: US1, US2, US5, US6; FR-001 to FR-008, FR-010 to FR-013, FR-015, FR-016, FR-019 to FR-024, FR-050 to FR-055; FR-017 (start), FR-018 (green, no checks), FR-036 (question, project, dependency in TODO), FR-060, FR-061; SC-002, SC-006, SC-010
- **Verify**: `scripts/e2e-kind-board.sh` (row K1); quickstart section A, row M1
- **Depends on**: —
- **Tier**: full

### M2 — The CI loop

- **Tasks**: T024–T040
- **Deliverable**: failed checks bring an item back to its parked worker with the failing checks named, and the third time the user gets one question
- **Satisfies**: US3, US4 scenario 14; FR-009, FR-014, FR-017 (started items), FR-018 (rest), FR-030 to FR-036, the return rows of FR-006; FR-060, FR-061; SC-001, SC-003, SC-005, SC-008
- **Verify**: `scripts/e2e-kind-board.sh` (rows K1, K2); quickstart section A, row M2
- **Depends on**: M1; PR #2812 merged
- **Tier**: full

### M3 — The approval gate

- **Tasks**: T041–T052
- **Deliverable**: the user approves, sends back or rejects an item on the board, and the runtime merges exactly the approved commits once
- **Satisfies**: US4; FR-040 to FR-048, FR-017 (merge), the decision rows of FR-006; FR-060, FR-061; SC-004, SC-007, SC-008 (with decisions), SC-009
- **Verify**: `scripts/e2e-kind-board.sh` (rows K1 to K3); quickstart section A, row M3
- **Depends on**: M1, M2
- **Tier**: full
