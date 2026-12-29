# Tasks: "Send now" for messages waiting for a busy worker

**Input**: `specs/3218-send-now/`: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md),
[data-model.md](data-model.md), [contracts/](contracts/), [quickstart.md](quickstart.md)

**Tests**: mandatory (Constitution I). Each test task comes before the code it proves and is seen to fail first.

**Format**: `[ID] [P?] [Story] Description`. `[P]`: another file, no dependency on an unfinished task.

**Waiting tasks**: a task marked **WAITING** depends on the open escalation in `autopilot.yml`: how a handed-over
message behaves when it has just opened its own turn and no receipt has been seen (an agent without receipts, or a
process's first turn). Do not start it before the answer. **A** defines a state for it; **B** drops the state and
counts the message received once written. The tasks name both and choose neither.

Story phases follow the milestones: the service side of US1, US2 and US4 first, then their view, then US3.

## Phase 1: Foundational (core types and the wire)

No Setup phase: no new dependency, crate or directory.

- [ ] T001 [P] Tests in `crates/micold-core/src/sessions/structured/receipt.rs` and `user_message.rs`, with the line bytes pinned in `crates/micold-core/tests/structured_golden.rs`: a `command_lifecycle` line parses to `Receipt { uuid, state }` with states `Queued`, `Started`, `Completed`, `Cancelled`, `Other` (an unknown state is `Other`); the user line carries `"uuid"` after the existing keys
- [ ] T002 Implement `Receipt` in the new `crates/micold-core/src/sessions/structured/receipt.rs` and the `uuid` argument of `encode_user_message` in `user_message.rs`
- [ ] T003 Tests for the wire of `send_now`: `crates/micold-core/tests/protocol_roundtrip.rs` and `schema_hash.rs`, and the tests of `crates/micold-core/src/platform/client_api/{messages,classify,session_input,content}.rs`: `ClientMsg::SendNow { req, session, entries: Vec<QueueEntryId> }`; `StructuredInput.handed: Option<Vec<HandedSummary>>`, defaulted (an older daemon's is `None`); `HandedSummary { id, text, attachments, when: next_pause | turn_end }`; `send_now` with `entries` not empty, `Access::Write`; refusal reasons `needs_turn_end`, `session_held`, `send_now_outdated` and the existing `queue_gone`, `not_running`; `QueuedView.between_turns` and `QueuedSummary.unsure` / `QueuedView.unsure`, defaulted and left out when false (all wire changes of protocol 141 are here, except what T013 and T014 may add under answer A); `Debug` of `HandedView` prints lengths only
- [ ] T004 Implement them in `crates/micold-core/src/platform/protocol/{messages,version}.rs` (`PROTOCOL_VERSION` 141, `MIN_COMPATIBLE_PROTOCOL_VERSION` stays 97) and `crates/micold-core/src/platform/client_api/{messages,classify,session_input,content}.rs`; `CAP_SEND_NOW = "send-now/1"` in `crates/micold-core/src/coordination/work_order.rs`; regenerate `packages/protocol/src/generated/client-api.ts` and keep the TypeScript type check green

## Phase 2: US1, send one waiting message now (P1), service side

**Goal**: `send_now` over `/api/ws` delivers one waiting message at the worker's next pause.
**Independent test**: N1 in `ws_send_now.rs`.

- [ ] T005 [US1] Unit tests in `crates/micold-core/src/sessions/structured/input.rs` and `turn.rs` for the `send now`, `step` and `started` rows of data-model.md: `Kept` at the end of `handed`; turn idle delivers the first `Kept`, on hold or not; turn open writes each leading `Kept` only with `receipts` known, no interrupt asked and not a slash command (first non-blank character `/`); a slash command alone is refused `needs_turn_end`; a waiting message goes out only while `handed` is empty; `started` leaves `handed` with the `UserSent` note taken at the write; a `result` with written hand-overs left opens the first one's turn in the same step; a repeat of an entry in `handed` or among the last 64 `received` is `ok`; with `handed` empty today's rules hold; a message with pictures, or pictures only, is handed over with them unchanged
- [ ] T006 [US1] Implement them in `crates/micold-core/src/sessions/structured/input.rs` (`HandedMessage { id, message, queued_by, number: u64, at: Kept | Written(TurnId) }`, `handed`, `received`, `send_now`, `step` in place of `pump`, `snapshot(receipts)` computing `when`) and `turn.rs` (`written`); in `crates/micold-core/tests/structured_input.rs` only the `pump` helper moves to `step`, its assertions stay as the FR-024 proof
- [ ] T007 [US1] Probe the real CLI, as research did, for the order of `queued`, `started` and the answer on a message that opens a turn, and record it as S-15 in `specs/3218-send-now/research.md`
- [ ] T008 [US1] Fake CLI mode that answers as research S-1, S-5 and S-8 recorded (`command_lifecycle` lines, a held command) in `crates/micold-daemon/tests/support/structured.rs` (`fake_stream_cli`), then failing tests in `crates/micold-daemon/tests/structured_input.rs`: **Send now** during a command is written and received once, in the same turn; pressed before the first receipt line it is written when that line arrives; without the mode nothing is written during a turn; write order; no new `model` or `effort` line before a hand-over; a receipt line is not in the history; pictures, also without text, reach stdin unchanged; `send_now` is refused `session_held` and `not_running`
- [ ] T009 [US1] Implement in `crates/micold-daemon/src/sessions/structured/backend.rs` (a new `uuid` per write, receipts in a line's outcome), `sessions/structured.rs` (`write_hand_over` after the message before it was written or failed; the reader emits `UserSent` among the events on `started`; the process's `receipts` flag) and `platform/{state,server}.rs` (`send_now`, `step` at the end of every lock section, nothing while `Queues::held`, dispatch, push to every window); announce `CAP_SEND_NOW` in `crates/micold-daemon/src/fleet/orchestrator_link/mod.rs`, with a test there that it is announced
- [ ] T010 [US1] Failing cases N1, N5 and N7 of plan.md *Test strategy* in the new `crates/micold-orchestrator/tests/orchestrator/ws_send_now.rs` (registered in `main.rs`), with reader `forbidden`, terminal `not_structured` and `send_now_outdated` for a daemon without `send-now/1`
- [ ] T011 [US1] Implement in `crates/micold-orchestrator/src/fleet/directory.rs` (the operation and the capability check), `coordination/holds.rs` (`wakes()` names the session; `on_hold`, `waits_for_room` as for `send_prompt`), `sessions/transcript.rs` (`handed` in `input_of`) and `platform/ws.rs` (dispatch)
- [ ] T012 [US1] **WAITING** Apply the answer to the escalation to `specs/3218-send-now/spec.md` (A: FR-011 and the state; B: FR-017 and the assumption name the exception), `data-model.md` (the turn-opener rows), `research.md` R2, `contracts/{ui,client-api}.md` and `plan.md` (design and test strategy); one scoped review of the change
- [ ] T013 [US1] **WAITING** (on T012) Failing tests in `crates/micold-core/src/sessions/structured/input.rs`, `turn.rs` and `crates/micold-daemon/tests/structured_input.rs` for a hand-over that opens a turn while no receipt has been seen. A: it leaves `handed` as received at the first event of the agent's answer or at the turn's `result`, its note before that event; a process that ends first, also on its first turn before any receipt, returns it as `unsure`. The view must tell this hand-over apart to read "The worker receives this next.", so A also tests a new value of `HandedSummary.when` / `HandedView.when` in the round-trip and schema tests (`crates/micold-core/tests/protocol_roundtrip.rs`, `schema_hash.rs`). B: it is received once written, nothing returns and the wire is unchanged
- [ ] T014 [US1] **WAITING** (on T013) Implement the answered rule in `crates/micold-core/src/sessions/structured/{input,turn}.rs` and `crates/micold-daemon/src/sessions/structured.rs`; under A also the new `when` value in `crates/micold-core/src/platform/protocol/messages.rs` and `platform/client_api/session_input.rs`, with `packages/protocol/src/generated/client-api.ts` regenerated

## Phase 3: US2, send all waiting messages now (P1), service side

**Goal**: one `send_now` with several entries hands all of them over in the queue's order.
**Independent test**: N2 and N4.

- [ ] T015 [US2] Unit tests in `crates/micold-core/src/sessions/structured/input.rs` and `turn.rs`: one step for the whole list, in the queue's order whatever the list's; gone entries and slash commands are skipped, `queue_gone` only when every one is gone; the hold ends with an emptied queue; with no turn open the first starts a turn and the others follow; a `result` with several written left opens one turn and later `started` only leave the list; a message sent afterwards waits; then implement
- [ ] T016 [US2] Cases N2, N3 and N4 in `crates/micold-orchestrator/tests/orchestrator/ws_send_now.rs`, with what they need in `crates/micold-daemon/src/sessions/structured.rs`

## Phase 4: US4, never lost and never repeated (P2), service side (part of M1)

**Goal**: a hand-over that cannot be confirmed comes back on hold and marked, over process end and service restart.
**Independent test**: N6 and N8.

- [ ] T017 [US4] Unit tests in `crates/micold-core/src/sessions/structured/input.rs`, `turn.rs` and `saved_queue.rs` for data-model.md's **Returns**: process end or start, `cancelled` (two in a row), a failed write and a retry, and, receipts known, an opened turn that ended without `started`; returned entries are `unsure`, on hold, at the head in hand-over order; a late `started` removes an unedited one; an edit clears `unsure` and keeps `returned`; `SavedQueue` writes version 1 with no `unsure` entry and version 2 otherwise, and reads both
- [ ] T018 [US4] Implement them in `crates/micold-core/src/sessions/structured/{input,turn,saved_queue}.rs`, with `QueuedMessage.unsure` and `returned`, shown through the `unsure` fields of T004
- [ ] T019 [US4] Failing tests in `crates/micold-daemon/tests/structured_input.rs` and `structured_input_saved.rs` (process end, restart brings the messages back marked, `cancelled`, failed write), and in the tests of `crates/micold-core/src/platform/client_api/content.rs` (a message received between **Stop** and the turn's end keeps the interrupted mark); then implement in `crates/micold-daemon/src/sessions/input_queues.rs`, `sessions/structured.rs`, `platform/state.rs` and `content.rs` (`Transcriber` no longer clears the mark at `UserSent`)
- [ ] T020 [US4] Cases N6 and N8 in `crates/micold-orchestrator/tests/orchestrator/ws_send_now.rs` (the process ends; **Stop** delivers once after the turn and holds the rest; a held worker refuses `send_now`)

## Phase 5: US1, US2 and US4 in the web client

**Goal**: **Send now**, **Send all now**, the handed-over group and the "may not have received" mark, per contracts/ui.md.
**Independent test**: `send_now_e2e.rs` with `send-now.spec.ts`.

- [ ] T021 [US1] Mockups of the queue card's states (wide, 390 px, light, dark) in `specs/3218-send-now/mockups/`, planned with the `ui-design` skill against contracts/ui.md
- [ ] T022 [P] [US1] Jest tests in `packages/protocol/tests/queue.test.ts` for `send_now`, its refusals and `handed` absent and present; then `sendNow` in `packages/protocol/src/api.ts`, `real/RealOrchestratorApi.ts` and `mock/index.ts`
- [ ] T023 [P] [US1] Jest tests in `apps/client/tests/ui/kit.test.tsx` for `disabledReason` and an item `divider`; then add both to `apps/client/src/ui/OverflowMenu.tsx` and `AppMenu.tsx`
- [ ] T024 [US1] Jest tests in `apps/client/tests/features/sessions/transcript/queue.test.ts`: which controls a row offers (turn open or on hold; reader, disconnected, older daemon, open edit, slash command) and which sentence a handed-over message shows (current command, next pause, stop asked or no turn, `turn_end`); then implement in `apps/client/src/features/sessions/transcript/queue.ts` and the new refusal reasons in `apps/client/src/platform/api/errors.ts`
- [ ] T025 [US1] Jest tests in `apps/client/tests/features/sessions/transcript/QueueCard.test.tsx` and `TranscriptView.test.tsx` for every row of contracts/ui.md: **Send now**, the handed-over group, narrow and folded cards, disabled states, the refusal notice, focus and the live region; then implement in `QueueCard.tsx`, the new `HandedOver.tsx` and `TranscriptView.tsx`, with the texts in `apps/client/src/i18n/{en,pl}.json`
- [ ] T026 [US2] Jest tests in `QueueCard.test.tsx` for **Send all now** (turn open and two or more waiting; button style; disabled with `queue.editBusy` and for its own request) and the handed-over-only title; then implement in `apps/client/src/features/sessions/transcript/QueueCard.tsx` and `i18n/{en,pl}.json`
- [ ] T027 [US4] Jest tests in `QueueCard.test.tsx` for the `unsure` icon and sentence and the hold hint; then implement in `apps/client/src/features/sessions/transcript/QueueCard.tsx` and `i18n/{en,pl}.json`
- [ ] T028 [US4] **WAITING** (on T012) The turn-opening hand-over in the view. A: the value T014 put on the wire reads "The worker receives this next."; Jest test in `apps/client/tests/features/sessions/transcript/queue.test.ts`, then `apps/client/src/features/sessions/transcript/queue.ts`. B: it never shows as handed over; no code, tick with a note
- [ ] T029 [US1] Playwright stories of US1, US2 and US4 by keyboard, at 390 px and wide, in the new `apps/client/e2e/send-now.spec.ts`; the list scrolls inside the card in `geometry.spec.ts` and `desk.spec.ts`; screenshots light and dark in `e2e/visual/screens.ts`
- [ ] T030 [US1] Browser-to-daemon test `crates/micold-orchestrator/tests/orchestrator/send_now_e2e.rs` starting the `real orchestrator` part of `apps/client/e2e/send-now.spec.ts`: press, command's end, the message once in the transcript and once on stdin (FR-027); add `send-now` to `testMatch` in `apps/client/playwright.real.config.ts`
- [ ] T031 [US1] **Send now**, **Send all now**, when a message is received and what becomes of it when the worker stops, in `docs/user-guide/web-client.md`, *Structured agent sessions*

## Phase 6: US3, interrupt the worker and send now (P2), all layers

**Goal**: a confirmed **Interrupt and send now** cancels the running command and the worker gets the message next.
**Independent test**: N9 and its Playwright story.

- [ ] T032 [US3] Tests in `crates/micold-core/tests/protocol_roundtrip.rs`, `schema_hash.rs` and `platform/client_api/{classify,session_input}.rs`: `InterruptAndSend { req, session, turn, entry }`, protocol 142, `CAP_INTERRUPT_AND_SEND = "send-now/2"`, `StructuredInput.interrupt_and_send: bool` defaulted and left out of the view when false, refusal `turn_ended`, `Access::Write`; then implement in `crates/micold-core/src/platform/protocol/{messages,version}.rs`, `coordination/work_order.rs`, `platform/client_api/` and `packages/protocol/src/generated/client-api.ts`
- [ ] T033 [US3] Unit tests in `crates/micold-core/src/sessions/structured/input.rs`: check order hold, turn, entry; a refusal changes nothing; a waiting entry, slash command included, goes to the end of `handed`; a handed one needs only the interrupt; what waits goes on hold; nothing is written while the interrupt is pending; an interrupt already asked only moves; a received entry is `queue_gone`; then implement
- [ ] T034 [US3] Daemon tests in `crates/micold-daemon/tests/structured_input.rs`, with the fake CLI doing research's *Remaining race* (the state settles, the turn is marked interrupted, nothing lost or repeated) and an overdue interrupt (the message stays `Kept`); then `interrupt_and_send` in `crates/micold-daemon/src/platform/{state,server}.rs`, one lock section, and `write_interrupt` accepting `written >= turn` in `sessions/structured.rs`; announce `CAP_INTERRUPT_AND_SEND` in `fleet/orchestrator_link/mod.rs`, with its test
- [ ] T035 [US3] Case N9 in `crates/micold-orchestrator/tests/orchestrator/ws_send_now.rs`; then `crates/micold-orchestrator/src/fleet/directory.rs` (`send-now/2`, with `send_now_outdated` for a daemon without it), `coordination/holds.rs` and `platform/ws.rs`
- [ ] T036 [US3] Jest tests in `packages/protocol/tests/queue.test.ts`, `apps/client/tests/features/sessions/transcript/{queue.test.ts,QueueCard.test.tsx,TranscriptView.test.tsx}`; then `interruptAndSend` in `packages/protocol/src/{api.ts,real/RealOrchestratorApi.ts,mock/index.ts}` and the `⋮` item and `ConfirmDialog` of contracts/ui.md in `apps/client/src/features/sessions/transcript/{queue.ts,QueueCard.tsx,HandedOver.tsx,TranscriptView.tsx}`, `platform/api/errors.ts` and `i18n/{en,pl}.json`
- [ ] T037 [US3] **WAITING** (on T012) **Interrupt and send now** and the turn-opening hand-over. A: the item is not offered on it, and `interrupt_and_send` naming it succeeds without interrupting; one daemon test in `crates/micold-daemon/tests/structured_input.rs` and one client test in `apps/client/tests/features/sessions/transcript/queue.test.ts`, then `crates/micold-core/src/sessions/structured/input.rs` and `apps/client/src/features/sessions/transcript/queue.ts`. B: the entry is already received, so the request is `queue_gone` as for any received one; no code, tick with a note
- [ ] T038 [US3] Playwright story of US3 in `apps/client/e2e/send-now.spec.ts` (warning, cancel changes nothing, confirm, turn already ended) and the dialog's screenshots in `e2e/visual/screens.ts`
- [ ] T039 [US3] **Interrupt and send now** and its warning in `docs/user-guide/web-client.md`

## Phase 7: Polish (no code; the close unit)

- [ ] T040 Run [quickstart.md](quickstart.md) §B by hand with the real Claude Code, including step 6 (the receipt comes before the answer), and record the result in `specs/3218-send-now/quickstart.md`

## Dependencies & Execution Order

- T001 to T004, then Phase 2, Phase 3, Phase 4, Phase 5, Phase 6 in that order. Tasks within a phase run in ID order.
- T012 needs the escalation's answer. T013, T014, T028 and T037 need T012.
- Parallel: T001 beside T003; T022 and T023 beside each other. Elsewhere the tasks share `input.rs`, `state.rs` or `QueueCard.tsx`.

## Implementation Strategy

MVP is US1 as a user sees it, which ends with M2. M1 puts the service on `main` with no control that reaches it.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Deliver at the next pause, never lost (service) 🎯 MVP

- **Tasks**: T001–T020
- **Deliverable**: a `send_now` request on `/api/ws` delivers waiting messages to a busy worker at its next pause, once; one it cannot confirm comes back on hold and marked.
- **Satisfies**: US1, US2 and US4 acceptance scenarios, service side; FR-002 to FR-010, FR-016 to FR-019, FR-021 to FR-024, FR-028
- **Verify**: `scripts/dev/build-lock.sh cargo test -p micold-orchestrator ws_send_now` (N1 to N8) and `scripts/dev/build-lock.sh cargo test -p micold-daemon --test structured_input --test structured_input_saved`
- **Depends on**: —; T012 to T014 wait on the escalation's answer
- **Tier**: full

No client control reaches `send_now` until M2. Larger than the split threshold, and kept whole: the daemon announces `send-now/1`, so a part without US4 would let a client of a later milestone lose messages on it. The PR needs the `docs-not-needed` label.

### M2 — Send now and Send all now in the web client

- **Tasks**: T021–T031
- **Deliverable**: a user presses **Send now** or **Send all now** on the queue card and sees the message handed over, then in the transcript.
- **Satisfies**: US1, US2 and US4 acceptance scenarios; FR-001, FR-006, FR-009, FR-020, FR-025 to FR-027
- **Verify**: `scripts/dev/build-lock.sh cargo test -p micold-orchestrator send_now_e2e` and `apps/client/e2e/send-now.spec.ts`
- **Depends on**: M1; T028 waits on T012
- **Tier**: full

Run with the `run-e2e` label.

### M3 — Interrupt and send now

- **Tasks**: T032–T039
- **Deliverable**: a user confirms **Interrupt and send now**, the running command is cancelled and the worker answers the message.
- **Satisfies**: US3 acceptance scenarios 1–6; FR-011 to FR-015, FR-027
- **Verify**: N9 and the US3 story of `send-now.spec.ts`
- **Depends on**: M2; T037 waits on T012
- **Tier**: full

Run with the `run-e2e` label. T040 is left to the close unit.
