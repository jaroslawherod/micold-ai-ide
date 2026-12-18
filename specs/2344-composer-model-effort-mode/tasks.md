---

description: "Task list for composer model, effort and permission controls (#2344)"
---

# Tasks: Composer model, effort and permission controls

**Input**: Design documents from `/specs/2344-composer-model-effort-mode/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/client-api.md, contracts/client-ui.md, quickstart.md

**Tests**: Per Constitution Principle I (Test-First Development, NON-NEGOTIABLE), test tasks are MANDATORY. Every phase writes its failing tests BEFORE its implementation tasks (Red-Green-Refactor).

**Documentation**: Per Constitution Principle VII, the user guide (`docs/user-guide/web-client.md`) is updated in the same milestone as the behaviour it describes: the API addition and the Model chip in M1, the always-visible effort and mode chips in M2.

**Platform**: Per Constitution Principle VI, the orchestrator and daemon run on Linux; the web client is proven in Chromium, Firefox and WebKit, including 360 px width. No browser branch.

**Organization**: the client API addition every story needs is the Foundational phase; each user story then gets its own phase.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: Which user story this task belongs to (US1, US2, US3)

## Path Conventions

Rust: `crates/micold-core/`, `crates/micold-daemon/`. TypeScript: `packages/protocol/`, `apps/client/`. Docs: `docs/user-guide/`.

---

## Phase 1: Setup (Shared Infrastructure)

No setup tasks: no new dependency, crate, package or project (plan, *Primary Dependencies*).

---

## Phase 2: Foundational (client API model choice, FR-004, FR-006, FR-009)

**Purpose**: the client API gains the `set_model` request and the session row's `model` field, forwarded to the daemon's existing `SetSessionModel` (research R1 to R4, R7, R8). Every user story needs it.

**⚠️ CRITICAL**: No user story work can begin until this phase is complete.

### Tests for the Foundational phase (MANDATORY, write first, see them fail) ⚠️

- [X] T001 [P] Write failing parse tests in the test module of `crates/micold-core/src/client_api/messages.rs`, beside the `set_effort` vectors (around line 3093): `{"id":7,"type":"set_model","daemon":"d1","session":"s9","model":"opus"}` parses to `RequestBody::SetModel` with `model: Some("opus")`, and `{"id":8,"type":"set_model","daemon":"d1","session":"s9"}` (and `"model":null`) parses with `model: None`; `daemon()` returns `d1`; a `Session` JSON without `model` reads `model: None`, and a `Session` with `model: None` serialises without the key (FR-009, data-model *Session model choice*)
- [X] T002 [P] Write a failing test in `crates/micold-core/src/client_api/classify.rs`: add the `"set_model" => r#","daemon":"d","session":"s","model":"opus""#` sample beside `set_effort` (around line 249) so the every-kind test covers it, and assert `set_model` gets the same write access as `set_effort` and `set_permission_mode` (research R7)
- [X] T003 [P] Write a failing test in the test module of `crates/micold-core/src/client_api/diff.rs`: two snapshots whose session differs only in `model` (`None` to `Some("opus")`) produce one `upsert` of that row (FR-006, research R4)
- [X] T004 [P] Write the failing orchestrator integration test `a_sessions_model_is_set_and_carried_on_its_row` in `crates/micold-daemon/tests/orchestrator/ws_structured.rs`, modelled on `a_sessions_effort_is_set_and_carried_on_its_row` (around line 395), over the real orchestrator and daemon: `set_model` `"opus"` answers `ok` and the feed upserts the row with `"model":"opus"`; `set_model` `"--max"` and `"two words"` answer `{"type":"error","code":"refused","reason":"invalid_model"}` without changing the row; `set_model` with no `model` answers `ok` and the row upsert has no `model` key (FR-004, FR-005, FR-006, contracts/client-api.md). Deferral past a running turn, the CLI's own refusal and persistence across a restart are daemon behaviour this feature does not change (FR-009); they stay proven by `crates/micold-daemon/tests/structured_model.rs` (`a_busy_pick_waits_for_the_result_and_goes_before_the_next_message`, `an_idle_pick_claude_refuses_is_its_reason_and_the_choice_stays`), and the orchestrator passes a daemon `OperationError` on through the same refusal mapping `set_effort` uses
- [X] T005 [P] Write failing jest tests in `packages/protocol/tests`: in `real/transcript.test.ts`, beside the `setEffort` test (around line 159), `setModel({daemon:d1,session:s9},"opus")` sends `{"type":"set_model","daemon":"d1","session":"s9","model":"opus"}` and `setModel(ref,null)` sends no `model` key; in `wire.test.ts`, a wire row with `"model":"opus"` maps to a client `Session` with `model: "opus"` and a row without it has no `model`; add `setModel: async () => undefined` to the stub in `api.test.ts` (around line 24) (FR-006, FR-009)

### Implementation for the Foundational phase

- [X] T006 Add `RequestBody::SetModel { daemon: String, session: String, model: Option<String> }` beside `SetEffort` (around line 269) with `#[serde(default, skip_serializing_if = "Option::is_none")]` on `model` ("absent or `null` for the default"), its arm in `RequestBody::daemon()` (around line 1458), and `Session.model: Option<String>` with `#[serde(default, skip_serializing_if = "Option::is_none")]` ("absent when `None`"; "Older rows without it read as Default"), doc comments as in data-model.md, in `crates/micold-core/src/client_api/messages.rs` (T001 green)
- [X] T007 Add `"set_model"` to `KINDS` and to the write-access arm with `RequestBody::SetEffort { .. }` (around line 155) in `crates/micold-core/src/client_api/classify.rs` (T002 green; depends on T006)
- [X] T008 Give every `Session` literal the new field (`model: None`, or `Some(..)` where a test needs it): the fixture in `crates/micold-core/src/client_api/diff.rs`, `crates/micold-core/tests/client_api_vectors.rs` and `crates/micold-daemon/src/orchestrator/watch.rs`; find the rest with `LSP findReferences` on `Session` (T003 green; depends on T006)
- [X] T009 In `crates/micold-daemon/src/orchestrator/directory.rs`: add `Directory::set_model(&self, daemon, session, model: Option<&str>)` to the trait beside `set_effort` (around line 273) with the default `unsupported()`; in the daemon-backed impl (beside `set_effort`, around line 3885) add `model()`: `None` is `ModelChoice::Default`, `Some(name)` must pass `ModelName::parse` ("non-blank, no whitespace, not starting with `-`, at most 128 bytes") else refuse with reason `invalid_model` without asking the daemon, then send `ClientMsg::SetSessionModel { req, session, model }` through `operate(daemon, session, false, CREATE_DEADLINE, ..)` exactly as `effort()` does, passing an `OperationError` on as `refused` with its kind; in `add_project` map `SessionSummary.model` to the row: `ModelChoice::Default` to `None`, `ModelChoice::Named(n)` to `Some(n.as_str().to_owned())` (FR-004, FR-005, FR-006; depends on T006)
- [X] T010 Dispatch `RequestBody::SetModel { daemon, session, model }` to `Directory::set_model(&daemon, &session, model.as_deref())` beside `RequestBody::SetEffort` (around line 963) in `crates/micold-daemon/src/orchestrator/ws.rs`, answering as `set_effort` does (T004 green; depends on T009)
- [X] T011 Run `mise run api-types` to regenerate the client API schema, `packages/protocol/src/generated/client-api.ts` (`Session.model?: string | null` and the `set_model` request variant) and the vectors; `mise run api-types -- --check` and the `client_api_schema` test pass (research R8; depends on T006)
- [X] T012 Add `setModel(ref: TerminalRef, model: string | null): Promise<void>` to `OrchestratorApi` beside `setEffort` (around line 43) in `packages/protocol/src/api.ts`; add `model?: string` to the client `Session` in `packages/protocol/src/types.ts`; copy the wire row's `model` to it when present, as `effort` is, in `packages/protocol/src/wire.ts` (depends on T011)
- [X] T013 Implement `setModel` in `packages/protocol/src/real/RealOrchestratorApi.ts` beside `setEffort` (around line 441): sends `set_model`, `null` omits `model`; and in `packages/protocol/src/mock/index.ts` beside `setEffort` (around line 616): updates the mock session row's `model` (`null` clears it) and emits its upsert; add `setModel` to any `OrchestratorApi` stub the type check then requires (for example in `apps/client/tests/transcript/composerLayout.test.tsx`, `apps/client/tests/transcript/TranscriptView.test.tsx`) (T005 green; depends on T012)
- [x] T014 In `docs/user-guide/web-client.md`, describe the API addition: in the **Web API** bullet (around line 227) add that a client sets a session's model with `set_model` (a name such as `sonnet`, `opus`, `haiku`, or none for the CLI default) and that the session row carries `model` (absent for the default); in the signed-in-user line (around line 233) add "set the model" (FR-009, research R7, Principle VII)

**Checkpoint**: an API client sets a session's model and every client's session row carries it. No visible change in the web client yet.

---

## Phase 3: User Story 1 - See and change the model from the composer (Priority: P1) 🎯 MVP

**Goal**: the composer shows a Model chip with the session's choice, always visible in the row under the pill bar, and changes it (FR-001 for the model, FR-003, FR-005).

**Independent Test**: open a structured session, pick Opus on the Model chip, send a prompt; the chip reads "Model: Opus" in a second window and after a reload.

### Tests for User Story 1 (MANDATORY, write first, see them fail) ⚠️

- [X] T015 [P] [US1] Write failing jest tests in the new `apps/client/tests/transcript/modelChip.test.tsx` (patterns from `modeChip.test.tsx`): with no menu opened the chip `model-chip` reads "Model: Default" for a session without `model` (US1-1); its options are `model-chip-default`, `-sonnet`, `-opus`, `-haiku` with the current one `selected` (US1-2); a session with `model: "claude-opus-4-1"` shows that name as is and lists it as the selected fifth option (US1-5); picking Opus calls `setModel(ref, "opus")`, picking Default calls `setModel(ref, null)`, and the label changes only when the `model` prop changes (US1-3); a shown failure goes away when the `model` prop changes from elsewhere (US3-2, FR-006); a refusal with reason `invalid_model` shows the `alert` with "The model was not changed." and the translated reason while the label keeps the row value, and a refusal with the generic daemon reason `refused` shows its translated reason the same way (US1-6, FR-005); the chip stays enabled while a turn is running, so a pick during a turn is sent (US1-4); the chip is disabled while the composer is not enabled and while its own request runs, while the effort and mode chips stay usable (edge cases); and in `apps/client/tests/transcript/composerLayout.test.tsx`, with no menu opened, `composer-actions` holds `model-chip` as its first child (US1-1, FR-001)
- [x] T016 [P] [US1] Write the failing Playwright tests: in `apps/client/e2e/composer.spec.ts` the `model-chip` is visible in `composer-actions` without opening the menu (around line 37); in `apps/client/e2e/pseudo.spec.ts` the `model-chip` label is pseudo-localised like `effort-chip` (around line 219); and the real-stack test "FR-003: the model is switched and the session keeps it" next to "FR-030: the effort is switched" (around line 98) in `apps/client/e2e/stack/structured.spec.ts`: the `model-chip` reads Default, pick Opus, the chip reads "Model: Opus" once the row upserts, reload, still Opus (US1-3, SC-003 after a reload, research R9). SC-003 after a session restart is quickstart §B step 7 (manual) on top of the daemon's persistence tests

### Implementation for User Story 1

- [X] T017 [US1] Create `apps/client/src/features/transcript/SessionChoiceChips.tsx`: move `useChipRequest`, `ChipFailure`, `EffortChip` and `ModeChip` out of `apps/client/src/features/transcript/Composer.tsx` (lines 57 to about 150) unchanged and export them (FR-007, Principle VIII: moved, not copied); add `MODEL_SHORTCUTS = ["sonnet", "opus", "haiku"]` with a comment naming `micold_core::structured::model::MODEL_SHORTCUTS` (as the effort chip mirrors `EFFORT_LEVELS`); add `ModelChip({ daemon, sessionId, model, enabled })` on the shared `ChoiceChip`: options `["default", ...MODEL_SHORTCUTS]` plus `current = model ?? "default"` when it is none of them, labels `model.<value>` for the four known values else the name itself, label `model.current`, pick sends `setModel(ref, value === "default" ? null : value)` through `useChipRequest`, `ChipFailure` titled `model.failed`, failure cleared when `model` changes (as `ModeChip` clears on `mode`) (contracts/client-ui.md *Model chip*, data-model *Offered model*)
- [X] T018 [P] [US1] Add catalog keys `model.current` ("Model: {model}"), `model.default`, `model.sonnet`, `model.opus`, `model.haiku`, `model.failed` ("The model was not changed.") and `refusal.invalidModel` to `apps/client/src/i18n/en.json` and `apps/client/src/i18n/pl.json` (labels in the existing effort and mode label style), and map reason `invalid_model` to `refusal.invalidModel` in `apps/client/src/features/session/errors.ts` (FR-005, Principle V)
- [X] T019 [US1] Pass `session.model` from `apps/client/src/features/session/SessionContent.tsx` through `apps/client/src/features/transcript/TranscriptView.tsx` to `Composer` as a `model` prop, as `effort` is passed (depends on T017)
- [X] T020 [US1] In `apps/client/src/features/transcript/Composer.tsx`, import `ModelChip`, `EffortChip` and `ModeChip` from `SessionChoiceChips.tsx` and render `ModelChip` (with the `model` prop) unconditionally as the first child of the always-mounted `composer-actions` row under `composer-bar`; the effort and mode chips keep today's menu toggle until T024 (T015, T016 green; depends on T017, T018, T019)
- [x] T021 [US1] Update `docs/user-guide/web-client.md` (around lines 192 to 226): **The composer** bullet says the **Model** chip shows under the bar; add a **Model** bullet (Default, Sonnet, Opus, Haiku, or the session's other name; kept with the session, applies from the next turn without interrupting a running one, every window shows it, a refused change says so and why); add the Polish model chip label to the **Polish** bullet (FR-010, Principle VII)

**Checkpoint**: US1 works in the web client: the Model chip is always visible under the bar; effort and mode are still reached through the "+" menu.

---

## Phase 4: User Story 2 - Effort and permission mode visible at all times (Priority: P2)

**Goal**: all three chips always show in the row under the pill bar; the "+" menu loses Mode and Effort (FR-001, FR-002, FR-007, FR-008).

**Independent Test**: without touching the "+" menu, read and change the effort and mode; the "+" menu lists Attach, Slash commands and Expand editor only.

### Tests for User Story 2 (MANDATORY, write first, see them fail) ⚠️

- [x] T022 [P] [US2] Update the jest tests (on top of the `setModel` stubs T013 and the model-chip assertion T015 added in M1): in `apps/client/tests/transcript/composerLayout.test.tsx` assert that, with no menu opened, `composer-actions` holds `model-chip`, `effort-chip`, `mode-chip` in that order (US2-1, FR-002) and that `composer-menu` lists `composer-menu-attach`, `composer-menu-commands`, `composer-menu-expand` and no `composer-menu-mode` or `composer-menu-effort` (US2-3, FR-008); remove `revealChips` from `apps/client/tests/support/composerMenu.ts` and its calls in `apps/client/tests/transcript/modeChip.test.tsx`, `composerLayout.test.tsx` and `TranscriptView.test.tsx`; the existing Bypass confirmation and Auto-unavailable re-pick tests in `modeChip.test.tsx` stay and pass unchanged (US2-2, US2-4, FR-007)
- [x] T023 [P] [US2] Update the Playwright tests: `apps/client/e2e/composer.spec.ts` checks the three chips visible in order without opening the menu (around line 37) and the menu items `attach`, `commands`, `expand` only (around line 77); `apps/client/e2e/phone.spec.ts` checks at 360 px that the three chips are visible, wrap, and do not clip the input (SC-002, Principle VI); the effort and mode tests in `apps/client/e2e/stack/structured.spec.ts` (around lines 103 and 143) drop the menu step, and the now-unused mode/effort path of the menu helper in `apps/client/e2e/helpers.ts` (around line 65) goes (SC-001, SC-005)

### Implementation for User Story 2

- [x] T024 [US2] In `apps/client/src/features/transcript/Composer.tsx`: remove the `settings` state and the `composer-menu-mode` and `composer-menu-effort` menu items; render `EffortChip` and `ModeChip` unconditionally after `ModelChip` (order Model, Effort, Mode) at the start of the always-mounted `composer-actions` row under `composer-bar`, before the existing spacer, send-key hint and disconnected note, keeping `flexWrap: "wrap"`; remove `composer.menuMode` and `composer.menuEffort` from `en.json` and `pl.json` when no other use remains. **Styling**: the user asked to take cues from Orca's prompt input; where a reference to it is available (none is in the repo), take its look for chip spacing and alignment, within the existing theme tokens and the shared `ChoiceChip`, never changing the decided placement (FR-002: chip row under the pill bar, left-aligned, Model, Effort, Mode). **Acceptance** is the existing `ChoiceChip` look and theme tokens: the Orca cue is guidance only, no test asserts it, and without a reference nothing beyond the existing look is done (T022, T023 green)
- [x] T025 [US2] Update `docs/user-guide/web-client.md` (around lines 192 to 226): **The composer** bullet names the always-visible **Model**, **Effort** and **Mode** chips under the bar and a + menu of **Attach**, **Slash commands** and **Expand editor**; drop "(from the + menu)" from the **Effort** and **Mode** bullets (FR-010, Principle VII)

**Checkpoint**: US1 and US2 work: three chips always visible, "+" menu trimmed.

---

## Phase 5: User Story 3 - Changes made elsewhere show at once (Priority: P3)

**Goal**: a model change from another window shows without a reload (FR-006). Delivered by the row upsert (T003, T004, T009) and the chip reading the row (T017, T019, T020); this phase adds the proof.

**Independent Test**: one session in two windows; change the model in one; the other shows it within 2 s.

### Tests for User Story 3 (MANDATORY) ⚠️

- [x] T026 [US3] In `apps/client/tests/transcript/TranscriptView.test.tsx`, write a test that re-renders with a session whose `model` changed from `undefined` to `"opus"` and asserts the `model-chip` reads "Model: Opus" with no request sent (US3-1), with the chip's failure clearing already covered by T015 (US3-2); SC-004 (2 s across two real windows) is checked manually in quickstart §B step 5: the row path is the one effort already converges on (depends on T019, T020) Done in M1 (PR 2346 review MINOR): the test is in `apps/client/tests/transcript/modelChip.test.tsx` beside the other chip tests.

**Checkpoint**: all three user stories work.

---

## Phase 6: Polish & Cross-Cutting Concerns

> No code changes: left to the close unit.

- [ ] T027 Run quickstart.md §A and the §B manual pass (two windows, session restart, Bypass confirmation, 360 px in Firefox and WebKit) and record the results in `specs/2344-composer-model-effort-mode/quickstart.md`

---

## Dependencies & Execution Order

### Phase Dependencies

- **Setup (Phase 1)**: none.
- **Foundational (Phase 2)**: blocks every user story (the chip needs `setModel` and `Session.model`).
- **US1 (Phase 3)**: after Phase 2.
- **US2 (Phase 4)**: after US1 (T024 places effort and mode after the Model chip T020 mounted, in the module T017 created).
- **US3 (Phase 5)**: after T019 and T020; ships with US2.
- **Polish (Phase 6)**: after all stories.

### Within Phase 2

T001 to T005 first (parallel). T006, then T007, T008, T009, T011 (parallel); T010 after T009; T012 after T011; T013 after T012. T014 any time.

### Within Phase 3

T015, T016 first (parallel). T017 and T018 (parallel), then T019, then T020. T021 any time in the phase.

### Within Phases 4 and 5

T022, T023 first (parallel), then T024; T025 any time; T026 last.

### Parallel Opportunities

- Phase 2 tests T001 to T005 touch five different files.
- T007, T008, T009, T011 after T006.
- T015 and T016; T017 and T018; T022 and T023.

---

## Parallel Example: Foundational phase

```bash
Task: "T001 set_model parse tests in crates/micold-core/src/client_api/messages.rs"
Task: "T003 diff upsert test in crates/micold-core/src/client_api/diff.rs"
Task: "T004 a_sessions_model_is_set_and_carried_on_its_row in crates/micold-daemon/tests/orchestrator/ws_structured.rs"
Task: "T005 setModel and wire tests in packages/protocol/tests"
```

## Parallel Example: User Story 1

```bash
Task: "T015 modelChip.test.tsx and the composerLayout model-chip assertion"
Task: "T016 composer, pseudo and real-stack model e2e"
```

---

## Implementation Strategy

### MVP First

1. Phase 2 (client API model) and Phase 3 (Model chip) merge as M1: the web client can see and change the model.
2. Phases 4 and 5 merge as M2: effort and mode always visible, "+" menu trimmed, cross-window proof.
3. Quickstart validation in the close unit.

### Incremental Delivery

1. M1 → the Model chip under the pill bar sets the session's model through `set_model`; the user guide describes it and the API addition.
2. M2 → Model, Effort, Mode all always visible; "+" menu trimmed; user guide updated.

---

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Model chip and client API model choice 🎯 MVP

- **Tasks**: T001–T021
- **Deliverable**: a structured session's composer shows an always-visible **Model** chip under the pill bar that reads the session's model and changes it through the new `set_model` request (invalid names refused `invalid_model`, refusals shown); every client's session row carries `model`; the user guide describes the chip and the API addition.
- **Satisfies**: US1 acceptance scenarios 1–6; US3 acceptance scenario 2; FR-003, FR-004, FR-005, FR-006, FR-009; FR-001 and FR-010 for the model; SC-003 after a reload
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator a_sessions_model`; `mise run test-core`; `mise run api-types -- --check`; `cd packages/protocol && npm run typecheck`; `cd apps/client && npx jest --selectProjects protocol`; `cd apps/client && npm run typecheck && npx jest tests/transcript`; `cd apps/client && npx playwright test e2e/composer.spec.ts e2e/pseudo.spec.ts`; `cd apps/client && npx playwright test -c playwright.stack.config.ts e2e/stack/structured.spec.ts`
- **Depends on**: —
- **Tier**: full

### M2 — Effort and mode always visible

- **Tasks**: T022–T026
- **Deliverable**: the composer shows Model, Effort and Mode chips, always visible in that order in the row under the pill bar (wrapping at 360 px), the "+" menu lists Attach, Slash commands and Expand editor only, and a model change from another window shows without a reload.
- **Satisfies**: US2 acceptance scenarios 1–4; US3 acceptance scenario 1; FR-001, FR-002, FR-007, FR-008, FR-010; SC-001, SC-002, SC-005
- **Verify**: `cd apps/client && npx jest tests/transcript`; `cd apps/client && npx playwright test e2e/composer.spec.ts e2e/phone.spec.ts e2e/pseudo.spec.ts`; `cd apps/client && npx playwright test -c playwright.stack.config.ts e2e/stack/structured.spec.ts`
- **Depends on**: M1
- **Tier**: light

T027 (quickstart results, no code) is left to the close unit.

---

## Notes

- [P] tasks = different files, no dependencies on incomplete tasks.
- Verify each test fails for the right reason before implementing.
- Navigate Rust with `LSP` (`findReferences` on `Session`, `RequestBody::SetEffort`) before `grep`.
