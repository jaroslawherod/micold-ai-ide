# Tasks: Web composer model picker

**Input**: Design documents from `specs/1737-web-model-picker/`

**Prerequisites**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md),
[data-model.md](data-model.md), [contracts/model-ws.md](contracts/model-ws.md),
[quickstart.md](quickstart.md)

**Tests**: MANDATORY (Constitution I). In every phase the test tasks come first and must fail for
the right reason before the implementation tasks that make them pass.

**Documentation**: each user-facing phase carries its `docs/user-guide/web-client.md` task
(Constitution VII; CI's user-guide gate fires on `feat`).

**Platform**: the client runs on Chromium, Firefox and WebKit (Constitution VI); Playwright e2e runs
on all three. No browser branch: byte length uses `TextEncoder`.

**Organization**: the plan delivers by layer (client API, model at create, composer, dialog), and
each layer serves several stories, so phases follow the plan's delivery order. Story labels name the
story a task serves first.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an unfinished task)
- **[Story]**: US1 (see and change the model), US2 (refusals shown), US3 (every client sees it)

## Path Conventions

- Core contracts: `crates/micold-core/src/client_api/`, daemon wire `crates/micold-core/src/protocol/`
- Orchestrator and daemon: `crates/micold-daemon/src/`, tests `crates/micold-daemon/tests/`
- Client API package: `packages/protocol/src/`, tests `packages/protocol/tests/`
- Web client: `apps/client/src/`, Jest `apps/client/tests/`, Playwright `apps/client/e2e/`

---

## Phase 1: Setup (Shared Infrastructure)

None: no new crate, package or tool (plan *Technical Context*).

---

## Phase 2: Foundational — the model on `/api/ws` (Blocking Prerequisites)

**Purpose**: the client API carries `set_model`, the row's `model`/`provider`, the reported list and
the two transcript markers; the orchestrator answers them; the TypeScript API and the mock expose
them. No UI. Serves FR-003–FR-007 (daemon side), FR-009 (daemon side), FR-010, FR-011.

**Independent Test**: `cargo test -p micold-daemon --test orchestrator ws_structured` drives
`set_model` over `/api/ws` against the stand-in CLI.

### Tests (MANDATORY — Constitution I) ⚠️

- [ ] T001 [P] Add failing contract round trips in the `#[cfg(test)]` module of `crates/micold-core/src/client_api/messages.rs` for every example of `contracts/model-ws.md`: `set_model` with `"model":"opus"` and without `model` (Default); the session row with `"provider":"claude_code","model":"opus"` and a row with neither (absent = Default or terminal, absent provider from an older orchestrator); `transcript_opened` with `models` (`ReportedModelRow { value, display_name?, description? }`, no effort field) and without it (skipped when empty); `models_reported { session, models, raw? }`; `transcript_entries` with kind `model_changed` and kind `model_refused` carrying `ContentEntry.model`. Add `set_model` to the write-request cases of `crates/micold-core/src/client_api/classify.rs` tests (`may_drive`).
- [ ] T002 [P] Add failing tests in `crates/micold-core/src/client_api/content.rs`: `entries` maps `StructuredEvent::ModelChanged { model }` to a `Role::System` entry of kind `model_changed` (text = the resolved model) and `ModelRefused { model, message }` to kind `model_refused` (text = the reason, `model` = the refused name), both with and without `raw`; `reported_models(events)` returns the last `CommandsReported.models` as `ReportedModelRow`s (dropping `effort`) and `None` when never reported.
- [ ] T003 [P] Add failing `set_model` cases to `crates/micold-daemon/tests/orchestrator/ws_structured.rs` against the stand-in CLI: idle accepted → `ok`, the row's `model` reaches a second socket within 1 s, a `model_changed` entry follows, the CLI process is the same; busy → `ok`, the turn is not interrupted and the change applies at the turn's end; not running → stored, the next launch's argv has `--model`; invalid names (`""`, `"a b"`, `"-x"`, 129 bytes) → `refused` `invalid_model` with the `ModelRefusal` sentence and nothing sent to the daemon; idle refused → `refused` `model_refused` with the CLI's text, row unchanged; busy refused → `ok`, then a `model_refused` entry and the row back on the previous model; terminal session → `refused` `model_refused` with `TERMINAL_MODEL_REFUSAL`; Default (no `model`) clears the row's `model`; two sockets pick in quick succession and both end on the last accepted pick (FR-010); another session's row is untouched (Constitution II).
- [ ] T004 Add failing row and list cases to `crates/micold-daemon/tests/orchestrator/ws_structured.rs`: a structured Claude Code row carries `provider: "claude_code"` and its `model`; a terminal row has no `model`; `transcript_opened` carries `models` once the stand-in reported a list and omits it before; a relaunch pushes `models_reported` to every socket following the transcript.

### Implementation

- [ ] T005 Add to `crates/micold-core/src/client_api/messages.rs`: `RequestBody::SetModel { daemon, session, model: Option<String> }` (to its daemon accessor), `Session.model: Option<String>` and `Session.provider: Option<String>` (both `skip_serializing_if = "Option::is_none"`), `ReportedModelRow`, `ServerBody::TranscriptOpened.models: Vec<ReportedModelRow>` (`#[serde(default, skip_serializing_if = "Vec::is_empty")]`), `ServerBody::ModelsReported { session, models, raw }`, `EntryKind::{ModelChanged, ModelRefused}`, `ContentEntry.model: Option<String>`; classify `set_model` as a write request in `crates/micold-core/src/client_api/classify.rs` beside `set_effort` (T001 green).
- [ ] T006 Implement the `ModelChanged`/`ModelRefused` mapping and `reported_models(events)` in `crates/micold-core/src/client_api/content.rs` (T002 green).
- [ ] T007 Implement `set_model` in `crates/micold-daemon/src/orchestrator/directory.rs` beside `set_effort`: `ModelName::parse` (refused `invalid_model`, its sentence as `message`), then `ClientMsg::SetSessionModel` through `Directory::operate_with` with a reason function returning `model_refused` and `structured_only = false`, waiting `CREATE_DEADLINE`; fill `Session.model`/`Session.provider` (`provider_id(SessionSummary.provider)`) where `effort` is filled; dispatch `RequestBody::SetModel` in `crates/micold-daemon/src/orchestrator/ws.rs` beside `SetEffort` (T003 green).
- [ ] T008 Fill `TranscriptOpened.models` from `content::reported_models` in `crates/micold-daemon/src/orchestrator/directory.rs`, and have the relay step in `crates/micold-daemon/src/orchestrator/transcript.rs` yield the list beside the entries and push `models_reported` (with `raw` as `transcript_entries` does) after each `CommandsReported` (T004 green).
- [ ] T009 Regenerate `packages/protocol/schema/client-api.schema.json` and `packages/protocol/src/generated/client-api.ts` with `mise run api-types`; update `crates/micold-core/tests/schema_hash.rs` if it pins the client-API schema.
- [ ] T010 [P] Add failing tests, then the code: `packages/protocol/tests/wire.test.ts` maps `model`/`provider` on the row, `models` on `transcript_opened`, `models_reported`, and the two entry kinds; `packages/protocol/tests/api.test.ts` sends `set_model` with and without `model`. Implement in `packages/protocol/src/types.ts` (`Session.model?`, `Session.provider?`, `ReportedModel`), `packages/protocol/src/wire.ts`, `packages/protocol/src/api.ts` (`setModel(daemon, session, model?)`) and `packages/protocol/src/real/RealOrchestratorApi.ts`.
- [ ] T011 After T010 (the mock implements its `OrchestratorApi` additions), add failing tests in `packages/protocol/tests/mock.test.ts` (and the `setModel` case in `packages/protocol/tests/mockContract.test.ts`), then implement in `packages/protocol/src/mock/index.ts`: `setModel` upserts the row's `model` (absent for Default) and appends a `model_changed` entry; the name `refuse-me` rejects with `refused` `model_refused` and a fixed reason, row unchanged; mock structured Claude Code rows carry `provider: "claude_code"`; a transcript open reports `sonnet`, `opus` and `refuse-me` as `models` (so the M3 e2e can pick a refused model from the list).
- [ ] T012 Add `set_model` and the row's `model`/`provider` to the *Web API* bullet of *Structured agent sessions* in `docs/user-guide/web-client.md`.

**Checkpoint**: `/api/ws` changes and reports a session's model; nothing in the UI changes yet.

---

## Phase 3: User Story 1 — a model at create (server side, Priority: P1)

**Goal**: `create_session.model` is stored before the first launch, so the first prompt runs on it
(US1 scenario 7, FR-012 server side).

**Independent Test**: `cargo test -p micold-daemon --test structured_model`: a create with `opus`
spawns with `--model opus` before the first prompt.

### Tests (MANDATORY — Constitution I) ⚠️

- [ ] T013 [P] [US1] Add failing tests: `SessionCreate.model` round-trips in `crates/micold-core/tests/protocol_roundtrip.rs` (Default and `Named`), `MODEL_AT_CREATE_PROTOCOL_VERSION == PROTOCOL_VERSION` and `PROTOCOL_VERSION` one above the value on `origin/main` when M2 starts (no literal: 2349 also claims 110) in `crates/micold-core/tests/schema_hash.rs` or the version tests beside it; the contract example `create_session` with `"model":"opus"` round-trips in `crates/micold-core/src/client_api/messages.rs` tests.
- [ ] T014 [P] [US1] Add failing cases to `crates/micold-daemon/tests/structured_model.rs`: a create with `opus` stores it before the spawn, the first argv has `--model opus` and the first prompt follows it; a Default create has no `--model`.
- [ ] T015 [P] [US1] Add failing `create_session.model` cases to `crates/micold-daemon/tests/orchestrator/ws_structured.rs`: stored (the new row names `opus`); invalid name → `invalid_model`; `kind: "terminal"` or a provider other than `claude_code` → `not_structured`; a daemon announcing protocol < `MODEL_AT_CREATE_PROTOCOL_VERSION` → `daemon_outdated` when not Default, accepted when Default.

### Implementation

- [ ] T016 [US1] Append `model: ModelChoice` (`#[serde(default)]`, always written) to `ClientMsg::SessionCreate` in `crates/micold-core/src/protocol/messages.rs`; set `PROTOCOL_VERSION` to `N` = its `origin/main` value + 1 when M2 starts (110 today) and add `MODEL_AT_CREATE_PROTOCOL_VERSION = N` in `crates/micold-core/src/protocol/version.rs` (`MIN_COMPATIBLE_PROTOCOL_VERSION` stays 97). On a rebase conflict with another bump, take the higher number + 1 and move the constant with it (plan *Integration points*).
- [ ] T017 [US1] Unpack `model` from `SessionCreate` in `crates/micold-daemon/src/server.rs` and pass it through `create_session_in_mode` in `crates/micold-daemon/src/state.rs` to `crates/micold-daemon/src/catalog.rs`, which stores it on the new record before the first launch, beside `permission_mode` (T014 green). Every other `SessionCreate` constructor passes `ModelChoice::Default`.
- [ ] T018 [US1] Add `CreateSession.model: Option<String>` in `crates/micold-core/src/client_api/messages.rs`; in `crates/micold-daemon/src/orchestrator/directory.rs` `create_session`, validate it with `ModelName::parse` (`invalid_model`), refuse it for a terminal kind or another provider (`not_structured`), refuse a non-Default model for a daemon below `MODEL_AT_CREATE_PROTOCOL_VERSION` (`daemon_outdated`, as `predates_first_prompt` does), and send it in `SessionCreate` (T013, T015 green).
- [ ] T019 [US1] Regenerate the TS types (`mise run api-types`); add a failing case to `packages/protocol/tests/api.test.ts` and `packages/protocol/tests/mock.test.ts`, then the `model` option of `createSession` in `packages/protocol/src/api.ts`, `packages/protocol/src/real/RealOrchestratorApi.ts` and `packages/protocol/src/mock/index.ts` (the mock stores it on the new row).
- [ ] T020 [US1] Add `model` on `create_session` to the *Web API* bullet in `docs/user-guide/web-client.md`.

**Checkpoint**: a client of the API creates a structured Claude Code session on a chosen model.

---

## Phase 4: User Stories 1, 2, 3 — the composer's model chip (Priority: P1)

**Goal**: the composer of a structured Claude Code session shows an always-visible model chip;
picking a listed model changes it; a refusal shows Claude Code's reason; every client sees the
change; the transcript marks it. The typed name follows in Phase 5.

**Independent Test**: `mise run client-e2e` (`e2e/composer.spec.ts`) on the mock, three engines.

### Tests (MANDATORY — Constitution I) ⚠️

- [ ] T021 [P] [US1] Create `apps/client/tests/transcript/modelChip.test.tsx` with failing cases: the chip label is "Model: Default", the chosen name, or the reported display name; the options are Default, the reported rows (a `default` row merged into Default, never twice; label = display name else value; description shown), or `sonnet`/`opus`/`haiku` when none were reported, plus the current choice when not listed, with the current one marked; the chip is absent for a terminal row and for a structured row whose `provider` is not `claude_code` (FR-009); it is disabled when `enabled` is false and while its own request is in flight (FR-008); a pick calls `setModel` with the value, and Default with no model.
- [ ] T022 [US2] Add failing refusal cases to `apps/client/tests/transcript/modelChip.test.tsx`: a `model_refused` refusal shows its `message` verbatim under the chip and the chip keeps the row's model (FR-006, SC-003); a transport failure shows `model.failed` with the generic reason (US2 scenario 4).
- [ ] T023 [P] [US1] Add a failing case to `apps/client/tests/components/ChoiceChip.test.tsx`: an option with a `description` renders it as a second line.
- [ ] T024 [P] [US1] Add failing cases to `apps/client/tests/transcript/TranscriptView.test.tsx`: a `model_changed` entry renders "Model: {model}", a `model_refused` entry renders "Model {model} not used: {reason}", both through the status-line rendering.
- [ ] T025 [P] [US1] Create `packages/protocol/tests/model.test.ts` with failing option-list cases (data-model.md *Reported model*): a `default` row merges into Default; an empty or absent list becomes `sonnet`, `opus`, `haiku`; a current choice not in the list is added. Add the FR-013 guard to `apps/client/tests/transcript/commands.test.ts`: the command list has no `/model` and no `/effort` (a regression guard: it passes today, so it has no Red phase and no implementation task).

### Implementation

- [ ] T026 [US1] Add an optional typed `description` per option to `apps/client/src/components/ChoiceChip.tsx` (T023 green).
- [ ] T027 [US1] Create `packages/protocol/src/model.ts` with `SHORTCUT_MODELS = ["sonnet", "opus", "haiku"]` and the option-list rule of data-model.md *Reported model*, exported from `packages/protocol/src/index.ts` (T025 green); hold `models` in `TranscriptState` in `apps/client/src/features/transcript/stream.ts` (from `transcript_opened.models`, replaced by each `models_reported`) and pass it, with the row's `model` and `provider`, from `apps/client/src/features/session/SessionContent.tsx` and `apps/client/src/features/transcript/TranscriptView.tsx` to the composer.
- [ ] T028 [US1] Add `ModelChip` to `apps/client/src/features/transcript/Composer.tsx`, first in the `composer-actions` row, shown without the + menu for a structured `claude_code` row, on `ChoiceChip` and `useChipRequest` with the effort chip's `enabled`; give `ChipFailure` an optional `detail` shown verbatim (the `message` of a `model_refused` refusal) (T021, T022 green).
- [ ] T029 [US1] Render `model_changed` and `model_refused` entries as one-line markers in `apps/client/src/features/transcript/TranscriptView.tsx` through the status-line path (T024 green).
- [ ] T030 [P] [US1] Add the `model.*` keys (chip label, Default, failure, markers) to `apps/client/src/i18n/en.json` and `apps/client/src/i18n/pl.json`.
- [ ] T031 [US3] Add Playwright cases to `apps/client/e2e/composer.spec.ts` (mock, Chromium, Firefox, WebKit; FR-014): the chip names the session's model; picking `opus` updates it and a marker appears; picking `refuse-me` shows the reason and the chip keeps the previous model; a second browser context on the same session sees the change; keyboard: arrows move, Enter picks, Escape closes.
- [ ] T032 [US1] Make the stack fake CLI `apps/client/e2e/stack/fake-cli/claude` report its model as the real CLI does (the launch's `--model`, then what a `set_model` request switched to, as it does for `--permission-mode`) and answer `set_model` with an error for `refuse-me`, and add a case to `apps/client/e2e/stack/structured.spec.ts`: a pick updates the chip and adds the marker through the real orchestrator and daemon (Constitution I).
- [ ] T033 [US1] Add **Model** to *The composer* in `docs/user-guide/web-client.md`: the chip, its list, Default, refusals and the transcript markers.

**Checkpoint**: a web user sees and changes a session's model from the listed ones.

---

## Phase 5: User Story 2 — a typed model name (Priority: P1)

**Goal**: **Other model…** opens a shared text-entry dialog that refuses blank, whitespace, a
leading `-` and over 128 bytes before anything is sent (US2 scenario 3, FR-002 typed name, FR-007).

**Independent Test**: `pnpm --filter @micold/client test -- modelChip TextEntryDialog`, and the
typed-name case of `e2e/composer.spec.ts`.

### Tests (MANDATORY — Constitution I) ⚠️

- [ ] T034 [P] [US2] Add to `packages/protocol/tests/model.test.ts` a failing `validateModelName` table: `""` and `"   "` → `blank`; `"my model"` and a tab → `whitespace`; `"-x"` → `flag`; 128 UTF-8 bytes (with multibyte characters) → `null`, 129 bytes → `too_long`; `"opus"` → `null`.
- [ ] T035 [P] [US2] Create `apps/client/tests/components/TextEntryDialog.test.tsx` with failing cases: shows `initial`; `validate` returning a message id shows that message and disables confirm; confirm calls `onConfirm` with the value; dismiss calls `onDismiss`.
- [ ] T036 [P] [US2] Add failing cases to `apps/client/tests/transcript/modelChip.test.tsx`: the options end with **Other model…**; it opens the dialog; `my model` shows the whitespace reason with confirm disabled and calls nothing; a valid name calls `setModel` with it.

### Implementation

- [ ] T037 [US2] Add `validateModelName(name)` to `packages/protocol/src/model.ts`, returning `blank`, `whitespace`, `flag` (leading `-`) or `too_long` (> 128 bytes by `TextEncoder`), else `null` (T034 green).
- [ ] T038 [US2] Create the shared `apps/client/src/components/TextEntryDialog.tsx` (`AppDialog` + `TextInput`; typed props `visible, title, label, initial, validate(value) → MessageId | null, confirmLabel, onConfirm, onDismiss, testID`) (T035 green).
- [ ] T039 [US2] Add **Other model…** to `ModelChip` in `apps/client/src/features/transcript/Composer.tsx`, opening a `ModelNameDialog` built on `TextEntryDialog` with `validateModelName`; add the validation and dialog keys to `apps/client/src/i18n/en.json` and `apps/client/src/i18n/pl.json` (T036 green).
- [ ] T040 [US2] Add Playwright cases to `apps/client/e2e/composer.spec.ts` (three engines): typing `my model` shows the reason and confirm stays disabled; typing a valid name updates the chip. Add a typed-name case to `apps/client/e2e/stack/structured.spec.ts` (the real path, Constitution I).
- [ ] T041 [US2] Add the typed name and its rules to **Model** in *The composer* of `docs/user-guide/web-client.md`.

**Checkpoint**: any model name can be chosen from the composer; invalid names never leave the client.

---

## Phase 6: User Story 1 — the model in the New session dialog (Priority: P1)

**Goal**: the web New session dialog offers the model for a structured Claude Code session and
sends it on `create_session` (US1 scenario 7, FR-012).

**Independent Test**: `e2e/new-session-picker.spec.ts`: a model picked in the dialog is the new
session's model.

### Tests (MANDATORY — Constitution I) ⚠️

- [ ] T042 [P] [US1] Add failing cases to `apps/client/tests/session/NewSessionDialog.test.tsx`: a **Model** field under **Permission mode** only for a structured `claude_code` session (none for Terminal or another CLI); Default preselected; options Default, `sonnet`, `opus`, `haiku`, **Other model…** (typed name validated by `validateModelName`); `createSession` receives `model` (absent for Default); the choice resets when the daemon or the provider changes, as the mode does.

### Implementation

- [ ] T043 [US1] Add the model `SelectField` and the `ModelNameDialog` to `apps/client/src/features/session/NewSessionDetails.tsx` and the `model: string | null` state (null = Default) to `apps/client/src/features/session/NewSessionDialog.tsx`, following the permission-mode field; add its keys to `apps/client/src/i18n/en.json` and `apps/client/src/i18n/pl.json` (T042 green).
- [ ] T044 [US1] Add a Playwright case to `apps/client/e2e/new-session-picker.spec.ts` (three engines; FR-014): picking `opus` in the dialog and creating the session shows a chip naming `opus`. Add the same case with a first prompt to `apps/client/e2e/stack/structured.spec.ts`: the fake CLI's first launch reports `opus` (the real path, Constitution I).
- [ ] T045 [US1] Add the dialog's model choice to `docs/user-guide/web-client.md`.

**Checkpoint**: #1737 and #2250 are both met (SC-005).

---

## Phase 7: Polish & Cross-Cutting Concerns

No code. The close unit does these in the close PR.

- [ ] T046 Run [quickstart.md](quickstart.md) Part A and Part B (three engines, light and dark, 390 px) and record the results in `specs/1737-web-model-picker/quickstart.md`.
- [ ] T047 Close #2250 as a duplicate of #1737 once the last milestone merged (SC-005, D1).

---

## Dependencies & Execution Order

### Phase Dependencies

- Phase 2 (client API) blocks everything.
- Phase 3 (model at create) depends on Phase 2.
- Phase 4 (composer chip) depends on Phase 2; it does not need Phase 3.
- Phase 5 (typed name) depends on Phase 4.
- Phase 6 (dialog) depends on Phases 3 and 5.
- Phase 7 depends on all.

### Within Each Phase

- Tests first, failing for the right reason; then the implementation that turns them green.
- Core types (T005) before the orchestrator (T007, T008) before the TS regeneration (T009) and the
  TS API (T010, T011).

### Parallel Opportunities

- T001, T002 and T003 (different files); T004 after T003 (same file); T010 after T009, T011 after T010.
- T013–T015; T021, T023, T024, T025 (T022 after T021, same file); T034–T036.
- i18n (T030) beside the chip code.

## Parallel Example: Phase 4

```bash
# Failing tests together:
T021 modelChip.test.tsx (US1 cases)   T023 ChoiceChip.test.tsx
T024 TranscriptView.test.tsx          T025 model.test.ts, commands.test.ts
```

## Implementation Strategy

### MVP First

Phases 2 and 4 give a web user the chip and the listed models: the core of #1737.

### Incremental Delivery

Each milestone below merges on its own and leaves `main` working: the API first, the server side
of the create next, then the chip, the typed name, the dialog.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot). Phase 2 is M1,
Phase 3 M2, Phase 4 M3, Phase 5 M4, Phase 6 M5.

### M1 — The model on `/api/ws` 🎯 MVP

- **Tasks**: T001–T012
- **Deliverable**: a client of `/api/ws` changes a structured session's model with `set_model`, sees it on the session row of every socket, and gets the reported model list, the `model_changed`/`model_refused` markers and Claude Code's refusal text; the mock backend does the same.
- **Satisfies**: US1 scenarios 3–5 (API); US2 scenarios 1–2 (API); US3 scenarios 1–2; FR-003, FR-004, FR-005, FR-006, FR-007 (daemon), FR-009 (daemon), FR-010, FR-011; SC-002, SC-003 (API)
- **Verify**: `scripts/build-lock.sh cargo test -p micold-core --lib -- client_api`; `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_structured`; `pnpm --filter @micold/protocol test`. The end-to-end test (Constitution I) is `ws_structured.rs`: a client on `/api/ws` through the real orchestrator and daemon, only the CLI stood in; the web client has no change in this milestone, so it has no web e2e.
- **Depends on**: —
- **Tier**: full

### M2 — A model at create

- **Tasks**: T013–T020
- **Deliverable**: `create_session` with `model` stores the model before the first launch, so the first prompt runs on it; older daemons, terminal sessions and other CLIs are refused.
- **Satisfies**: US1 scenario 7 (API); FR-012 (server side)
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test structured_model`; `scripts/build-lock.sh cargo test -p micold-core --test protocol_roundtrip --test schema_hash`; the `create_session.model` cases of `--test orchestrator ws_structured`, which are this milestone's end-to-end test through the real orchestrator and daemon (no web client change; the web path follows in M5).
- **Depends on**: M1
- **Tier**: full

### M3 — The composer's model chip

- **Tasks**: T021–T033
- **Deliverable**: the web composer of a structured Claude Code session shows a model chip; picking a listed model changes it, a refusal shows Claude Code's reason, a second window sees the change, and the transcript marks it.
- **Satisfies**: US1 scenarios 1–3, 6 (without the typed name); US2 scenarios 1, 2, 4; US3 scenarios 1–2; FR-001, FR-002 (listed models), FR-005, FR-006, FR-008, FR-009, FR-013, FR-014 (composer cases); SC-002, SC-003, SC-004
- **Verify**: `pnpm --filter @micold/protocol test -- model`; `pnpm --filter @micold/client test -- modelChip ChoiceChip TranscriptView commands`; `mise run client-e2e` (`e2e/composer.spec.ts`); `mise run client-e2e-stack` (`e2e/stack/structured.spec.ts`)
- **Depends on**: M1
- **Tier**: full

### M4 — A typed model name

- **Tasks**: T034–T041
- **Deliverable**: **Other model…** in the model chip opens a dialog that refuses invalid names with a reason and changes the model to a valid typed name.
- **Satisfies**: US1 scenario 6 (typed name); US2 scenario 3; FR-002 (typed name), FR-007 (client); SC-001, SC-004
- **Verify**: `pnpm --filter @micold/protocol test -- model`; `pnpm --filter @micold/client test -- modelChip TextEntryDialog`; `mise run client-e2e` (typed-name cases of `e2e/composer.spec.ts`); `mise run client-e2e-stack` (typed-name case of `e2e/stack/structured.spec.ts`)
- **Depends on**: M3
- **Tier**: full

### M5 — The model in the New session dialog

- **Tasks**: T042–T045
- **Deliverable**: the web New session dialog offers a model for a structured Claude Code session, and the new session's first prompt runs on it.
- **Satisfies**: US1 scenario 7; FR-012; FR-014 (dialog case); SC-004, SC-005
- **Verify**: `pnpm --filter @micold/client test -- NewSessionDialog`; `mise run client-e2e` (`e2e/new-session-picker.spec.ts`); `mise run client-e2e-stack` (create-with-model case of `e2e/stack/structured.spec.ts`: the first launch reports `opus`)
- **Depends on**: M2, M4
- **Tier**: light

Phase 7 (T046–T047) changes no code: the close unit does it in the close PR.
