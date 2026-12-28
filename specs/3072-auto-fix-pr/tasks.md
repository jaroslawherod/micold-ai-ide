# Tasks: Workers fix failed checks and merge conflicts automatically

**Input**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/](contracts/), [quickstart.md](quickstart.md)

**Tests**: mandatory (Constitution I). Write each test first and see it fail for the right reason. Test ids T1..T7 are those of plan.md, *Test strategy*.

**Format**: `[ID] [P?] [Story] Description`. `[P]`: other files, no dependency on an unfinished task.

Paths: `core` = `crates/micold-core/src`, `orch` = `crates/micold-orchestrator/src`, `daemon` = `crates/micold-daemon/src`, `client` = `apps/client/src/features/coordination`.

## Phase 1: Setup

- [x] T001 Create migration `0042_auto_fix.sql` in `crates/micold-orchestrator/migrations/{postgres,sqlite}/` (next free number if taken) with `queue_tasks.trouble TEXT` and `pr_monitors.base TEXT`; T014 adds the other two columns to the same files

## Phase 2: Foundational (the trouble record and base branch)

- [x] T002 [P] Test in `core/coordination/pr_monitor.rs`: the read query asks `baseRefName` and the facts carry `base` and `conflict_unknown`; in `crates/micold-orchestrator/tests/orchestrator/pr_monitors.rs` `base` is stored and loaded, null before the first read ("its base branch")
- [x] T003 Add `baseRefName` to `read_query`, `PrFacts.{checks, conflict_unknown, base}` and `PrDetails.base` in `core/coordination/pr_monitor.rs` (R12, data-model *Changed core types*); store and load `base` in `orch/coordination/pr_monitors_store.rs`

## Phase 3: User Story 1 - trouble is fixed without anyone asking (P1, MVP)

**Goal**: with the value ON (the only value so far) every failed check and conflict reaches the worker. **Independent test**: spec.md US1.

- [x] T004 [US1] T6 M1 in a new `crates/micold-orchestrator/tests/hold_and_first/auto_fix_e2e.rs` (a module of the target `hold_and_first`, whose rig has the real orchestrator, linked daemon and scripted GitHub; a variable of the whole process names that GitHub, so it cannot be in the `orchestrator` target): with nothing touched a conflict returns the task and the worker reads the method; a re-report is refused. Written first in this phase and seen red; green at the checkpoint
- [x] T005 [US1] T1 tests in `core/coordination/board/returns.rs` and a new `core/coordination/board/trouble.rs`: a conflict that cleared and comes back on the same commit is new (FR-011), "behind" evidence stays behind (R3), `conflict_unknown` keeps the answer, a conflict in IMPLEMENT is told once and its quiet cases (R4), a task back in PLAN told on entering IMPLEMENT, `StillConflicts` (R5), a failed check in IMPLEMENT is not told, stored `returned`/`told` survive a check rerun, and a replay of the same facts tells nothing twice
- [x] T006 [US1] Create `core/coordination/board/trouble.rs` (`PrTrouble`, `Trouble`, `TroubleRecord`, `Given`, `ToldConflict`, *What is trouble now*) and extend `core/coordination/board.rs`: `PrEvidence.behind`, `Facts.trouble`, `Observation.{record, tell_conflict, forget}`, `Judged::StillConflicts`, `observe`, `judge`, `forget` (research.md R3-R5)
- [x] T007 [US1] T2 tests in a new `crates/micold-orchestrator/tests/orchestrator/auto_fix.rs` (add `mod auto_fix;` to `main.rs`; SQLite and PostgreSQL as the store suite): one `returned` per trouble, also after a boot; conflict told in IMPLEMENT without a move; `conflict_not_resolved` and both kinds at once; message rests on the stored `returned`/`told` when the check is rerunning; a stop between commit and telling rebuilds the full body
- [x] T008 [US1] Load, store and evidence of the trouble record in `orch/coordination/board_store.rs` (`facts_in`, `step`, `change_beside`, `advance` counts a changed record; `conflict` `returned` event in IMPLEMENT with key `returned:<task>:conflict:<n>`)
- [x] T009 [US1] In `orch/coordination/board.rs` and `orch/coordination/messages.rs`: `returned_body` for conflicts, both kinds, `prs[].base` and the method for a conflict; refusal `conflict_not_resolved` in `report_pr`, `report_answer`, `tell_resumed`, and `conflict_not_resolved` on the later read (contracts/agent-tools-and-events.md)

**Checkpoint**: US1 works; `scripts/dev/build-lock.sh cargo test -p micold-core coordination::board` and `-p micold-orchestrator --test orchestrator auto_fix` pass.

## Phase 4: User Story 3 - the two values (P1)

**Goal**: both values exist, are set only by the user and persist. **Independent test**: spec.md US3 scenarios 1, 4, 5, 6.

- [x] T010 [US3] T6 e2e in `crates/micold-orchestrator/tests/hold_and_first/auto_fix_e2e.rs`: a user sets both values over the socket, a coordinator reads them, both survive a restart of orchestrator and daemon. Written first in this phase and seen red; green at the checkpoint
- [x] T011 [US3] T3 tests in `crates/micold-orchestrator/tests/orchestrator/auto_fix.rs` and `tests/orchestrator/ws_board_contract.rs`: migration default ON, owner and operator set, viewer `forbidden`, `not_found`/`reserved_name`/`task_finished`, unchanged value or refusal writes no audit entry, `coordinator.auto_fix_set` and `task.auto_fix_set` with before and after, both survive a restart, rejection to TODO keeps the override
- [x] T012 [US3] T4 tests in the same `auto_fix.rs`: no coordinator or worker tool schema has an argument for either value; `list_queue` and every answer with a task show `auto_fix {in_force, override}`
- [x] T013 [US3] `AutoFix` (`Default | On | Off`) with `in_force(coordinator)` and its unit test first, in `core/coordination/board/trouble.rs`
- [x] T014 [US3] Add `coordinators.auto_fix BIGINT NOT NULL DEFAULT 1` and `queue_tasks.auto_fix TEXT` to migration `0042_auto_fix.sql`, both dialects (T011 covers the default)
- [x] T015 [US3] `set_coordinator_auto_fix`, `set_task_auto_fix`, `auto_fix` on `CoordinatorRow`/`CoordinatorView`/`TaskRow` and roles in `core/platform/client_api/{messages,classify}.rs`; `mise run api-types`; the two methods and row fields in `packages/protocol/src/{api.ts,real/RealOrchestratorApi.ts,mock/index.ts,mock/fixture.ts}` with their tests in `packages/protocol/tests`
- [x] T016 [US3] New `orch/coordination/auto_fix.rs`: both setters (compare, store, audit, run the board, wake the feed); `coordinators_store.rs` and `queue_store.rs` carry the columns; `list_queue` and task answers carry `auto_fix {in_force, override}`; wire in `orch/platform/ws.rs`

**Checkpoint**: the values work without the client.

## Phase 5: User Story 2 - the user decides first (P1)

**Goal**: with OFF a task is held, asked about and answered. **Independent test**: spec.md US2 scenarios 1-3, 7-9 and US3 scenario 2.

- [ ] T017 [US2] T6 e2e in `crates/micold-orchestrator/tests/hold_and_first/auto_fix_e2e.rs`: with OFF a failed check asks, **Go on** returns the task within one minute of the answer. Written first in this phase and seen red; green at the checkpoint
- [x] T018 [US2] T1 tests in `core/coordination/board/trouble.rs`: OFF holds with `Asked` (`Unasked` while the user has the task on hold), block `GoAhead`, no pending move, slot unchanged, `behind` skipped while held, **Go on** returns `uncounted` for the heads of the answer (FR-020), **Leave it** keeps the hold, failed checks and conflict in one question, two pull requests, requested changes still return with `cleared` false, review clock stands, a task back in PLAN with OFF is judged at its next report, the `bounce_limit` question stays when OFF is set
- [ ] T019 [US2] T2/T3 tests in `crates/micold-orchestrator/tests/orchestrator/auto_fix.rs`: question stored once and escalated, survives a stopped worker session, a held unit is not `stuck`, `item_blocked` once per hold, `answer_question` takes only `Go on`/`Leave it`, two answers at once, `already_answered`, `answer_question`/`escalate_question` by an agent are `user_only`, approval refused `waits_for_go_ahead`, an earlier approval is kept while held and void on return or a new commit, a held task is not merged, `rule` and `go_ahead` in messages and the held `next` text, `prs[].cleared` false with its "do not fix" `next`, the question is in the counts and notifications (FR-014)
- [x] T020 [US2] Add `TroubleHold`, `Facts.auto_fix`, `Observation.{ask, uncounted}`, `Item.uncounted`, `BlockCause::GoAhead` and the OFF rows of *Transitions* in `core/coordination/board/trouble.rs` and `board.rs` (`returning`, `blocks`, `absorb`, `apply_to`); `ReviewClock::tick` stands on `GoAhead` in `core/coordination/board/decision.rs`
- [x] T021 [US2] `TaskRow.go_ahead` and `QuestionRow.go_ahead` in `core/platform/client_api/messages.rs`; `mise run api-types`; so the client still type-checks, add the `BLOCK_KEY` entry in `client/board.ts`, its string in every locale file, and the new fields in `packages/protocol/src/mock/`
- [ ] T022 [US2] Question in the board transaction: `orch/coordination/{board_store,decisions_store,messages,unit_supervision}.rs` store `go_ahead` (request id `go_ahead:<task>:<n>`), skip it in `close_questions`, park a held unit, refuse an approval with `WaitsForGoAhead`, send `item_blocked` with `cause: "go_ahead"`
- [ ] T023 [US2] New `orch/coordination/operations/answer_go_ahead.rs` with the `task.go_ahead` audit entry, dispatch and `user_only` text in `answer_question.rs`, user name from the socket in `orch/platform/ws.rs` (R7)
- [ ] T024 [US2] `rule`, `go_ahead`, `prs[].cleared` (with its `next` text) in `returned`, `resumed` and the `report_pr` answer and held `next` in `orch/coordination/{board,messages}.rs`

**Checkpoint**: US2 works without the client.

## Phase 6: User Story 5 - changes apply to work in progress (P2)

**Goal**: a changed value, trouble that changes or clears, and user actions on a held task behave as spec.md says. **Independent test**: spec.md US5 scenarios 1, 2 and US2 scenarios 4-6.

- [ ] T025 [US5] T6 e2e in `crates/micold-orchestrator/tests/hold_and_first/auto_fix_e2e.rs`: switching to ON returns a held task and closes its question. Written first in this phase and seen red; green at the checkpoint
- [ ] T026 [US5] T1 tests in `core/coordination/board/trouble.rs`: every remaining row of *Transitions* (sticky on pending and unreadable, same or less, has more, one new commit after **Go on**, merging, cleared and back), ON while held returns (FR-028), OFF after a return keeps that fix (FR-029), a property test over random fact sequences: OFF, no **Go on**, no change request, no new commit, no return
- [ ] T027 [US5] Implement those rows in `core/coordination/board/trouble.rs` and `board.rs`
- [ ] T028 [US5] T2/T3 tests in `orch` `tests/orchestrator/auto_fix.rs`: question replaced and closed in the transaction, `go_ahead_ended` once with each `outcome` and complete after a boot, switch to ON while the check reruns names the check and takes effect at once (SC-005), return/fix/accepted report/hold/resume names no old check, `cleared` true with ON and after **Go on**, the audit detail of an answer, an answer against a clearing read
- [ ] T029 [US5] Close and replace the question and collect `go_ahead_ended` (key `go_ahead_ended:<task>:<since>`, via `loaded.told`) in `orch/coordination/{board_store,messages}.rs`; fix `operations/answer_go_ahead.rs` if T028 is red there

**Checkpoint**: all rule and store tests of the feature pass.

## Phase 7: User Story 4 - the worker knows the rule (P2)

**Goal**: instructions state the rule in force at every start and resume. **Independent test**: spec.md US4.

- [ ] T030 [US4] T6 e2e in `crates/micold-orchestrator/tests/hold_and_first/auto_fix_e2e.rs`: a task set OFF before its first start starts its worker with the OFF instructions; after a change the resumed worker has the new ones. Written first in this phase and seen red; green at the checkpoint
- [ ] T031 [P] [US4] T5 tests in `crates/micold-core/tests/role_prompt_contract.rs` (ON, OFF, no value) and `crates/micold-daemon/tests/mcp_binding_spawn.rs` (launch arguments of start, resume, respawn; an order with only the value; an older order; git environment of such a session)
- [ ] T032 [P] [US4] T5 tests in `crates/micold-orchestrator/tests/orchestrator/auto_fix.rs`: `for_task` on both start paths puts the value in the first order before a unit exists; a changed value re-sends the order with `Hold::Change`
- [ ] T033 [US4] `{{fix_rule}}` and `RoleFacts.auto_fix` in `core/coordination/role_prompt.rs`; section *Failed checks and merge conflicts* in `crates/micold-core/prompts/worker.md` with no other "Fix it" left; `prompts/coordinator.md` and `.claude/skills/coordinator/SKILL.md` text on the go-ahead question
- [ ] T034 [US4] `auto_fix` on `WorkOrder` and `WorkspaceAccess` in `core/coordination/work_order.rs` (contracts/daemon-order.md)
- [ ] T035 [US4] Orchestrator fills it: `orch/fleet/directory.rs` (`for_task`, `hold_location` counts the field), `orch/coordination/worker_pods.rs`, `orch/coordination/operations/create_worktree.rs`, and re-send after a change in `orch/coordination/auto_fix.rs`
- [ ] T036 [US4] Daemon: new `daemon/coordination/held_fix_rule.rs`, `daemon/coordination/work_orders.rs` (empty test counts the field), `daemon/platform/state.rs` (`role_prompt_launch_for`, `WorkspaceHold`, `end_task`)

**Checkpoint**: US4 works.

## Phase 8: Client and documentation (US2, US3)

**Goal**: set both values and answer in the web client. **Independent test**: spec.md US3 scenarios 3, 6 and SC-003, SC-004.

- [ ] T037 [US3] `ui-design` skill result and a mockup of the header row (wide, phone with and without a waiting question) and of the override on a card, attached as screenshots for the pull request
- [ ] T038 [US3] T7 unit tests in `apps/client/tests/features/coordination/`: switch, `ChoiceGroup` `disabled`, override card control, `GoAheadBody`, blocked line in both forms, viewer, failed save returns to the stored value, late answer
- [ ] T039 [US2] T6 specs first: `apps/client/e2e/coordinator-auto-fix.spec.ts` against the mock (keyboard, touch, viewer; one press for **Go on**, at most three to change a value, SC-003, SC-004; the mock's `go_ahead` question and answer in `packages/protocol/src/mock/`), and a scenario against the real orchestrator and daemon tagged `real orchestrator`, started by a new test in `crates/micold-orchestrator/tests/orchestrator/` as `worker_tuning_e2e.rs` does, matched by `apps/client/playwright.real.config.ts`; each Rust test selects its own spec; add the new test to the `client-e2e-real` task in `mise.toml` and its row in `docs/development/client.md`
- [ ] T040 [US3] `client/AutoFixSwitch.tsx` and `client/desk/DeskHeader.tsx` (row stays when `CoordinatorModels` is hidden); `client/TaskAutoFix.tsx`, `client/BoardItem.tsx`, `apps/client/src/ui/ChoiceGroup.tsx` `disabled`; strings `coordinator.autoFix.*`, `board.block.goAhead*` in every locale file
- [ ] T041 [US2] `client/GoAheadBody.tsx`, `client/QuestionCard.tsx` (Go on, Leave it; no free text), strings `question.goAhead.*` in every locale file
- [ ] T042 [US2] Geometry at 360 px, screenshots before and after, `ui-review` of the diff
- [ ] T043 [P] [US3] User guide `docs/user-guide/coordinators.md` (*Board*, *Needs you*, *In the web client*, *Approval and merge*) and `docs/user-guide/agent-tools.md` (*The coordinator's task queue*, *Pull requests the runtime watches*, *Who answers first*, *Refusal codes*) (FR-031)

**Checkpoint**: the whole feature works in the web client.

## Polish (close unit)

Quickstart.md B by hand is for the close unit; it changes no code.

## Dependencies & Execution Order

Phase 1 and 2 before US1. US1 before US3's values, the values before US2, US2 before US5. US4 after US5. The client last. Within a phase: tests before the code they cover.

## Implementation Strategy

MVP is US1. Each later milestone adds one observable behaviour. All ship in one pull request; a milestone is a set of commits that builds and passes its tests.

## Milestones

One pull request at the end of the feature; a milestone is not merged by itself (ledger D2). The user guide is in M6, the same pull request.

### M1 — ON without gaps 🎯 MVP

- **Tasks**: T001–T009
- **Deliverable**: with nothing set, a conflict returns the task or is told to the worker at work, and a re-report without a fix is refused.
- **Satisfies**: US1; FR-008 to FR-012; SC-001
- **Verify**: `scripts/dev/build-lock.sh cargo test -p micold-core coordination::board`, `… -p micold-core coordination::pr_monitor`, `… -p micold-orchestrator --test orchestrator auto_fix`, `… --test hold_and_first auto_fix`, `… --test orchestrator pr_monitors`
- **Depends on**: —
- **Tier**: full

### M2 — The two values

- **Tasks**: T010–T016
- **Deliverable**: a user sets the value of a coordinator and of a task through the client API, the coordinator reads it, and it survives restarts.
- **Satisfies**: US3 scenarios 1, 4, 5, 6; FR-001 to FR-007, FR-032 (values); SC-006 (values)
- **Verify**: `scripts/dev/build-lock.sh cargo test -p micold-core coordination::board`, `… -p micold-orchestrator --test orchestrator auto_fix`, `… --test hold_and_first auto_fix`, `… --test orchestrator ws_board_contract`, `pnpm --filter @micold/protocol test`, `pnpm --filter @micold/protocol typecheck`, `pnpm --filter @micold/client typecheck`, `mise run api-types -- --check`
- **Depends on**: M1
- **Tier**: full

### M3 — The hold and the answer

- **Tasks**: T017–T024
- **Deliverable**: with a value OFF a failed check asks under Needs you instead of returning, and **Go on** returns the task.
- **Satisfies**: US2 scenarios 1–3, 7–9; US3 scenario 2; FR-013 to FR-017, FR-020, FR-021 (`item_blocked`), FR-026 (messages), FR-032 (answers)
- **Verify**: `scripts/dev/build-lock.sh cargo test -p micold-core coordination::board`, `… -p micold-orchestrator --test orchestrator auto_fix`, `… --test hold_and_first auto_fix`, `pnpm --filter @micold/client typecheck`, `mise run api-types -- --check`
- **Depends on**: M2
- **Tier**: full

### M4 — Changes while work runs

- **Tasks**: T025–T029
- **Deliverable**: switching to ON returns held tasks, and trouble that changes or clears updates or closes the question.
- **Satisfies**: US2 scenarios 4–6; US5 scenarios 1, 2; FR-018, FR-019, FR-021, FR-027 to FR-030; SC-002, SC-005
- **Verify**: `scripts/dev/build-lock.sh cargo test -p micold-core coordination::board`, `… -p micold-orchestrator --test orchestrator auto_fix`, `… --test hold_and_first auto_fix`
- **Depends on**: M3
- **Tier**: full

### M5 — The worker's instructions

- **Tasks**: T030–T036
- **Deliverable**: a worker's instructions state the rule for its value at every start and resume.
- **Satisfies**: US4; US5 scenarios 3, 4; FR-022 to FR-025, FR-026 (instructions)
- **Verify**: `scripts/dev/build-lock.sh cargo test -p micold-core --test main role_prompt_contract`, `… -p micold-daemon --test mcp_binding_spawn`, `… -p micold-orchestrator --test orchestrator auto_fix`, `… --test hold_and_first auto_fix`
- **Depends on**: M4
- **Tier**: full

### M6 — Client and user guide

- **Tasks**: T037–T043
- **Deliverable**: the user sets both values and answers the question in the web client.
- **Satisfies**: US3 scenarios 3, 6; US2 scenarios 1–3 in the UI; FR-003, FR-014, FR-031; SC-003, SC-004
- **Verify**: `mise run client-test`, `mise run client-e2e`, `mise run client-e2e-real`, quickstart.md B
- **Depends on**: M5
- **Tier**: full
