# Tasks: Coordinator in the web client, end to end

**Input**: `specs/2778-coordinator-web/` (spec.md, plan.md, research.md, data-model.md, contracts/, quickstart.md)

**Tests**: mandatory (Constitution I). In every milestone the failing e2e gate and the failing table tests come first; code follows.

**Documentation**: each milestone updates the user guide in the same PR (Constitution VII).

**Format**: `[ID] [P?] [Story] Description with path`. `[P]` = different files, no dependency.

Phases are the order of work; the `## Milestones` section at the end says what ships.

## Phase 1: M1, coordinators in the web client (US1, US2, US7) 🎯 MVP

- [ ] T001 [US1] Write failing Playwright `apps/client/e2e/stack/coordinators.spec.ts` on the local stack with the fake CLI: create with project selection, reload, state to `running`, chat echo (first test opens the chat, research R1), edit selection, remove, viewer read-only, daemon-name scan (FR-050)
- [ ] T002 [P] [US1] Failing table tests for `choose_daemon` (eligible, health, headroom, tie order) in `crates/micold-core/src/orchestrator/placement.rs`
- [ ] T003 [P] [US1] Failing client unit tests for `coordinatorCauseKey` (all `coordinator.pod.*` causes, no daemon text) and the "no setInterval/setTimeout in features/coordinators" guard in `apps/client/tests/coordinators/`
- [ ] T004 [P] [US1] Failing reducer tests for the `Coordinator` entity (`order.ts` LIST, `value.id` key, `applyChanges`) in `packages/protocol/tests/`
- [ ] T005 [US1] Add `placement.rs` `choose_daemon` (pure) and `unit.rs`-independent types in `crates/micold-core/src/orchestrator/placement.rs`
- [ ] T006 [US1] Add `ListCoordinators`, `CoordinatorView`, `Entity::Coordinator`, `EntityRef::Coordinator(String)`, classes in `crates/micold-core/src/client_api/{messages.rs,classify.rs}` and regenerate `packages/protocol/src/generated/`
- [ ] T007 [US1] Serve `ListCoordinators`, snapshot `coordinators`, feed upserts/removes in `crates/micold-daemon/src/orchestrator/{ws.rs,feed.rs}`
- [ ] T008 [US2] Make the daemon optional in `StartCoordinatorSession` and choose it in `crates/micold-daemon/src/orchestrator/coordinator_runtime.rs`; publish the area session row if missing from the snapshot (R1)
- [ ] T009 [P] [US1] `packages/protocol/src/{api.ts,types.ts,order.ts,mock/,real/}`: `listCoordinators`, `applyChanges` for `Coordinator`, mock
- [ ] T010 [US1] Client store and `coordinatorCauseKey.ts` in `apps/client/src/features/coordinators/`
- [ ] T011 [US1] Sidebar "Coordinators" section and `NewCoordinatorDialog` over `CreateCoordinator` in `apps/client/src/features/{coordinators,sidebar}/`
- [ ] T012 [US2] `CoordinatorPage` shell, header actions (edit projects, start again, remove), `ChatPane` over `TranscriptView`, empty Children and "Needs you" regions and tab strip in `apps/client/src/features/coordinators/`
- [ ] T013 [P] [US1] en and pl keys (dotted, plural-aware) and light/dark tokens in `apps/client/src/i18n/{en.json,pl.json}`
- [ ] T014 [US1] User-guide update in `docs/user-guide/{coordinators.md,web-client.md}`
- [ ] T015 [US1] Run T001 green on three engines; quickstart section B visual pass

## Phase 2: M2, the coordinator works in selected projects (US5)

- [ ] T016 [US5] Write failing kind e2e in `crates/micold-e2e/tests/coordinator/tools.rs`: two daemons, workers placed on both, retry on a failing start, unselected project refused (`project_not_assigned`), other coordinator's unit unreachable, no daemon names in results
- [ ] T017 [US5] Write failing Playwright `apps/client/e2e/stack/coordinator-worker.spec.ts` (scripted `create_worktree` and `create_session` in a selected project succeed, unselected refused, no daemon in results) and add the fake CLI `@tool <name> <json>` trigger in `apps/client/e2e/stack/fake-cli/claude`
- [ ] T018 [P] [US5] Failing table tests: project-less parent and `neighbourhood`, redaction of daemon names, `RoleRow`s in `crates/micold-core/src/mcp/{peer.rs,policy.rs,errors.rs}`
- [ ] T019 [P] [US5] Failing store test for migration 0021 on both dialects in `crates/micold-daemon/tests/orchestrator/`
- [ ] T020 [US5] Migration `0021_units_session_reservations.sql` (sqlite and postgres): `units.session_id`, `placement_reservations`; `session_id` on `crates/micold-core/src/orchestrator/unit.rs`
- [ ] T021 [US5] `crates/micold-daemon/src/orchestrator/start_flow.rs`: reserve (120 s), worktree, start, confirm, retry, `no_capacity`; restart deletes reservations
- [ ] T022 [US5] `crates/micold-daemon/src/orchestrator/coordinator_calls.rs` `CoordinatorCall`: authorize by caller session and role, resolve unit, forward the seven tools by project-qualified ref
- [ ] T023 [US5] Project-less parent and `neighbourhood`, `project_not_assigned`, redaction, coordinator role routing in `crates/micold-daemon/src/mcp/{tools.rs,server.rs}`
- [ ] T024 [US5] Route coordinator and worker starts through `start_flow.rs` and `placement.rs` in `crates/micold-daemon/src/orchestrator/{coordinator_runtime.rs,directory.rs}`
- [ ] T025 [US5] User-guide update in `docs/user-guide/{coordinators.md,agent-tools.md}`
- [ ] T026 [US5] Run T016 and T017 green; every new MCP code has an errors row

## Phase 3: M3, durable messages (US8)

- [ ] T027 [US8] Write failing kind e2e in `crates/micold-e2e/tests/coordinator/messages.rs`: ask, escalate, user answers over the client API, asker gets the answer once across resume and `/clear`, orchestrator restart keeps the question and does not redeliver, second answer `already_answered`, replay and `request_mismatch`
- [ ] T028 [P] [US8] Failing table tests for `child_state` precedence and the unit-transition rule in `crates/micold-core/src/orchestrator/child_state.rs`
- [ ] T029 [P] [US8] Failing table tests for message ids, replay and first-answer-wins on the in-memory store in `crates/micold-core/src/orchestrator/message.rs`
- [ ] T030 [P] [US8] Failing store and ws tests: migration 0022 both dialects, conditional first-answer update, classes `Write` and viewer `forbidden`, link and tool enumerations carry no user-only request (FR-039) in `crates/micold-daemon/tests/orchestrator/`
- [ ] T031 [US8] `crates/micold-core/src/orchestrator/{message.rs,child_state.rs}` pure rules and store trait
- [ ] T032 [US8] Migration `0022_coordinator_messages.sql` (sqlite and postgres): `messages`, `message_state`; Sql store in `crates/micold-daemon/src/orchestrator/db/messages.rs`
- [ ] T033 [US8] Service and pointers in `crates/micold-daemon/src/orchestrator/messages.rs`; unit rules (stored `done` leaves unit `running`; removal closes questions `asker gone` and units `done`)
- [ ] T034 [US8] Tools `ask_coordinator`, `report_done`, `read_inbox`, `answer_question`, `escalate_question`, `close_unit` and cross-daemon delivery (FR-015) in `crates/micold-daemon/src/mcp/tools.rs` and `crates/micold-core/src/mcp/peer.rs`
- [ ] T035 [US8] Client requests `ListQuestions`, `AnswerQuestion`, `DismissQuestion`, `Entity::Question`, `EntityRef::Question(String)`, refusal codes in `crates/micold-core/src/client_api/{messages.rs,classify.rs}`, `crates/micold-daemon/src/orchestrator/{ws.rs,feed.rs}`; regenerate protocol types
- [ ] T036 [US8] User-guide update in `docs/user-guide/agent-tools.md`
- [ ] T037 [US8] Run T027 green on kind

## Phase 4: M4, children and "Needs you" in the web client (US3, US4)

- [ ] T038 [US3] Write failing Playwright `apps/client/e2e/stack/coordinator-children.spec.ts` with scripted tools: two children, state changes within 5 s with no timer, escalate and answer from the page lands in the worker's transcript with the same request id, coordinator-first answer refuses the user
- [ ] T039 [P] [US3] Failing client unit tests: child ordering, `needsYouQuestions`, store from the feed, mock API in `apps/client/tests/coordinators/`
- [ ] T040 [P] [US3] Failing reducer tests for `Child` and `Question` entities, and that a changed `last_activity` does not move a stored row in `packages/protocol/tests/`
- [ ] T041 [US3] `ListChildren`, `ChildRow`, `Entity::Child`, `EntityRef::Child(String)` and serving them in `crates/micold-core/src/client_api/messages.rs`, `crates/micold-daemon/src/orchestrator/{ws.rs,feed.rs}`; regenerate protocol types
- [ ] T042 [US3] Protocol client: `order.ts` per-entity keys (unit, request_id), api methods, mock in `packages/protocol/src/`
- [ ] T043 [US3] `ChildrenPane` (states, order, PR, open transcript, breadcrumb to the coordinator) and `child.ts` in `apps/client/src/features/coordinators/`
- [ ] T044 [US4] `InboxPane` (answer, options, already-answered notice, asker gone, dismiss) in `apps/client/src/features/coordinators/`
- [ ] T045 [US3] Coordinator page tabs on a phone width; session view breadcrumb in `apps/client/src/features/{coordinators,navigation}/`
- [ ] T046 [P] [US3] en and pl keys in `apps/client/src/i18n/{en.json,pl.json}`
- [ ] T047 [US3] User-guide update in `docs/user-guide/{coordinators.md,web-client.md}`
- [ ] T048 [US3] Run T038 green on three engines

## Phase 5: M5, the shell tells the user; polish; journey (US6, US9)

- [ ] T049 [US9] Write failing Playwright `apps/client/e2e/stack/coordinator-journey.spec.ts`: create, goal, child, question, answer, done in under 60 s of user time; two coordinators without cross-talk (US6)
- [ ] T050 [P] [US9] Failing client unit tests for `questionsToNotify` (once per question) and triage grouping in `apps/client/tests/`
- [ ] T051 [US9] Sidebar badge and state, status bar, Overview needs-you group, attention triage in `apps/client/src/features/{sidebar,attention,overview,shell}/`
- [ ] T052 [US9] Notification once per question in `apps/client/src/features/attention/`
- [ ] T053 [P] [US9] Extend `e2e/pseudo.spec.ts`, `rtl.spec.ts`, `screenshots.spec.ts`, axe in both themes for the coordinator pages
- [ ] T054 [P] [US9] Update `.claude/skills/coordinator/SKILL.md` to name the new tools
- [ ] T055 [US9] User-guide update in `docs/user-guide/{coordinators.md,web-client.md,agent-tools.md}`
- [ ] T056 [US9] Run T049 and the matrix specs green; quickstart sections A and B

## Dependencies and order

M1 → M2 → M3 → M4 → M5, each merged before the next. Inside a milestone: gate test and table tests, then core, daemon, protocol, client, docs. `[P]` tasks touch disjoint files.

## Implementation Strategy

MVP is M1: coordinators visible and usable in the web client with no runtime change beyond list and an optional daemon. Each later milestone adds behaviour a user can observe and ends in its e2e gate (FR-050). The design PR stops before any build until jaro reviews it.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot). All belong to issue #2778. Milestones M2 to M4 exceed 10 tasks only because each milestone's tasks include its tests, docs and e2e gate; no acceptance-scenario split exists that leaves each half observable (plan.md Milestones, research R13).

### M1 — Coordinators in the web client 🎯 MVP

- **Tasks**: T001–T015
- **Deliverable**: a user creates a coordinator, sees it in the sidebar, chats with it, edits its projects, starts it again and removes it, with no daemon named anywhere.
- **Satisfies**: US1, US2, US7; FR-001..007, 041..044
- **Verify**: `mise run client-e2e-stack` runs `coordinators.spec.ts`; quickstart section B
- **Depends on**: —
- **Tier**: full

### M2 — The coordinator works in selected projects

- **Tasks**: T016–T026
- **Deliverable**: a coordinator creates worktrees and sessions only in its selected projects, placed across daemons with retry, by project-qualified refs.
- **Satisfies**: US5; FR-010..014
- **Verify**: `mise run e2e-kind` coordinator tools suite; `coordinator-worker.spec.ts`
- **Depends on**: M1
- **Tier**: full

### M3 — Durable messages

- **Tasks**: T027–T037
- **Deliverable**: workers ask questions and report done; questions and answers survive resume, `/clear` and orchestrator restart; the first answer wins.
- **Satisfies**: US8; FR-015, FR-025, FR-026, FR-030..039
- **Verify**: `mise run e2e-kind` coordinator messages suite; `mise run test-core`
- **Depends on**: M2
- **Tier**: full

### M4 — Children and "Needs you" in the web client

- **Tasks**: T038–T048
- **Deliverable**: the coordinator page lists children with live state and an inbox where the user answers questions that reach the worker.
- **Satisfies**: US3, US4; FR-020..024, 032, 044
- **Verify**: `mise run client-e2e-stack` runs `coordinator-children.spec.ts`
- **Depends on**: M3
- **Tier**: full

### M5 — The shell tells the user; polish; journey

- **Tasks**: T049–T056
- **Deliverable**: badge, status bar, Overview group and one notification per question; several coordinators without cross-talk; the full journey passes in under 60 s of user time.
- **Satisfies**: US6, US9; FR-003 (badge), 040, 050, 051; SC-001..008
- **Verify**: `mise run client-e2e-stack` runs `coordinator-journey.spec.ts` and the matrix specs
- **Depends on**: M4
- **Tier**: full
