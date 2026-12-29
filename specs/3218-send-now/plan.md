# Implementation Plan: "Send now" for messages waiting for a busy worker

**Branch**: `task-9fd9bc69` | **Date**: 2026-12-29 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/3218-send-now/spec.md`

## Summary

Claude Code takes a user message during a turn, gives it to the model when the running command returns, and reports that with a
`command_lifecycle` line (research S-1). The daemon never uses this today: it writes one message per turn. This plan:

1. adds a second list, `handed`, before the queue of a session: messages sent now and not yet received;
2. writes them to the CLI during a turn, when the CLI is known to report the receipt, and otherwise as soon as the turn ends;
3. puts a message in the transcript when its receipt arrives, and back in the queue, on hold and marked, when the process ends first;
4. adds two requests, `send_now` and `interrupt_and_send`, from the client through the orchestrator to the daemon;
5. adds the controls and the handed-over group to the queue card.

Three milestones, each one pull request (*Delivery*).

## Technical Context

**Language/Version**: Rust (the workspace's toolchain); TypeScript with React Native Web for the client

**Primary Dependencies**: what the crates and the client use today; no new one (`uuid` is already a dependency of core and daemon)

**Storage**: the daemon's `.queue` file gets a version 2 with one flag per message (research R7)

**Testing**: `cargo test` (core, daemon, orchestrator with real daemons over sockets), Jest, Playwright on three engines against the
mock, and one Playwright spec against a real orchestrator and daemon (`playwright.real.config.ts`)

**Target Platform**: daemons and orchestrator on Linux in pods; web client in current Chromium, Firefox and Safari

**Project Type**: Rust workspace `crates/`, client in `apps/client`, API types in `packages/protocol`

**Performance Goals**: handed over and received shown in every window within 1 s (SC-005; pushed, never polled)

**Constraints**: daemons of protocol 97 to 140 stay linked; an older one gets no new message and its queue works as today (FR-022)

**Scale/Scope**: any number of waiting messages in one press; per message the existing limits (20 pictures, 9 MiB)

## Constitution Check

| Principle | Before research | After design |
|---|---|---|
| I. Test-First | PASS: each rule starts with a failing test | PASS: *Test strategy*; every milestone has a test over real sockets, M2 one from the browser |
| II. Multi-Session | PASS: queue and turn are per session | PASS: every request names its session; N7 runs two |
| III. Worktrees | PASS: none touched | PASS |
| IV. Kubernetes, user-owned data | PASS: no new runtime or store | PASS: state stays in the daemon's files; no message text in a log (*Privacy*) |
| V. TypeScript client, Rust core | PASS: types generated from Rust | PASS: a handed-over message is another type than a waiting one, so it cannot be edited; all texts in i18n |
| VI. Browsers | PASS: no browser-specific code | PASS: the Playwright specs run on three engines |
| VII. Documentation | PASS: guide in the same pull request | PASS: *Documentation* |
| VIII. Reusable components | PASS: from the kit | PASS: `OverflowMenu` gains `disabledReason` and an item `divider`; no new widget |
| IX. Domain layout | PASS: under `sessions` | PASS: the rules are a step function in core; the entry points translate |

## Project Structure

### Documentation (this feature)

```text
specs/3218-send-now/
├── spec.md  plan.md  research.md  data-model.md  quickstart.md
├── contracts/client-api.md    # /api/ws requests, refusals, view; the daemon wire
├── contracts/ui.md            # the card: layout, states, texts, rule anchors
├── mockups/                   # made by M2's first client task, before the code
└── tasks.md                   # tasks unit
```

### Source code

Files exist unless marked new.

```text
crates/micold-core/src/
├── coordination/work_order.rs                # CAP_SEND_NOW = "send-now/1" (M1), CAP_INTERRUPT_AND_SEND = "send-now/2" (M3)
├── sessions/structured/
│   ├── input.rs                              # `handed`, send_now, interrupt_and_send, step, received
│   ├── turn.rs                               # written hand-overs; the turn the CLI starts by itself
│   ├── user_message.rs                       # `uuid` in the line
│   ├── receipt.rs                            # new: Receipt, from a `command_lifecycle` line
│   └── saved_queue.rs                        # version 2
├── platform/protocol/{messages,version}.rs   # SendNow, InterruptAndSend, StructuredInput.handed; protocol 141 (M1), 142 (M3)
└── platform/client_api/{session_input,messages,classify,content}.rs
crates/micold-daemon/src/
├── sessions/structured/backend.rs            # `uuid` to encode_user_message; receipts in a line's outcome
├── sessions/structured.rs                    # write_hand_over, reader, write_interrupt's check
├── sessions/input_queues.rs                  # snapshot and restore of the marked messages
├── fleet/orchestrator_link/mod.rs            # announces send-now/1 (M1), send-now/2 (M3)
└── platform/{state,server}.rs                # send_now, interrupt_and_send, receipts; dispatch
crates/micold-orchestrator/src/
├── fleet/directory.rs                        # both operations; the capability check
├── coordination/holds.rs                     # wakes() for both
├── sessions/transcript.rs                    # `handed` in input_of
└── platform/ws.rs                            # dispatch
crates/micold-orchestrator/tests/orchestrator/ws_send_now.rs       # new: N1 to N9
crates/micold-orchestrator/tests/orchestrator/send_now_e2e.rs      # new: starts the browser spec
packages/protocol/src/{api.ts,real/RealOrchestratorApi.ts,mock/index.ts,generated/client-api.ts}
apps/client/src/
├── features/sessions/transcript/{QueueCard.tsx,queue.ts,TranscriptView.tsx}
├── features/sessions/transcript/HandedOver.tsx                    # new: the group of handed-over messages
├── ui/ (OverflowMenu, AppMenu)               # `disabledReason`, `divider`
├── platform/api/errors.ts                    # new refusal reasons
└── i18n/{en,pl}.json
apps/client/playwright.real.config.ts         # testMatch gains send-now
apps/client/e2e/send-now.spec.ts              # new; geometry.spec.ts, desk.spec.ts, visual/screens.ts extended
docs/user-guide/web-client.md
```

**Structure Decision**: the feature extends the `sessions` domain where the queue already is.

## Design

### The two lists and the step (FR-001 to FR-005, FR-008 to FR-010, FR-013, FR-024)

[data-model.md](data-model.md) has the fields and transitions. `SessionInput` owns the rules; the daemon calls it under its state lock,
as today. `SessionInput::step(turn, receipts)` replaces `pump` at the end of every lock section and returns what to write:

- turn idle: the first `Kept` entry of `handed` as the next turn, on hold or not; with `handed` empty, the queue's head as today;
- turn open, no interrupt asked, `receipts` true: each leading `Kept` entry that is not a slash command, as a hand-over;
- nothing otherwise. `DaemonState::pump_locked` still returns nothing while the service holds the sessions back (`Queues::held`).

A waiting message goes out only when `handed` is empty, also through `submit`. With the feature unused, `handed` is always empty
and the rules are today's (FR-024).

### Writing during a turn, and the receipt (FR-002, FR-004, FR-006, FR-007, FR-016)

- `encode_user_message` takes a `uuid`; the daemon makes a new one for every write, because the CLI drops a repeated one (S-13).
- `StructuredBackend::on_line` returns receipts beside events. A `command_lifecycle` line is a receipt and no event any more, so it is
  not in the history. The first one in a process sets `receipts` for that process (R2) and is reported to the daemon state, which runs the
  step and tells every window: a message sent now before it is written at once. ACP never sets it.
- `StructuredSession::write_hand_over` waits until the message before it was written or failed, then writes under the stdin mutex. It
  writes no deferred model or effort: those go out before the next turn, as today (#943 FR-015).
- On `started`, the reader emits `UserSent` in its place among the events and reports the entry to the daemon state, which removes it
  from `handed` and tells every window. A handed-over message that opens a turn follows the same rule; the write alone never receives it,
  because a process's first receipt line can only come after its first write. While no receipt has been seen, it leaves `handed` as
  received at the first event of the agent's answer or at the turn's `result`, its note put before that event. Assumption, not probed for a message that
  opens a turn (S-1 probed messages written during a command): a receipt-giving CLI sends `queued` and `started` before any answer, so
  there it waits for `started`. A probe of the real CLI in M1 (research S-15) and the live check in quickstart confirm the order. A process that ends first returns it as `unsure` (FR-017). A message that was never sent now keeps today's note, and its
  `started` is ignored.
- Until it is received, a hand-over whose turn is the open one is shown as `when: next` and cannot be interrupted for
  itself (FR-011; data-model.md *View types*).
- `TurnState` keeps the prepared `UserSent` note with each written entry, so a late receipt shows what the worker got, not a later edit.
- `content::Transcriber` no longer clears the interrupted mark at `UserSent`: a message received between **Stop** and the end of the
  turn would lose it. Every `Result` and `TurnEndedWithoutResult` already takes the mark.

### The turn the CLI starts by itself (FR-003, FR-028; R5)

`TurnState` knows the written hand-overs in order. A `result` with some left opens the first one's turn in the same section that ends
the old one, so no waiting message is sent beside it. With receipts known, an entry that opened the ending turn and never `started`
returns instead, and the first other one's turn opens. Others that `started` in that turn only leave the list. The activity stays
"working", and a deferred model waits for the next turn end. A `cancelled` hand-over returns to the queue as in FR-017, and a turn opened
for it alone closes.

### Interrupt and send now (FR-011 to FR-015)

`DaemonState::interrupt_and_send(session, turn, entry)` is one lock section: the service's hold, then the turn, then the entry are
checked; an entry that is the named turn's own and not received is `ok` with nothing done (FR-011); a waiting entry moves to the end of `handed`; the interrupt is asked as `ask_interrupt` does, which holds what still waits; the
request is written off the lock. The step writes nothing while the interrupt is pending, so the interrupted turn cannot take the message (R4). A refusal changes
nothing. When the interrupt was already asked, only the move happens. After an overdue interrupt the message stays `Kept`.

`write_interrupt` accepts `written >= turn` instead of equality, since a hand-over is written after the turn's own message.

**Known limit** (R4, *Remaining race*): an interrupt written in the moment between the CLI ending a turn and the daemon reading that
`result` can reach the turn that the CLI started for a written hand-over. The daemon cannot see it. No message is lost or repeated: that
message is in the transcript and its turn is marked interrupted. FR-014 names this exception; a daemon test makes the fake CLI do it and
checks that the state settles.

### Stop, process end, restart (FR-017, FR-018, FR-028)

**Stop** is unchanged; the step then keeps `handed` until the turn ends. On process end and start, `handed` returns to the queue's head
in order, on hold, each marked `unsure`. A receipt read after that, from the old process's last output, removes the marked entry unless
it was edited; an edited one stays, and the transcript shows the text that was received. The mark ends with an edit or when the entry
leaves the queue. Entries that return one by one keep the order of their hand-over (data-model.md).

### Refusals and repeats (FR-014, FR-019, FR-021 to FR-023)

[contracts/client-api.md](contracts/client-api.md) has shapes and reasons. `send_now` takes a list, so **Send all now** is one lock
section and one request. An entry that is already in `handed`, or was received after a send now, is not an error: `SessionInput` keeps
the last 64 such ids (R9). Both requests are `Access::Write`, and `holds::wakes` names the session for both, because they give the agent
work. A daemon without `send-now/1` is never sent `SendNow`, one without `send-now/2` never `InterruptAndSend`; the view says for each
whether it is offered.

### The view (FR-006, FR-009, FR-011, FR-012, FR-020, FR-025)

[contracts/ui.md](contracts/ui.md) has layout, states, texts and design-rule anchors: `R-PRIN-3`, `R-CARD-1`, `R-LIST-1`, `R-DENS-1`,
`R-MENU-1`, `R-BTN-1`, `R-BTN-2`, `R-DIALOG-1`, `R-COLOR-2`, `R-COLOR-4`, `R-STATE-2`, `R-STATE-3`. No deviation from the rules.
`queue.ts` holds the pure part: which controls a row offers and which sentence a handed-over message shows, from the input, the running
tool cards and the waiting permission request.

### Privacy

No new log line carries text or a picture's name. `Debug` of `HandedView` prints lengths, as `QueuedView` does.

### Requirements map

| Requirements | Where |
|---|---|
| FR-001, FR-005, FR-008, FR-009, FR-010 | *The two lists*; `queue.ts`; contracts/ui.md *Rows* |
| FR-002, FR-004, FR-006, FR-007 | *Writing during a turn*; `HandedOver.tsx` |
| FR-003 | *The two lists*; *The turn the CLI starts by itself* |
| FR-011, FR-012 | contracts/ui.md *Dialog* |
| FR-013, FR-014, FR-015 | *Interrupt and send now*; for FR-014 with its *Known limit* |
| FR-016 | one list holds an entry at a time; new `uuid` per write; the remembered ids |
| FR-017, FR-018, FR-028 | *Stop, process end, restart*; `saved_queue.rs` |
| FR-019, FR-021, FR-022, FR-023 | *Refusals and repeats*; contracts/client-api.md |
| FR-020 | `StructuredInput.handed` to every window |
| FR-024 | the empty `handed` changes no rule; today's suites stay as they are |
| FR-025 | contracts/ui.md *Access*; `i18n/{en,pl}.json` |
| FR-026 | *Documentation* |
| FR-027 | N1 to N9; `send_now_e2e.rs` |

## Test strategy

| Layer | What it proves |
|---|---|
| core unit: `input.rs`, `turn.rs`, `receipt.rs`, `saved_queue.rs`, `user_message.rs`, `structured_golden.rs`, `content.rs`, `session_input.rs`, `classify.rs`, `protocol_roundtrip.rs`, `schema_hash.rs` | every transition of data-model.md; a `/` message is never a hand-over; order; repeats; the mark; version 1 read and written; an old `StructuredInput` has no `handed`; an interrupted turn keeps its mark with a message received in it |
| daemon, fake CLI over a socket: `structured_input.rs`, `structured_input_saved.rs` | the fake CLI gets a mode that answers as S-1, S-5, S-8 recorded; without that mode nothing is written during a turn; **Send now** pressed before the first receipt line; write order; two `cancelled` in a row; a retry after a failed write; the process ending before a hand-over that opened a turn `started`, also on a process's first turn before any receipt; without receipts, a hand-over that opens a turn is received and the turn's end returns nothing; the known limit; a restart brings the messages back marked; `interrupt_and_send` naming an unreceived turn opener is `ok`, writes no interrupt and leaves the hold (M3) |
| orchestrator, real daemon: `ws_send_now.rs` | N1 to N9 |
| browser to daemon: `send_now_e2e.rs` with `send-now.spec.ts` (`real orchestrator`) | the press in the web client, the command's end, the message once in the transcript and once on stdin (FR-027) |
| protocol, Jest | both requests, refusals, `handed` absent and present |
| client, Jest: `queue.test.ts`, `QueueCard.test.tsx`, `kit.test.tsx`, `TranscriptView.test.tsx` | every row and sentence of contracts/ui.md; `when: next` reads "next" and offers no interrupt; reader, disconnected, older daemon, open edit; the dialog names its turn |
| browser, Playwright on three engines against the mock | the four stories by keyboard, at 390 px and wide; the list scrolls inside the card; screenshots light and dark |
| quickstart.md §B | one pass with the real Claude Code, by hand |

| Case | Proves |
|---|---|
| N1 | a message sent now during a long command: received after it and before the second one, once, in the same turn; two sockets see each step within 1 s |
| N2 | three sent now at once arrive in order as three messages; a slash command among them keeps waiting |
| N3 | the third of three sent now; the first two follow one per turn; the same with the queue on hold and with no turn open |
| N4 | the turn ends without a pause: all handed over are received before any waiting one, once |
| N5 | two sockets press for the same entry: one delivery, two `ok`; a removed entry is `queue_gone` |
| N6 | the process ends with a message handed over: back at the head, on hold, `unsure`; nothing on the new process's stdin until a press |
| N7 | two sessions: every action in one leaves the other's state and stdin untouched |
| N8 | **Stop** with a message handed over: received once after the turn; the rest on hold; a held worker (#2956) refuses `send_now` |
| N9 (M3) | `interrupt_and_send`: the turn is marked interrupted, the same process gets the message next, the rest on hold; a turn that ended is `turn_ended` and changes nothing; a slash command works |

## Documentation

`docs/user-guide/web-client.md`, *Structured agent sessions*: **Send now**, **Send all now** and when a message is received, and what
becomes of it when the worker stops (M2); **Interrupt and send now** (M3).

## Delivery

| Milestone | Content | Ends with |
|---|---|---|
| M1 | core, daemon and orchestrator: `send_now`, receipts, restart (US1, US2 and US4 without the view) | N1 to N8 |
| M2 | protocol package, client and guide for **Send now** and **Send all now** | the browser-to-daemon test |
| M3 | **Interrupt and send now** through all layers (US3) | N9 and its Playwright story |

M1 adds nothing a user sees; it is apart because the whole of US1 is more than one working day. M2 and M3 run with the `run-e2e` label,
so that the three engines run before the merge.

## Complexity Tracking

No violation to justify.
