---
description: "Tasks: stop a running turn and edit queued messages from the web client"
---

# Tasks: Stop a Running Turn and Edit Queued Messages from the Web Client

**Input**: spec.md, plan.md, research.md, data-model.md, contracts/client-api.md, contracts/ui.md, quickstart.md

**Tests**: mandatory (Constitution I). In each phase the test tasks come first and fail before the implementation tasks after them.

**Format**: `- [ ] ID [P?] [Story?] description with file path`. `[P]`: touches files no other unfinished task of its phase touches.

**Work order** (plan.md *Delivery*, one pull request): T001–T009 core and daemon; T010–T014 input relay and view state;
then the stories in order. Each phase ends green, with a commit and a ledger entry, so a fresh session can take the next one.

Short names: `core` = `crates/micold-core`, `daemon` = `crates/micold-daemon`, `orch` = `crates/micold-orchestrator`,
`view` = `apps/client/src/features/sessions/transcript`, `jest` = `apps/client/tests/features/sessions/transcript`.

## Phase 1: Setup

- [X] T001 Merge `origin/main` and check that #2999 kept `TurnInterrupt`, `QueueEdit`, `QueueRemove`, `QueueTake`, `QueueRelease`, `PermissionInput`, `StructuredInput` and `InterruptAsked` in `crates/micold-core/src/platform/protocol/messages.rs` and `crates/micold-daemon/src/platform/server.rs`

## Phase 2: Foundational (core, daemon, input relay)

### Tests

- [X] T002 [P] Failing tests in `crates/micold-core/tests/structured_input.rs`: `edit(id, text, keep, expected)` checks in the order `Gone`, `PicturesChanged`, `Blank`; `None` is not checked; `QueueRefusal::name()` is `gone`, `pictures_changed`, `blank` or the message refusal's own name; `starting_at(first)` and `restored(messages, first)` count ids of turns and entries from `first`
- [X] T003 [P] Failing tests in `crates/micold-core/tests/protocol_roundtrip.rs` and `tests/structured_wire.rs`: a `QueueEdit` frame without `pictures` reads as `None`; give the `ClientMsg::QueueEdit` built in `crates/micold-daemon/tests/structured_commands.rs` and `structured_effort.rs` the new field
- [X] T004 Failing tests in `crates/micold-daemon/tests/structured_input.rs` and `tests/structured_input_saved.rs`: `OperationError.detail` of each refused queue change; an edit of a gone entry to `/model` says `gone`; ids after a daemon restart do not repeat

### Implementation

- [X] T005 `SessionInput::{starting_at, restored(messages, first), edit(.., expected)}` and `QueueRefusal::{PicturesChanged, name}` in `crates/micold-core/src/sessions/structured/input.rs`
- [X] T006 `ClientMsg::QueueEdit.pictures: Option<u32>` (`#[serde(default)]`), protocol 134, `QUEUE_EDIT_CHECK_PROTOCOL_VERSION = 134`, `MIN_COMPATIBLE_PROTOCOL_VERSION` stays 97, in `crates/micold-core/src/platform/protocol/{messages,version}.rs` with its schema-hash expectation
- [X] T007 First id of a run = start time in ms × 1000 (research R5), the refusal's name in `OperationError.detail`, and the entry-gone check before the command check, in `crates/micold-daemon/src/platform/{state,server}.rs`
- [X] T008 Failing tests in `crates/micold-core/src/platform/client_api/session_input.rs` and `crates/micold-core/tests/client_api_schema.rs`: `SessionInputView`, `TurnView` tagged by `phase`, `StopView`, `QueuedView` (name and size, never bytes); the push `session_input`, `transcript_opened.{stream,input}` and `ContentEntry.interrupted`; `Debug` of these types prints lengths, never message text or picture names
- [X] T009 Add the types with that redacted `Debug`, the push `session_input`, `transcript_opened.{stream,input}` and `ContentEntry.interrupted` in `crates/micold-core/src/platform/client_api/{session_input,messages,mod}.rs` (no request yet: `holds::wakes` and the `ws.rs` dispatch have no wildcard, so each story adds its own); regenerate `packages/protocol/src/generated/client-api.ts` with `scripts/dev/api-types.sh`
- [X] T010 Failing test in `crates/micold-orchestrator/tests/orchestrator/ws_turn_queue.rs` (wire it in `tests/orchestrator/main.rs`): `transcript_opened.input` holds the input, later changes arrive as `session_input` with the open's `stream`, a reader gets both (FR-018), a terminal session is `not_structured` (FR-022)
- [X] T011 Keep the last `StructuredInput` in `crates/micold-orchestrator/src/fleet/directory.rs` `transcript()`, give each open a `stream` from a process-wide counter, and push later changes from `crates/micold-orchestrator/src/sessions/transcript.rs`
- [X] T012 [P] Failing Jest tests in `packages/protocol/tests/real/transcript.test.ts` and `apps/client/tests/features/sessions/transcript/inputState.test.ts`: decoding; a push of another `stream` is dropped; one before its `opened` is applied after it; `input` is `null` before the first `opened` and after a `reset`; an `opened` without `input` is `{turn: not_running, hold: false, queue: []}`; a reconnect keeps the last one
- [X] T013 [P] `input` and `stream` in `packages/protocol/src/{api,wire}.ts`, `src/real/RealOrchestratorApi.ts` and `src/mock/index.ts`, with a mock hook that pushes a given `session_input` to the page (each mock page has its own backend)
- [X] T014 `input: SessionInputView | null` and `stream` in `apps/client/src/features/sessions/transcript/stream.ts`

**Checkpoint**: the client knows each session's turn, hold and queue.

## Phase 3: User Story 1 - Stop a running turn (P1) 🎯 MVP

**Goal**: **Stop** ends the turn, the transcript says so, the session goes on.

**Independent Test**: spec.md US1.

### Tests

- [X] T015 [P] [US1] Failing tests in `crates/micold-core/src/platform/client_api/content.rs`: `InterruptAsked` or the CLI's `[Request interrupted by user]` line (also `for tool use`) marks the next error `Result` or `TurnEndedWithoutResult` as `interrupted` with empty text, across batches; a success is not marked; `UserSent` clears the mark; the line is not an entry; `turn_end` stays set; and in `crates/micold-core/src/platform/client_api/classify.rs`: `stop_turn` and `stop_session` need access write
- [X] T016 [US1] Failing cases E1, E6 and the stop part of E7 in `crates/micold-orchestrator/tests/orchestrator/ws_turn_queue.rs` (plan.md *End-to-end cases*), plus: `stop_turn` for an ended turn is `ok`; two sockets stop once; a stop during a permission wait closes the prompt; a reader is `forbidden`; `stop_session` audits `session.halt`
- [X] T017 [P] [US1] Failing Jest tests in `packages/protocol/tests/real/RealOrchestratorApi.test.ts` and `apps/client/tests/features/sessions/transcript/TurnStrip.test.tsx`, `TranscriptView.test.tsx`: **Stop** only while busy; "Stopping…" at once and in every window while asked; overdue notice with **Stop again** and **Stop the session**; a failure is reported; disabled unless connected and `live`; reader has no control; interrupted marker after reload, and it wins over `cli_exited`; the notices are live regions; `en` and `pl`
- [X] T018 [US1] Failing browser cases in new `apps/client/e2e/turn-queue.spec.ts` (mock): stop by keyboard and at 390 px, "Stopping…" within 1 s, the same push shown in both windows, overdue notice, interrupted after reload, reader without controls

### Implementation

- [X] T019 [US1] `Transcriber { stop_asked }` in `crates/micold-core/src/platform/client_api/content.rs`, held by `transcript::Cursor` in `crates/micold-orchestrator/src/sessions/transcript.rs` and made fresh for `read_session` (its caller in `crates/micold-orchestrator/src/fleet/directory.rs`)
- [X] T020 [US1] The requests `stop_turn` and `stop_session` (access write) in `crates/micold-core/src/platform/client_api/{messages,classify}.rs`, types regenerated; `stop_turn` (`TurnInterrupt` then `Ping`) and `stop_session` (refuse terminal `not_structured`, then the existing stop) in `crates/micold-orchestrator/src/fleet/directory.rs`, `src/platform/ws.rs`, `src/sessions/lifecycle.rs` (a new `LifecycleCommand::HaltSession` audited `session.halt`, not the existing `StopSession`, which is `end_session` and audits `session.stop`) and `src/coordination/holds.rs` (`wakes` is `None` for both)
- [X] T021 [P] [US1] `stopTurn` and `stopSession` in `packages/protocol/src/{api,wire}.ts`, `src/real/RealOrchestratorApi.ts`, `src/mock/index.ts` (the mock can leave a stop overdue)
- [X] T022 [US1] New `apps/client/src/features/sessions/transcript/TurnStrip.tsx`, placed between transcript and composer in `TranscriptView.tsx`; the interrupted `Marker` there; `turn.*` and `transcript.interrupted` in `apps/client/src/i18n/{en,pl}.json` (contracts/ui.md)
- [X] T023 [US1] Stopping a turn and the overdue notice in `docs/user-guide/web-client.md`; `session.halt` in `docs/user-guide/orchestrator-mode.md`

## Phase 4: User Story 2 - See and correct the messages that wait (P1)

**Goal**: the queue is visible and can be edited, removed and taken back.

**Independent Test**: spec.md US2.

### Tests

- [X] T024 [US2] Failing cases E2, E4, the edit part of E7 and the `edit_queued` part of E8 in `crates/micold-orchestrator/tests/orchestrator/ws_turn_queue.rs`, plus: `queue_edit_outdated` for an entry with pictures on a daemon before 134; `queued_taken` returns text and pictures; each request is `forbidden` to a reader; no log line carries message text or picture names; SC-004's 1 s bound in E2; a second save wins over the first; after a daemon restart the queue is shown again, on hold; and failing core tests in `crates/micold-core/src/platform/client_api/{messages,classify}.rs`: `Debug` of `queued_taken` prints lengths, never message text or picture names; `edit_queued`, `remove_queued` and `take_queued` need access write
- [X] T025 [P] [US2] Failing Jest tests in `apps/client/tests/features/sessions/transcript/queue.test.ts` for the edit and take-back state machines of data-model.md: *still queued* by id, and by count of equal entries (at least `equal`), in the same run and after new ids, with an equal entry listed before and not; no `gone` while the input is `null` or not `live`, on remount, `reset` or reconnect with an open edit; taken text goes after typed text
- [X] T026 [P] [US2] Failing Jest tests in `packages/protocol/tests/real/RealOrchestratorApi.test.ts` and `apps/client/tests/features/sessions/transcript/QueueCard.test.tsx`, `TranscriptView.test.tsx`, `Composer.test.tsx`: rows with text and picture names; edit, drop a picture, Save disabled when nothing is left, or for a terminal-only command with the reason; a change made elsewhere leaves the form as typed and the last save wins; take back blocked with a draft and the reason shown; **Remove** confirms; gone, rebased and failed notices keep the typed text; drafts survive a session switch and stay per session (FR-020); reader and disconnected; focus and live regions; `en` and `pl`
- [X] T027 [US2] Failing browser cases in `apps/client/e2e/turn-queue.spec.ts` (edit, remove, take back, the same push shown in both windows within 1 s, refused edit, reader; keyboard and 390 px) and in `apps/client/e2e/geometry.spec.ts` (contracts/ui.md *Height*: 20 waiting messages at 1280 and 390 px; the desk at 390 px and 667 px height with folded card, open card and overdue notice)

### Implementation

- [X] T028 [US2] The requests `edit_queued`, `remove_queued`, `take_queued` (access write) and the answer `queued_taken` with a redacted `Debug` in `crates/micold-core/src/platform/client_api/{messages,classify}.rs`, types regenerated; the three operations with `queue_refusal` in `crates/micold-orchestrator/src/fleet/directory.rs`, `src/platform/ws.rs` and `src/coordination/holds.rs` (`edit_queued` is `Some(Named::Session)`, the other two `None`)
- [X] T029 [P] [US2] `editQueued`, `removeQueued`, `takeQueued` and the refusal reasons in `packages/protocol/src/{api,wire}.ts`, `src/real/RealOrchestratorApi.ts`, `src/mock/index.ts` and `apps/client/src/platform/api/errors.ts`
- [X] T030 [US2] New `apps/client/src/features/sessions/transcript/queue.ts` (pure state machines) and `composerDraft.ts` (the composer's two draft keys, used by `Composer.tsx` too)
- [X] T031 [US2] Move the picture chip row of `apps/client/src/features/sessions/transcript/Composer.tsx` into `PictureChips.tsx`; add `autoFocus` to `apps/client/src/ui/AppTextField.tsx`
- [X] T032 [US2] New `apps/client/src/features/sessions/transcript/QueueCard.tsx` and `QueuedEdit.tsx`, placed above the turn strip in `TranscriptView.tsx`; the terminal-only check reuses `terminalOnlyOf` of `commands.ts`; `QUEUE_MAX_HEIGHT` = 200, `DESK_CHAT_HEIGHT` kept at 304, the heights a turn and a queue add to it, with their comment, in `apps/client/src/theme/layout.ts`; folded when `tight`; the list wrapper has `flexShrink: 1, minHeight: 0` and the transcript's floors stay (contracts/ui.md *Height*); `queue.*` in `apps/client/src/i18n/{en,pl}.json`
- [X] T033 [US2] The queue, edit, take back and remove in `docs/user-guide/web-client.md`, and under *As a viewer* that the queue shows without controls

## Phase 5: User Story 3 - Release a queue that is on hold (P2)

**Goal**: a held queue says so and can be released.

**Independent Test**: spec.md US3.

### Tests

- [X] T034 [US3] Failing cases E3, the release part of E7 and `release_queue` in E8 (`on_hold` / `waits_for_room`; `remove_queued` still works) in `crates/micold-orchestrator/tests/orchestrator/ws_turn_queue.rs`, plus: `ok` when nothing was held; `forbidden` to a reader; and a failing test in `crates/micold-core/src/platform/client_api/classify.rs`: `release_queue` needs access write. E8 is in `crates/micold-orchestrator/tests/hold_and_first.rs`, whose rig has a held worker
- [X] T035 [P] [US3] Failing Jest tests in `apps/client/tests/features/sessions/transcript/QueueCard.test.tsx` and `queue.test.ts`, and `packages/protocol/tests/real/RealOrchestratorApi.test.ts`: on hold when `hold` or `not_running`; **Send queued** only when held, not empty and running; the stopped-agent sentence; reader sentences of contracts/ui.md; **Send queued** disabled unless connected and `live` (a reader has no control, connected or not); a failed release is reported and the queue kept
- [X] T036 [US3] Failing browser cases in `apps/client/e2e/turn-queue.spec.ts`: held queue, **Send queued**, the same push after the release shown in both windows, the stopped-agent sentence, keyboard and 390 px

### Implementation

- [X] T037 [US3] The request `release_queue` (access write) in `crates/micold-core/src/platform/client_api/{messages,classify}.rs`, types regenerated; its operation in `crates/micold-orchestrator/src/fleet/directory.rs`, `src/platform/ws.rs`, `src/coordination/holds.rs`; `releaseQueue` in `packages/protocol/src/{api,wire}.ts`, `src/real/RealOrchestratorApi.ts`, `src/mock/index.ts`
- [X] T038 [US3] Hold wording and **Send queued**, disabled unless connected and `live`, in `apps/client/src/features/sessions/transcript/{queue.ts,QueueCard.tsx}` and `apps/client/src/i18n/{en,pl}.json`
- [X] T039 [US3] The hold, **Send queued** and the queue after a restart in `docs/user-guide/web-client.md`

## Phase 6: User Story 4 - Read a permission request in full (P2)

**Goal**: a cut permission input can be read to its end before answering.

**Independent Test**: spec.md US4.

### Tests

- [X] T040 [US4] Failing case E5 (input of 1 MB) in `crates/micold-orchestrator/tests/orchestrator/ws_turn_queue.rs`, plus: no log line carries the permission input; and failing core tests in `crates/micold-core/src/platform/client_api/{messages,classify}.rs`: `Debug` of `permission_input` prints its length, never the input; `read_permission_input` needs access follow
- [X] T041 [P] [US4] Failing Jest tests in `packages/protocol/tests/real/RealOrchestratorApi.test.ts` and `apps/client/tests/features/sessions/transcript/PermissionCard.test.tsx`: caption and **Show all of it** only when `input_truncated`, unresolved and not a question; loading, shown, closed, failed with **Try again**; closing keeps the answers and the typed note and gives focus back; a reader may open it; **Show all of it** and **Try again** disabled unless connected and `live`, for a reader too; `en` and `pl`
- [X] T042 [US4] Failing browser cases in `apps/client/e2e/turn-queue.spec.ts`: a 1 MB input read to its last character, the note kept after closing, answered elsewhere, a reader, keyboard and 390 px

### Implementation

- [X] T043 [US4] The request `read_permission_input` (access follow) and the answer `permission_input` with a redacted `Debug` in `crates/micold-core/src/platform/client_api/{messages,classify}.rs`, types regenerated; its operation (refusal → `prompt_closed`) in `crates/micold-orchestrator/src/fleet/directory.rs`, `src/platform/ws.rs`, `src/coordination/holds.rs` (`None`); `readPermissionInput` in `packages/protocol/src/{api,wire}.ts`, `src/real/RealOrchestratorApi.ts`, `src/mock/index.ts`
- [X] T044 [US4] `readOnly` and `maxHeight` in `apps/client/src/ui/AppTextField.tsx`; new `apps/client/src/features/sessions/transcript/FullInputDialog.tsx`, opened from `PermissionCard.tsx`; **Show all of it** and **Try again** disabled unless connected and `live`; `permission.*` in `apps/client/src/i18n/{en,pl}.json`
- [X] T045 [US4] Opening a cut permission request in `docs/user-guide/web-client.md`

## Phase 7: Across the stories

- [ ] T046 (Chromium done; Firefox and WebKit are left to CI, which runs the changed specs in all three once the pull request is ready; tick then) Run `apps/client/e2e/turn-queue.spec.ts` and `geometry.spec.ts` on the three engines and check that every acceptance scenario of spec.md has a case there or in a Jest or Rust task above; add the missing ones to `turn-queue.spec.ts` (SC-007)
- [X] T047 Add the new states to `apps/client/e2e/visual/screens.ts`; fix what T046 and the screenshots find under `apps/client/src/features/sessions/transcript/` and `apps/client/src/theme/layout.ts`; if 667 px height cannot hold a state of contracts/ui.md *Height*, narrow spec.md and plan.md as that section says
- [X] T048 Run quickstart.md §A and §B (`specs/3001-web-stop-turn-queue/quickstart.md`) and the `ui-review` skill; fix its findings under `apps/client/src`

## Dependencies & Execution Order

Browser cases of a story fail before its implementation. Phase 1 → 2 → 3 (US1) → 4 (US2) → 5 (US3) → 6 (US4) → 7. US3 needs US2's queue card. US4 needs only Phase 2; it comes last by
priority. Tests of a phase come before its implementation.

A browser case with two windows shows the same mock push in both, as each mock page has its own backend; E2, E3 and T016 prove
that a change reaches another window.

**Parallel**: in Phase 2, T002 and T003; in each story, its Jest tasks marked [P] beside its Rust tests; T029 beside T030.

## Implementation Strategy

US1 is the MVP, but it does not ship alone: a stop puts waiting messages on hold, and without US2 and US3 the user could not see
or send them (plan.md *Complexity Tracking*). All phases ship in one pull request.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Stop a turn, edit the queue, read a cut request 🎯 MVP

- **Tasks**: T001–T048
- **Deliverable**: in the web client a user stops a running turn, sees, edits, removes, takes back and releases waiting messages, and reads a cut permission request in full.
- **Satisfies**: US1 to US4, all acceptance scenarios; FR-001 to FR-024; SC-001 to SC-007
- **Verify**: `scripts/dev/build-lock.sh cargo test -p micold-orchestrator --test orchestrator ws_turn_queue`, then `pnpm --filter @micold/client web:export:mock && pnpm --filter @micold/client e2e turn-queue geometry` (quickstart.md §A)
- **Depends on**: —
- **Tier**: full
