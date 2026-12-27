# Tasks: Auto-start the next queued task when the board has room

**Input**: [spec.md](spec.md), [plan.md](plan.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/](contracts/)
**Tests**: required (Constitution I): each test task comes before the code it covers and must fail first.

## Phase 1: Foundational — rules in core (blocks everything)

- [ ] T001 [US4] Failing unit tests (names start `auto_start_`) in `crates/micold-core/src/orchestrator/kanban.rs`: defaults (`auto_start` false, `max_waiting_in_plan` 1), resolve of the override, range refusal `InvalidKanban` naming `rules.max_waiting_in_plan` and `1 to 100` (0 and 101)
- [ ] T002 [US4] Add `auto_start` and `max_waiting_in_plan` to `Limits` and `KanbanRulesOverride`, the `1..=100` const and the assignment in `apply` (kanban.rs)
- [ ] T003 [US4] Add both fields to `BoardRules` in `crates/micold-core/src/client_api/messages.rs` and to the `rules` JSON of `list_queue` in `crates/micold-daemon/src/orchestrator/queue.rs`; failing `list_queue` test first (FR-009)

## Phase 2: User Story 1 + 2 — auto-start that respects the rules (P1) 🎯 MVP

- [ ] T004 [US1] [US2] Failing selector unit tests in `crates/micold-core/src/orchestrator/queue.rs`: queue order and ties by enqueue time, `after` unmet, blocked, phase limit, global cap, wait cap 1 and 3, fast path skips the wait cap, held skipped, off by default, several coordinators
- [ ] T005 [US1] [US2] Implement `Candidate`, `AutoStart`, `waiting_in_plan` and `auto_start_pick` beside `capacity_free_for`, reusing `start_check` (queue.rs)
- [ ] T006 [US1] Migration `auto_start_held` (bool, default false) in `crates/micold-daemon/migrations/{sqlite,postgres}/0031_auto_start_held.sql`; `db/queue.rs`: `StoredTask.held`, column list, `set_held`, clear in `set_positions`; failing test that `reorder_task` clears the hold
- [ ] T007 [US1] Failing daemon orchestrator tests in `crates/micold-daemon/tests/orchestrator/board.rs`: auto-start on capacity free, two tasks start in order, off starts nothing and `capacity_free` still sent, no running coordinator, no start without daemon room leaves the task unheld, a settings change is seen on the next tick
- [ ] T008 [US1] Extract `start_claimed` out of `serve_queue` in `crates/micold-daemon/src/orchestrator/coordinator_calls.rs` (behaviour unchanged; `start_task` tests stay green); clear the hold in `admit`
- [ ] T009 [US1] [US2] Add `async fn auto_start_tick` in `crates/micold-daemon/src/orchestrator/coordinator_calls.rs` (loop: read board, `auto_start_pick`, `admit`, `start_claimed`; stop on no pick or failure) and call it from the watcher in `crates/micold-daemon/src/orchestrator/messages.rs` after `capacity_changed` and `board_tick`, only while `slot_free`

## Phase 3: User Story 3 — the coordinator is told (P2)

- [ ] T010 [US3] Failing tests in `crates/micold-daemon/tests/orchestrator/board.rs`: `start_task` clears the hold; one `auto_started` event and inbox notice per started task (key `auto_started:<task>:a<attempt>`); a failed start stores one `auto_start_failed` event, sets the hold and is not retried until `start_task` or reorder
- [ ] T011 [US3] `store_event` `auto_started` after a successful start and `auto_start_failed` plus `set_held` (`crates/micold-daemon/src/orchestrator/db/queue.rs`) on a real start failure in `auto_start_tick` (`crates/micold-daemon/src/orchestrator/coordinator_calls.rs`)

## Phase 4: Surface the rules (backend side of US4)

- [ ] T012 [US4] Regenerate `packages/protocol/{schema,src/generated}` with `mise run api-types`, update `packages/protocol/src/mock/index.ts`, check `mise run api-types -- --check`
- [ ] T013 [US4] Helm: `deploy/helm/micold/templates/orchestrator-config.yaml` (`[kanban.rules]`) and `values.yaml` (`orchestrator.kanban.rules.autoStart`, `maxWaitingInPlan`)
- [ ] T014 [US4] User guide `docs/user-guide/daemon-configuration.md`: both keys, defaults, range, behaviour, the `auto_started` notice (CI user-guide gate)

## Phase 5: User Story 4 — web board settings (P2)

- [ ] T015 [US4] Failing Jest test in `apps/client/tests/settings/projectKanbanGroup.test.tsx`: defaults off and 1, save and reload persist, out-of-range message shows the range
- [ ] T016 [US4] Switch and number field in `apps/client/src/features/settings/ProjectKanbanGroup.tsx` reusing the neighbouring controls; i18n `settings.project.kanban.autoStart`, `settings.project.kanban.maxWaitingInPlan` in `en.json` and `pl.json`
- [ ] T017 [US4] User guide `docs/user-guide/projects.md` (board settings section): the two controls and their range; quickstart §B visual pass

## Dependencies and Strategy

T001 → T002 → T003 → T004 → T005; T006 and T008 before T009; T007 before T008/T009; T010 before T011; T012 after T003. T015 after T012. MVP: Phases 1-4 (backend complete and observable through `list_queue`, config and events). The UI follows in M2, so nothing half-wired reaches main: the rules are settable through config and board file before the web control exists.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Auto-start engine: rules, selector, daemon start, event, config 🎯 MVP

- **Tasks**: T001–T014
- **Deliverable**: With `kanban.rules.auto_start` on (config or board file), the daemon starts the next startable TODO task in queue order when PLAN has room, within limits and the wait cap, and the coordinator gets one `auto_started` notice per task; `list_queue` shows both rules.
- **Satisfies**: US1 scenarios 1–3; US2 scenarios 1–5; US3 scenarios 1–2; US4 scenario 3 (range refusal); FR-001–FR-009, FR-011, FR-012
- **Verify**: `mise run test-core`; `scripts/build-lock.sh cargo test -p micold-daemon --lib queue`; `mise run chart-check`; `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator board`; `mise run api-types -- --check`; quickstart §A and §C
- **Depends on**: —
- **Tier**: full

### M2 — Web board settings for auto-start

- **Tasks**: T015–T017
- **Deliverable**: The project's board settings page in the web UI shows an auto-start switch and a wait-cap field; saved values persist and out-of-range values are refused with the range.
- **Satisfies**: US4 scenarios 1–3; FR-010; SC-005
- **Verify**: `pnpm --filter @micold/client test -- tests/settings/projectKanbanGroup.test.tsx`; quickstart §B
- **Depends on**: M1
- **Tier**: light
