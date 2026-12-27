# Tasks: Default models for coordinators and workers in Settings

**Input**: `specs/2992-default-models-settings/`: [plan.md](plan.md), [spec.md](spec.md),
[research.md](research.md), [data-model.md](data-model.md), [contracts/client-api.md](contracts/client-api.md),
[quickstart.md](quickstart.md)

**Tests**: mandatory, written first and seen to fail (Constitution I).

**Format**: `[ID] [P?] [Story?] Description`. `[P]`: touches files no other open task touches.
Paths are relative to the repository root. `orch/` = `crates/micold-orchestrator/`,
`core/` = `crates/micold-core/src/`, `proto/` = `packages/protocol/`, `client/` = `apps/client/`.

## Phase 1: Setup

- [x] T001 Check PR #2990 (`gh api repos/{owner}/{repo}/pulls/2990 -q .merged`) and that migration number 0039 is still free in `orch/migrations/{postgres,sqlite}/`; note in `specs/2992-default-models-settings/autopilot.yml` which row of plan.md D8 holds and, if 0039 is taken, the next free number used instead

## Phase 2: Foundational (core type, store, request, feed, protocol)

### Tests first

- [x] T002 [P] [U1] Write the shared resolution vector `proto/tests/vectors/default-models.json`, rows `{ name, session: "coordinator"|"worker", defaults, choices, named?, model }` with `model: null` for the CLI's default, one row per level of data-model.md *Model of a start* (named, explicit `"default"`, coordinator's own, Settings default, CLI), effort-only choices and both defaults `"default"` (FR-004, FR-005, FR-006, FR-008, SC-002)
- [x] T003 [U1][U2][U3][U4] In `core/coordination/coordinator.rs` add failing tests, named `default_models_*`, over `default-models.json`: `SessionPicks::or_model` fills only a `Default` model and leaves effort, combined with `WorkerSession::resolve` for worker rows; `structured: false` takes none; a stored text that is no model name reads as `Default` in `DefaultModels` (FR-006)
- [x] T004 [P] [U5][U6][U7] Add failing tests, named `default_models_*`: `set_default_model` is `Access::Write` and a viewer is refused (`core/platform/client_api/classify.rs`); the change is emitted only when the pair differs and `apply` rebuilds it (`core/platform/client_api/diff.rs`); wire vectors for the request, the `default_models` answer, the change and the snapshot field (`crates/micold-core/tests/client_api_vectors.rs`) per contracts/client-api.md (FR-010, FR-012)
- [x] T005 [P] [U9][U10][U11] Add failing store tests in `orch/tests/orchestrator/default_models_store.rs` (declared in `orch/tests/orchestrator/main.rs`, run on SQLite and, as `store_suite.rs` does, PostgreSQL): no row or NULL reads `"default"` for both; each role set on its own; values survive reopening; two tenants apart; `set` returns before and after. Add the upgrade fixture `orch/tests/fixtures/orchestrator/{postgres,sqlite}/v0039.sql` as `store_migrations.rs` expects Name the tests `default_models_*` (FR-001)
- [x] T006 [P] [U12][U13][U14][U15] Add failing service tests in `orch/src/trackers/tokens.rs`: one audit entry `default_model.set` (target `coordinator`|`worker`, detail `before=<v> after=<v>`) per changed value; none when unchanged or refused; a name other than `"default"` or one of `MODEL_SHORTCUTS` is refused `invalid_choice` and nothing is stored; a store that does not take the write is answered `internal` over the socket, and a failed snapshot read keeps the last pair (`orch/src/fleet/directory.rs`) (FR-003, FR-011, FR-012, SC-006)
- [x] T007 [P] [U16][A6][A7][A8] Write `proto/tests/vectors/default-models-frames.json` (set each role, reset to `"default"`, `invalid_choice`, the `default_models` answer, the pushed change, the snapshot field) and failing tests that replay it: `orch/tests/orchestrator/ws_default_models.rs` (declared in `main.rs`; real orchestrator over `/api/ws`, pattern of `ws_board_contract.rs`; also viewer refused `forbidden`, a second socket gets the change), `proto/tests/real/defaultModels.test.ts` (through `RealOrchestratorApi`: request sent; answer, change, snapshot decoded) and `proto/tests/mockContract.test.ts` (the mock) (FR-002, FR-010, FR-012, SC-007)

### Implementation

- [x] T008 [U1][U2][U3][U4] Implement `SessionPicks::or_model(self, default: &ModelChoice) -> SessionPicks` and `DefaultModels { coordinator: ModelChoice, worker: ModelChoice }` in `core/coordination/coordinator.rs`
- [x] T009 [U5][U6][U7] Add `set_default_model { role, model }` (both required; `DefaultModelRole { Coordinator, Worker }`), the `default_models` answer, `DefaultModelsWire { coordinator: Option, worker: Option }`, `Snapshot.default_models: Option<DefaultModelsWire>` and `ChangeKind::DefaultModels` in `core/platform/client_api/{messages,classify,diff}.rs`; add the match arm in `orch/src/coordination/holds.rs`; regenerate with `mise run api-types` (`proto/src/generated/`, never by hand)
- [x] T010 [U9][U10][U11] Add migration `0039_default_models.sql` (`default_models(tenant_id TEXT NOT NULL, role TEXT NOT NULL, model TEXT, PRIMARY KEY (tenant_id, role))`) in `orch/migrations/postgres/` and `orch/migrations/sqlite/`, and `orch/src/coordination/default_models_store.rs` (`SqlDefaultModelsStore`, tenant-bound as `SqlCoordinatorStore`; `read()` in one statement; `set(role, model)` inserts if missing, locks, returns before and after, one transaction); declare it in `orch/src/coordination/mod.rs`
- [x] T011 [U12][U13][U14] Add `default_models` and `set_default_model` to `TokenService` in `orch/src/trackers/tokens.rs` (audit and `coordinator_runtime.changes()` notify only for a changed value) and route the request in `orch/src/platform/ws.rs` (`internal` when the store does not take it) (FR-002, FR-010, FR-011)
- [x] T012 [U15] Read the pair beside `coordinator_views()` in `orch/src/fleet/directory.rs` into `Snapshot.default_models`; a failed read keeps the last one (FR-012, FR-013)
- [x] T013 [U16] Implement in the client package: `Snapshot.defaultModels?`, change kind `default-models`, `setDefaultModel(role, model: string | null): Promise<DefaultModels>` (`null` sent as `"default"`) in `proto/src/{types,wire,order,api}.ts`, `proto/src/real/RealOrchestratorApi.ts` and `proto/src/mock/index.ts` (mock keeps the pair, refuses as the contract says, pushes the change)

**Checkpoint**: the pair can be set, stored and seen; no start uses it yet.

## Phase 3: User Stories 1-3 (P1) MVP: choose the defaults, change them at runtime, closer choice wins

The three stories share the start paths, so all their tests are written before that code.

**Independent tests**: US1: two different defaults picked in Settings; a new coordinator with no choice
runs on the first, its worker on the second. US2: change the worker default with a worker running; it keeps
its model, the next one takes the new one. US3: a coordinator with its own model and worker default runs both
on its own choices.

### Tests first

- [x] T014 [US1] [A1][A2][A3][A5] Extend `orch/tests/orchestrator/ws_default_models.rs`, real orchestrator and daemon over real sockets with the stand-in CLI recording its arguments: set both over `/api/ws`; the coordinator launches with `--model opus`, its worker with `--model haiku`; both `"default"` launches without `--model`; values are there after an orchestrator restart (FR-001, FR-004, FR-005, FR-008, SC-001, SC-005)
- [x] T015 [US2] [A9][A10][A11][A12] Add to `orch/tests/orchestrator/ws_default_models.rs`: after a change no running session is relaunched and the next worker takes the new value; a queued task takes the default in force when started; back to `"default"` launches without `--model`; fix in `orch/src/coordination/` what fails (FR-007, SC-003)
- [x] T016 [US3] [A13][A14][A15][A16] Add to `orch/tests/orchestrator/ws_default_models.rs`: the coordinator's own model and worker default win over Settings; a named `model` wins; an explicit `"default"` launches without `--model`; an effort-only choice keeps its effort on the default model; run the existing start suites unchanged (FR-004, FR-005, FR-006, FR-008, SC-002, SC-004)
- [x] T017 [P] [US1] [U17] Failing fake-based tests in `orch/src/coordination/{coordinator_runtime,coordinator_hooks}.rs`: a coordinator's start takes the coordinator default on first start, "Start again", recovery and restore; a default changed between the request and the pod coming up gives the later value; a resumed or `occupied` session is untouched; a failed read still starts (FR-004, FR-007, FR-009)
- [x] T018 [P] [US1] [U18][U19][U20][U21] Failing tests for each row of plan.md D5 in `orch/src/coordination/{coordinator_calls,worker_pods,board_sessions,queue}.rs` (existing test modules or files under `orch/tests/orchestrator/`): `create_worktree` on a shared machine and on its own pod, `start_task` and auto-start on both; a pod's start keeps its picks over a later change; replacement with a known session (its picks, also when its model is the CLI's default) and unknown (coordinator's worker model, else Settings default, effort `Default`); a session taking no model takes none; a failed read logs and starts (FR-005, FR-007, FR-009, SC-001)
- [x] T019 [US2] [U19] Add a test in `orch/src/coordination/worker_pods.rs` (or `orch/tests/orchestrator/worker_pods.rs`) that a resumed worker session keeps its model after a changed default (FR-007)
- [x] T020 [P] [US1] [U22][U23][U24] Failing Jest tests in `client/tests/features/platform/settings/defaultModels.test.tsx`: section `coordinators` after `projects`, two chips offering `modelValues` (`"default"`, `sonnet`, `opus`, `haiku`) plus a stored unlisted name; a pick sends one role; chips disabled while it runs and until the pair was read; refused or unsent pick keeps the value and shows the error banner; a change from the feed updates the chips; a viewer sees none (FR-002, FR-003, FR-012)
- [x] T021 [A4][A10][A17][A18][A19][A20] Write, and see failing, `client/e2e/default-models.spec.ts` (three engines; 390 px, keyboard, RTL): pick both in Settings, create and start a coordinator, see its session on that model; change the default: the running one keeps its own, the dialog names the new one; with #2990 merged also use the desk helpers and extend row L26 in `scripts/e2e/e2e-desk-browser.mjs` (SC-005, SC-007)

### Implementation

- [x] T022 [US1] [U17][U21] In `orch/src/coordination/coordinator_runtime.rs` `start_in_area`, read the pair in the existing blocking step and use `record.choices.own.or_model(&defaults.coordinator)`; a failed read warns and counts as `Default` (FR-004, FR-009)
- [x] T023 [US1] [U18][U20][U21] Apply the worker default before `WorkerSession::resolve` per the plan.md D5 table: new `CallEnv.worker_model` used by `worker_session`, the blocking closure of `start_own_worktree`, the first closure of `serve_queue` (all `orch/src/coordination/coordinator_calls.rs`); `SessionsEnv.worker_model: &dyn Fn(&str) -> ModelChoice` for an unknown replaced session in `orch/src/coordination/board_sessions.rs`, supplied by `sessions_looked_at` in `queue.rs` (FR-005, FR-009)
- [x] T024 [US1] [U22] Extract the model half of `SessionChoicePickers` as `ModelPicker` in `client/src/features/sessions/transcript/SessionChoicePickers.tsx` (same `modelValues` from `sessionChoices.ts`), existing tests unchanged and green
- [x] T025 [US1] [U22][U23][U24] Add `client/src/features/coordination/DefaultModelsSettings.tsx` and the section in `client/src/features/platform/settings/SettingsPage.tsx`: one `SettingsCard` "Default models" with `description` (applies to sessions started afterwards; a choice for a coordinator or worker wins), chips "Coordinators: …" and "Workers: …" wrapping with `spacing.sm`, `AppBanner tone="error"` above on failure; keys in `client/src/i18n/{en,pl}.json`, no daemon, pod or node wording; rules R-CARD-1, R-CHIP-1, R-DENS-1, R-STATE-2/3, R-SPACE-1/2, R-TYPE-1/2/4, R-PRIN-3, R-COLOR-2/4, R-THEME-1 (FR-002, FR-014)
- [x] T026 [US1] [U26] Make the mock give a started coordinator a session on the resolved model in `proto/src/mock/index.ts`, after first writing the failing check of the mock's resolution against `default-models.json` in `proto/tests/mockContract.test.ts` (SC-007)
- [x] T027 [US1] Rewrite *Choosing the model and effort* in `docs/user-guide/coordinators.md` (the two defaults, order: named for the worker, the coordinator's choice, Settings, the AI CLI; when a change takes effect; drop the now false "Default (the AI CLI's own)"), and what an unnamed `model` means for `create_worktree` and `start_task` in `docs/user-guide/agent-tools.md`; the new section in the list of Settings sections in `docs/user-guide/web-client.md` (FR-015)
- [x] T028 [US1] [U8] Add a failing assertion that both tool descriptions name the Settings default, then update the `create_worktree` and `start_task` descriptions in `core/platform/mcp/tools.rs` (FR-015)

**Checkpoint**: US1 to US3 work end to end.

## Phase 4: User Story 4 - See which default applies (P2)

**Independent test**: set the worker default, open a coordinator at "Default": the view names it.

### Tests first

- [x] T029 [P] [US4] [U25][A21] Failing Jest tests in `client/tests/features/coordination/coordinatorModels.test.tsx` for every row of data-model.md *What is shown*, live updates, plain "Default" when both are unset or not read, and the dialog chips and their "Default" items; worker rows unchanged (FR-013)

### Implementation

- [x] T030 [US4] [U25] Add `defaultLabel(t, named)` to `client/src/features/sessions/transcript/sessionChoices.ts` with key `model.defaultNamed` ("Default (Opus)") in `client/src/i18n/{en,pl}.json`, and let `SessionChoicePickers` take the matching default as a prop (FR-013, FR-014)
- [x] T031 [US4] [U25][A21] Move the two model lines from `client/src/features/coordination/CoordinatorPage.tsx` into new `CoordinatorModels.tsx` with the same `testID`s; a session counts only while `runtime.state` is `running`; pass the defaults in `NewCoordinatorDialog.tsx`; adjust `child.ts` only as needed. Place per plan.md D8 (`desk/DeskHeader.tsx` when #2990 has merged) (FR-013)

## Phase 5: Cross-cutting (same PR)

- [x] T032 Run quickstart.md §A (targeted), the i18n catalog check, `pnpm --filter @micold/client lint` and `typecheck`, `mise run api-types -- --check`, the docs build and `ui-review` on the diff; before/after screenshots at 1280 and 390 px, light and dark, in the PR; read every new text for daemon, pod or node wording; `default-models.spec.ts` green on three engines (FR-014). Done here with Chromium; Firefox and WebKit run in CI on the PR, and the screenshots go into the PR when it is opened

## Dependencies & Execution Order

- Phase 1, then Phase 2, then Phase 3; Phase 4 needs Phase 2 and T024.
- T002 before T003, T026. T007 before T009-T013. T014-T021 before T022-T028.
- Before PR ready: repeat T001's check of #2990.

## Parallel Opportunities

- Tests T004, T005, T006 (after T003's type names are fixed); T017, T018, T020.
- Orchestrator (T022, T023) and client (T024, T025) once their tests exist.

## Implementation Strategy

One milestone, one PR (user decision: fewer, larger PRs), in plan.md's order: core and vector; store
and migration; request, feed and start paths with the socket test; protocol package and mock; client;
docs. No part is useful alone.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Default models in Settings 🎯 MVP

- **Tasks**: T001–T032
- **Deliverable**: an owner or operator picks the default model of coordinators and of workers in Settings, sessions started afterwards with no closer choice run on it, and the coordinator view and dialog name it.
- **Satisfies**: US1–US4, all acceptance scenarios; FR-001–FR-015; SC-001–SC-007
- **Verify**: quickstart.md §A; `ws_default_models.rs` and `default-models.spec.ts` green in CI
- **Depends on**: #2811 (merged, 7017fed7f)
- **Tier**: full

**Brief for a fresh thread**: run `/speckit-autopilot resume` on branch `claude/project-thread-en96qp`
with ledger `specs/2992-default-models-settings/autopilot.yml`; read this milestone with
`scripts/autopilot/brief.py milestone specs/2992-default-models-settings M1`. The design (spec, plan,
tasks) is on the same branch and ships in the **same PR** as the code (closes #2992): there is no
separate design PR. Spec and plan are reviewed. `tdd/test-list.md` does not exist yet: run
`speckit-tdd-plan` before `speckit-implement` (its `speckit-tdd-run` hook is mandatory). The size
(about 1,200 changed lines, 32 tasks) is above the usual split; do not split it, hand over between
phases when context requires (commit and push at each checkpoint).

## Tasks review notes (round 1, apply while implementing)

- T020: the new `coordinators` section breaks the exact list in `apps/client/tests/features/platform/settings/SettingsPage.test.tsx`;
  update it first (seen failing) and add `coordinators` to the lists in `apps/client/e2e/settings-layout.spec.ts` and `e2e/pseudo.spec.ts`.
- T032 / quickstart A: also run `cargo test -p micold-orchestrator --lib default_model` and the Jest patterns
  `defaultModels coordinatorModels SettingsPage coordinatorChoices`; name the T006 and T017-T019 tests `default_models_*`.
- `[P]`: T005 declares both new test modules in `main.rs` before T007; T019 runs after T018.


## Phase 6: TDD remediation (close PR)

From [tdd/verification.md](tdd/verification.md), findings 1 and 2.

- [x] T033 [U20] Finding 1: test in `crates/micold-orchestrator/src/coordination/queue.rs` that the look at the sessions gives a replacement the model of the service; `cargo test -p micold-orchestrator --lib default_models` green, and red with the wiring line answering "Default"
- [x] T034 [A4] Finding 2: `apps/client/e2e/default-models.spec.ts` picks by Tab and Enter alone and checks that the focus is back on the chip; `playwright test default-models` green, and red without the refocus
