# Tasks: Choose the model and effort of a coordinator and of its workers

**Input**: `specs/2811-coordinator-model-effort/` (spec.md, plan.md D1-D9, research.md, data-model.md, contracts/, quickstart.md)
**Tests**: mandatory (Constitution I): each test task precedes the code it covers and must fail first.
**Format**: `- [ ] T### [P?] [US?] description with file path`. `[P]` = different files, no dependency on an open task.
Paths: core = `crates/micold-core/src`, daemon = `crates/micold-daemon/src`, client = `apps/client/src`.

## Phase 1: Setup

- [ ] T001 Add migrations `crates/micold-orchestrator/migrations/postgres/0038_coordinator_choices.sql` and `crates/micold-orchestrator/migrations/sqlite/0038_coordinator_choices.sql`: four nullable `TEXT` columns `model`, `effort`, `worker_model`, `worker_effort` on `coordinators` (existing rows read `NULL` = "Default").
- [ ] T002 [P] Raise `PROTOCOL_VERSION` 122 to 123 in `core/protocol/version.rs` with a doc line (`MIN_COMPATIBLE` stays 97); add `CAP_SESSION_PICKS = "session-picks/1"` in `core/work_order.rs` and announce it in `daemon/orchestrator_link/mod.rs`.

## Phase 2: Foundational (blocks every story)

- [ ] T003 Write failing core unit tests in `core/orchestrator/coordinator.rs`: `CoordinatorChoices::parse` refuses a model outside `MODEL_SHORTCUTS`, an effort outside `EFFORT_LEVELS`, a malformed value (`invalid_choice` naming the field; absent or `null` = Default); `resolve_worker_picks` table of data-model *Worker start* (named, explicit `"default"`, absent with and without worker default, per value).
- [ ] T004 Implement `CoordinatorChoices`, `CoordinatorChoicesWire`, `SessionPicks`, `NamedPicks`, `CoordinatorChoices::parse`, `resolve_worker_picks` in `core/orchestrator/coordinator.rs`; add `choices` to `CoordinatorRecord` and `NewCoordinator`.
- [ ] T005 Write failing protocol round-trip tests in `crates/micold-core/tests/protocol_roundtrip.rs` for `CoordinatorSessionStart`, `SessionCreate`, `WorkspaceProvision` (with and without `model`/`effort`) and `SessionSummary.reported_model`, both wires, plus client-api `CreateCoordinator.choices`, `SetCoordinatorChoices`, `CoordinatorRow`/`CoordinatorView.choices`, `Session.reported_model`.
- [ ] T006 Add the trailing `#[serde(default)]` fields in `core/protocol/messages.rs` (`model: ModelChoice`, `effort: EffortChoice` on the three create messages; `SessionSummary.reported_model: Option<String>`) and in `core/client_api/messages.rs` (`CreateCoordinator.choices`, new `SetCoordinatorChoices { coordinator, choices }`, `choices` on `CoordinatorRow`/`CoordinatorView`, `Session.reported_model`); mark `SetCoordinatorChoices` owner/operator-only in `core/client_api/classify.rs` with a failing-first classify table row (viewer refused `forbidden`); regenerate `packages/protocol/src/generated/client-api.ts`, update `packages/protocol/src/api.ts` and `mock/index.ts`.
- [ ] T007 Write failing daemon store tests in `daemon/orchestrator/db/coordinators.rs` (SQLite): four values round-trip, survive reopen, old rows read Default, `set_choices` returns before/after, last write wins. Then implement read/write of the four columns, `CoordinatorStore::set_choices(id, choices) -> ChoicesChange { before, after, name }` in `core/orchestrator/store.rs` (plus in-memory double) and the db layer.
- [ ] T008 [P] Write failing daemon state tests in `daemon/state.rs`/`daemon/server.rs`: `keep_picks` stores model and effort before the spawn; a failure to store is logged and the start goes ahead (FR-003a); a terminal session ignores picks. Implement `DaemonState::keep_picks(session, &ModelChoice, &EffortChoice)` wrapping `keep_model`/`keep_effort`.
- [ ] T009 [P] Create `client/features/transcript/sessionChoices.ts` (move `MODEL_SHORTCUTS`, `EFFORT_LEVELS`, labels out of `SessionChoiceChips.tsx`, which imports them), and write failing Jest tests plus the shared `client/components/SessionChoicePickers.tsx` (model + effort `ChoiceChip` pair with "Default", wrapping row), in `apps/client/tests/coordinators/`.

## Phase 3: User Story 1 - Pick the coordinator's own model and effort at creation (P1) 🎯 MVP

**Goal**: a coordinator created with a model and effort starts its session on them, on every start path.
**Independent test**: create with choices; the fake CLI is launched with `--model`/`--effort`; with none, starts are identical to today (SC-004).

- [ ] T010 [US1] Write failing tests in `daemon/orchestrator/tokens.rs` (create with choices stores them, `coordinator.created` audit detail names non-default choices, refused value writes nothing) and in `daemon/orchestrator/coordinator_runtime.rs` (every start path through `start_in_area`, "Start again", recovery, restore (same path), `coordinator_hooks.rs` dedicated pod start sends the record's choice; no picks sent to a daemon without `session-picks/1`).
- [ ] T011 [US1] Implement: `TokenService` create with choices (`daemon/orchestrator/tokens.rs`, route in `daemon/orchestrator/ws.rs`); `AreaAsk::Start` carries `model`/`effort` from `record.choices` into `ClientMsg::CoordinatorSessionStart` only with `session-picks/1` (`daemon/orchestrator/coordinator_runtime.rs`); the daemon handler in `daemon/server.rs` calls `keep_picks` after `start_coordinator_session` and before `spawn_session_start`.
- [ ] T012 [P] [US1] Write failing Jest tests then extend `client/features/coordinators/NewCoordinatorDialog.tsx`: two `SessionChoicePickers` pairs ("Coordinator", "Workers") preset to Default, create sends `choices`, a refusal shows in the existing failure line; add i18n keys to `client/i18n/en.json` and `pl.json` (no daemon, pod or node word, FR-011: a Jest assertion scans the new keys for those words).
- [ ] T013 [US1] Write the Playwright stack spec `apps/client/e2e/stack/coordinators.spec.ts` case: create with model and effort, fake CLI recorded `--model`/`--effort` (all three engines; dialog at 390 px: scroll width equals client width).

## Phase 4: User Story 2 - Default model and effort for the workers (P1)

**Goal**: a worker started by the coordinator without its own choice runs on the worker default; a named value replaces it for that value only.
**Independent test**: set a worker default, start workers by each path, observe the launch arguments.

- [ ] T014 [US2] Write failing tests in `daemon/orchestrator/coordinator_calls.rs` (fake directory / `StartOps`): `create_worktree` and `start_task` send resolved picks (named wins, explicit `"default"` kept, absent takes worker default); `start_task` reads the default at its start; another coordinator's default never leaks; `structured: false` starts a terminal session and ignores model, effort and the default (FR-004a); `create_session` on an existing unit also applies a named `effort`; no picks to a daemon without `session-picks/1`.
- [ ] T015 [US2] Implement in `daemon/orchestrator/coordinator_calls.rs` (`create_worktree_unit` reads `model`, `effort`, `structured` from the call, resolves with `resolve_worker_picks`; `serve_tool` applies `effort` via `set_effort`), `daemon/orchestrator/start_flow.rs` (`StartOps::start_session` takes `SessionPicks`), `daemon/orchestrator/link_start.rs` and `daemon/orchestrator/directory.rs` (`CreateOptions.picks`, sent only with `session-picks/1` and a structured session via `resolve_new_kind`), and the `SessionCreate`/`WorkspaceProvision` handlers in `daemon/server.rs` (`keep_picks` before the spawn, structured only).
- [ ] T016 [US2] Playwright stack case in `apps/client/e2e/stack/coordinators.spec.ts`: a worker started by the coordinator gets the worker default launch arguments (SC-002).

## Phase 5: User Story 3 - Change the choices of an existing coordinator (P2)

**Goal**: an owner or operator changes the choices later; running sessions are untouched, the next starts use the new values; audited.
**Independent test**: change the worker default; running worker unchanged, next worker uses it; viewer has no edit action.

- [ ] T017 [US3] Write failing tests in `daemon/orchestrator/tokens.rs` (`set_coordinator_choices`: validates, writes, one `coordinator.choices_set` audit entry `before=… after=…` only when changed, none for same values or a refused value, runtime feed notified and the next `CoordinatorView.choices` carries the new values, running sessions untouched, two changes append two audit entries, no MCP tool or link message carries `SetCoordinatorChoices`) and implement `TokenService::set_coordinator_choices` plus the route in `daemon/orchestrator/ws.rs`.
- [ ] T018 [US3] Write failing Jest tests then implement edit mode in `client/features/coordinators/NewCoordinatorDialog.tsx` (opens with current values; sends `setCoordinatorProjects` only when projects changed, `setCoordinatorChoices` only when choices changed) and an edit action in `client/features/coordinators/CoordinatorPage.tsx` shown only when `useMayChange`.
- [ ] T019 [US3] Playwright stack case in `apps/client/e2e/stack/coordinators.spec.ts`: change the worker default; the running worker is not restarted or switched, the next worker starts on the new default (SC-003).

## Phase 6: User Story 4 - See what the coordinator and each worker run on (P2)

**Goal**: the page header and each child row show model and effort, live.
**Independent test**: header shows coordinator and workers' default; each row shows its worker's values; a change updates without reload.

- [ ] T020 [US4] Write failing daemon test then fill `SessionSummary.reported_model` from the structured stream's `session_model()` (source `crates/micold-core/src/structured/transcript/mod.rs` `session_model()`, changed in `daemon/state.rs`); orchestrator maps it onto client `Session.reported_model` in `daemon/orchestrator/ws.rs`.
- [ ] T021 [P] [US4] Write failing `shownChoice(session, stored)` table test, then implement it in `client/features/coordinators/child.ts` (model = `reported_model ?? model ?? stored.model ?? "Default"`; effort = `effort ?? stored.effort ?? "Default"`; non-structured session shows Default).
- [ ] T022 [US4] Write failing Jest tests then show values in `client/features/coordinators/ChildrenPane.tsx` (`ChildLine` joins `child.session` with `snapshot.sessions`) and the header of `client/features/coordinators/CoordinatorPage.tsx` (coordinator's values, workers' default from `CoordinatorView.choices`; live update from a snapshot change; viewer sees values without edit action); wrap at phone width; the new strings are covered by the FR-011 key scan.
- [ ] T023 [US4] Playwright stack case in `apps/client/e2e/stack/coordinators.spec.ts` with 390 px geometry gate: header values and row model/effort line inside the viewport; page shows the values (SC-005).

## Phase 7: Documentation and wrap-up (same PR, Constitution VII)

- [ ] T024 [P] Update `docs/user-guide/coordinators.md` (choosing, changing, what is shown, a daemon older than protocol 123 gets no picks) and `docs/user-guide/agent-tools.md` (a coordinator's `create_worktree`/`create_session` model and effort, the worker default); add any new `docs/SUMMARY.md` entry if a page is new.
- [ ] T025 Run `mise run check`, `cargo fmt --check`, `mise run test-core`, targeted daemon tests and the client Jest suite for `apps/client/tests/coordinators`; confirm existing suites unchanged (SC-004).

## Dependencies

Setup, then Foundational (T003-T009), then US1 and US2 (both need T004, T006-T008), then US3 (T017 needs T007), US4 (T020 needs T006), docs last. T012 follows T006 and T009; T018 follows T012. The Playwright cases (T013, T016, T019, T023) are acceptance checks, not red-first; unit tests drive the code. US3 and US4 may proceed in parallel after US1.

## Parallel examples

- T002, T005, T008, T009 touch different files.
- T012 (client dialog) in parallel with T010-T011 (daemon).
- T021 in parallel with T020.

## Implementation strategy

One PR, one milestone (ledger D1): do the phases in order, tests first within each, commit per phase.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Coordinator and worker model and effort choices 🎯 MVP

- **Tasks**: T001–T025
- **Deliverable**: a user picks, changes and sees the model and effort of a coordinator and of its workers' default, and the sessions start on them.
- **Satisfies**: all acceptance scenarios of US1, US2, US3 and US4; FR-001–FR-011, SC-001–SC-006
- **Verify**: `mise run test-core`, daemon coordinator tests, `apps/client/tests/coordinators` Jest, `apps/client/e2e/stack/coordinators.spec.ts`; quickstart.md §B
- **Depends on**: —
- **Tier**: full
