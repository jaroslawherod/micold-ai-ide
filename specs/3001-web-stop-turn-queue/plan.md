# Implementation Plan: Stop a Running Turn and Edit Queued Messages from the Web Client

**Branch**: `claude/project-thread-42w8e0` | **Date**: 2026-12-25 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/3001-web-stop-turn-queue/spec.md`

## Summary

The daemon already interrupts turns and keeps the queue (#941), and already pushes both to every connection as
`DaemonMsg::StructuredInput`. The orchestrator drops that message and offers no request for the actions. This plan:

1. **Relays the state**: `transcript_opened` carries the session's input (turn phase, hold, queue) and a new push
   `session_input` follows every change.
2. **Adds seven requests**: `stop_turn`, `stop_session`, `edit_queued`, `remove_queued`, `take_queued`, `release_queue` and
   `read_permission_input`, each onto an existing daemon message.
3. **Marks an interrupted turn** in the transcript entries (`interrupted`), from the daemon's saved `InterruptAsked` note.
4. **Closes three gaps in the daemon**: a refused edit says why in a form the client can translate; an edit names how many
   pictures it was made against; ids of queue entries and turns are never reused after a restart.
5. **Builds the view**: a turn strip and a queue card between transcript and composer, and the full-input dialog.

One milestone, one implementation pull request.

## Technical Context

**Language/Version**: Rust (stable, the workspace's toolchain); TypeScript with React Native Web for the client

**Primary Dependencies**: what the crates and the client use today; no new one

**Storage**: none new. The queue and the transcript events are saved by the daemon as today (`saved_queue.rs`, `saved.rs`)

**Testing**: `cargo test` (core, daemon, orchestrator with real daemons over sockets), Jest (`packages/protocol`,
`apps/client/tests`), Playwright on Chromium, Firefox and WebKit against the mock

**Target Platform**: daemons and orchestrator on Linux in pods; web client in current Chromium, Firefox and Safari

**Project Type**: Rust workspace `crates/` with the client in `apps/client` and the API types in `packages/protocol`

**Performance Goals**: "stopping" shown within 1 s of the press (SC-001; it is local, so at the next frame); a queue change in
every window within 1 s (SC-004; it is pushed, never polled)

**Constraints**: protocol versions 97 to 133 stay linked; a request that needs the new edit check is refused for an older daemon

**Scale/Scope**: up to 20 pictures and 9 MiB per message (existing limits); a permission input as large as one frame (16 MiB)

## Constitution Check

| Principle | Before research | After design |
|---|---|---|
| I. Test-First | PASS: each rule starts with a failing test | PASS: *Test strategy*; E1 to E8 run a real orchestrator and a real daemon over sockets |
| II. Multi-Session | PASS: turn, queue and drafts are per session | PASS: every request names its session; drafts are keyed by it; E7 runs two sessions |
| III. Worktrees | PASS: none touched | PASS |
| IV. Kubernetes, user-owned data | PASS: no new runtime, store or outbound traffic | PASS: message text and permission input are never logged (*Privacy*) |
| V. TypeScript client, Rust core | PASS: types generated from Rust | PASS: `TurnView` is a tagged union, so a stop without a turn cannot be written; all texts in i18n |
| VI. Browsers | PASS: no browser-specific code | PASS: the Playwright specs run on three engines |
| VII. Documentation | PASS: guide in the same pull request | PASS: *Documentation* |
| VIII. Reusable components | PASS: from the kit | PASS: `AppTextField` gains props; the picture chips of the composer become one shared component |
| IX. Domain layout | PASS: all under `sessions` | PASS: extends `sessions/transcript`; no layer folder |

The task-size gate: see *Complexity Tracking*.

## Project Structure

### Documentation (this feature)

```text
specs/3001-web-stop-turn-queue/
├── spec.md  plan.md  research.md  data-model.md  quickstart.md
├── contracts/client-api.md    # /api/ws requests, pushes, refusals; the daemon wire change
├── contracts/ui.md            # the view: layout, states, texts, rule anchors
├── mockups/turn-and-queue.html
└── tasks.md                   # tasks unit
```

### Source code

```text
crates/micold-core/src/
├── sessions/structured/input.rs              # first ids, QueueRefusal::{PicturesChanged, name}, edit(expected)
├── platform/protocol/{messages,version}.rs   # QueueEdit.pictures; protocol 133
└── platform/client_api/
    ├── session_input.rs                      # new: SessionInputView, TurnView, StopView, QueuedView
    ├── content.rs                            # Transcriber: the interrupted mark across batches
    └── {messages,classify,mod}.rs            # requests, answers, push, ContentEntry.interrupted
crates/micold-daemon/src/platform/{state,server}.rs   # first ids, order of the edit's checks, detail of a refusal
crates/micold-orchestrator/src/
├── fleet/directory.rs                        # the seven operations; input in transcript()
├── coordination/holds.rs                     # wakes(): which of the seven a held task refuses
├── sessions/{transcript,lifecycle}.rs        # relay of StructuredInput; `session.halt` in the audit
└── platform/ws.rs                            # dispatch
crates/micold-orchestrator/tests/orchestrator/ws_turn_queue.rs   # new: E1 to E8
packages/protocol/src/{api,wire}.ts, real/RealOrchestratorApi.ts, mock/index.ts, generated/client-api.ts
apps/client/src/
├── features/sessions/transcript/
│   ├── TurnStrip.tsx  QueueCard.tsx  QueuedEdit.tsx  FullInputDialog.tsx  PictureChips.tsx   # new
│   ├── queue.ts                              # new, pure: hold wording, edit and take-back state machines
│   ├── composerDraft.ts                      # new: the composer's two draft keys, shared with the queue
│   └── {stream.ts,TranscriptView.tsx,Composer.tsx,PermissionCard.tsx}
├── theme/layout.ts                           # QUEUE_MAX_HEIGHT; heights a turn and a queue add to DESK_CHAT_HEIGHT
├── ui/AppTextField.tsx                       # autoFocus, readOnly, maxHeight
├── platform/api/errors.ts                    # new refusal reasons
└── i18n/{en,pl}.json
apps/client/e2e/turn-queue.spec.ts            # new; geometry.spec.ts and visual/screens.ts extended
docs/user-guide/web-client.md
```

**Structure Decision**: the feature extends the `sessions` domain where its parts already are. Issue #2999 removes desktop
leftovers at the same time; it keeps `TurnInterrupt`, `Queue*`, `PermissionInput`, `StructuredInput` and `InterruptAsked`,
which from here on have a user again. The first implementation task merges `origin/main` and checks they are there.

## Design

### Input state on the client's socket (FR-001, FR-007, FR-008, FR-014, FR-018)

The daemon replays each session's `StructuredInput` before its `Welcome`, and sends one after every change (research R1).
`LinkDirectory::transcript` already collects the messages of that window in `seen` for permission prompts. It keeps the last
`StructuredInput` of the session too, both before the welcome and while it waits for the history, and puts it in
`transcript_opened.input`. A session the daemon holds no input for has none: the client reads an `opened` without it as "agent not running,
nothing waits". Before an `opened`, the input is unknown, which is not the same (data-model.md). `transcript::Relay` turns later ones into `session_input` pushes.

An earlier relay of the same socket may still have a push queued when a transcript is opened again. An input is a whole state,
so a late old one would stay on screen. Each open therefore gets a number (`stream`, from a process-wide counter) that its
`transcript_opened` and its pushes carry; the client drops a push of any other number, and applies one that arrived before its own
`opened` afterwards (R2).

A reader opens transcripts already (`Access::Follow`), so the queue and the hold reach them with no further change.

### The requests (FR-002, FR-005, FR-006, FR-009 to FR-015, FR-018)

[contracts/client-api.md](contracts/client-api.md) has the shapes. All but `read_permission_input` are `Access::Write`: the role
guard refuses a reader with `forbidden` before the daemon is asked. `read_permission_input` is `Access::Follow`.

A worker whose task is on hold or waits for room (#2956) is not given input. `holds::wakes` has no wildcard, so each new request
says which it is: `release_queue` and `edit_queued` are `Some(Named::Session)` (they put messages or new text into the session)
and are refused `on_hold` / `waits_for_room`; `stop_turn`, `stop_session`, `remove_queued`, `take_queued` and
`read_permission_input` are `None`, as they give the agent nothing to do.

- `stop_turn` sends `TurnInterrupt`, which the daemon does not answer, then a `Ping`, and answers `ok` once the `Pong` shows the
  daemon read it. It names the turn the window showed. A turn that already ended is `ok` too, with the hold set as #941 says.
- `stop_session` refuses a terminal session `not_structured` (FR-022), then calls the existing `LinkDirectory::stop`. The check is the
  request's own: the board's callers of `stop_session` stay as they are. It is
  audited under its own action, `session.halt` (a new `LifecycleCommand::HaltSession`): `session.stop` is what `end_session`
  records today, and the log must tell a kept session from a removed one. A coordinator's own session is refused `coordinator_session`
  (`worker_loss::refuse_on_coordinator`, by the runtime rows) and its notice offers only **Stop again**: its supervisor starts a
  *new* session in the place of one that ended, and the conversation and the queue would be gone (FR-005).
- The queue requests use `session_on` and `operation_with` with a new `queue_refusal` that names the daemon's reason; `unanswered` maps a bare refusal.
- `take_queued` answers `queued_taken` with the text and the pictures as `PromptImage`s.
- `read_permission_input` answers `permission_input { text }`; the daemon's refusal becomes `prompt_closed`.

### The daemon's three gaps (FR-006, FR-012, FR-013)

- **Why an edit was refused**: `answer_queue_change` puts `QueueRefusal::name()` in `OperationError.detail`, as a refused message does
  (BUG-2216). The check that the entry is still there runs before the check of the command, so an edit of a sent message always says
  that it was sent.
- **Pictures changed**: `QueueEdit` gains `pictures: Option<u32>`, how many the entry had when the edit began. Pictures of an entry
  only ever leave it, so an equal count is an equal set (R4). Another count is `PicturesChanged`, and nothing changes. `None`, from
  an older orchestrator, is not checked. The orchestrator refuses an edit of an entry with pictures `queue_edit_outdated` when the
  daemon `predates` protocol 133, which would ignore the field; an edit of a message without pictures needs no check.
- **Ids**: `SessionInput::starting_at(first)` and `restored(messages, first)` take the first id; the daemon passes one derived from
  its start time (R5). An edit or a stop meant for the run before it is refused or ignored, never applied to another message or turn.

### The interrupted mark (FR-004)

`content::entries` sees a live event alone, so it cannot know that a stop came before a result. It becomes a method of a small
`Transcriber { stop_asked }`, held by `transcript::Cursor` for the relay and made fresh for `read_session`. `InterruptAsked`, or
the CLI's own `[Request interrupted by user]` line of the main agent (also its `for tool use` form), sets the mark; the line itself
is not shown. The next `Result` that is an error, or `TurnEndedWithoutResult`, takes the mark: its entry has `interrupted: true`,
and an interrupted `Result` has empty text, so the client writes the sentence in the user's language. A `Result` that is a success
was not stopped, whatever was asked (R3). `UserSent` clears the mark. The note is saved with the history, so a reload shows the same.
`turn_end` stays set, so subagent runs end as before.

### The view

[contracts/ui.md](contracts/ui.md) has layout, states, texts and the design-rule anchors; the picture is
[mockups/turn-and-queue.html](mockups/turn-and-queue.html). The parts:

- **`stream.ts`** holds `input: SessionInputView | null` (`null`: unknown) and `stream`. `opened` replaces both; an absent
  `input` becomes the empty view. `TranscriptView` mounts anew for each session, so every switch starts unknown.
- **`TurnStrip`** shows while the phase is busy. The press sets a local "asked for turn N" that shows at once and ends with a failure,
  a new phase or an overdue stop. The overdue state is the daemon's (its 10 s timer), so every window agrees.
- **`QueueCard`** renders from `input.queue`; an empty queue with no open edit and no notice renders nothing. The card is outside
  `WhenMayChange`; its controls are inside it.
- **Edit**: one at a time per session, in the draft store under `queue-edit:<session>`, so it survives a switch of session, a
  remount and a lost connection. [data-model.md](data-model.md) has its states.
- **Take back**: on success the text and pictures go into the composer's drafts, after anything typed meanwhile. A failure with no
  answer (anything but a refusal with a reason; `timeout` too) keeps a record of the message and opens the transcript again; the first input of that
  open settles it: still queued (by id, or after a daemon restart by text and picture names, data-model.md), nothing happens; gone, the text goes into the composer with a notice that names the pictures (R6).
- **Remove** asks with `ConfirmDialog` first (R-BTN-2: it cannot be undone). The queue may move on meanwhile; the refusal then says so.
- **Permission input**: `FullInputDialog` shows the text in a read-only multi-line field. The browser's own text area scrolls and
  selects megabytes without drawing a node per line, and changes nothing in the text (R7).
- Every control is disabled unless the socket is connected and the transcript is `live` (FR-019).

### Privacy

No new log line carries message text, picture names or a permission input. `Debug` of the new wire types that hold them prints
lengths, as `PromptImage` does.

### Requirements map

| Requirements | Where |
|---|---|
| FR-001, FR-003, FR-005, FR-006 | *Input state*, *The requests*; `TurnStrip`; ids (R5) |
| FR-002 | `stop_turn` onto the daemon's interrupt (#941 R4) |
| FR-004 | *The interrupted mark* |
| FR-007, FR-008, FR-014 | *Input state*; `QueueCard`; `queue.ts` |
| FR-009, FR-012, FR-013 | `edit_queued`; *The daemon's three gaps*; edit states in data-model.md |
| FR-010 | `remove_queued`; `ConfirmDialog` |
| FR-011, FR-019 | `take_queued`; `composerDraft.ts`; take-back states in data-model.md |
| FR-015 to FR-017 | `read_permission_input`; `FullInputDialog` |
| FR-018 | `classify.rs`; `WhenMayChange` around controls only |
| FR-020 | every request and draft key names the session |
| FR-021 | contracts/ui.md *Access* |
| FR-022 | the parts live in `TranscriptView`; `not_structured` for a terminal session |
| FR-023 | *Documentation* |
| FR-024 | E1 to E6 |
| #2956 FR-005 (held tasks) | *The requests*; E8 |

## Test strategy

| Layer | What it proves |
|---|---|
| core unit: `tests/structured_input.rs`, `client_api/{content,session_input,classify}.rs`, `protocol_roundtrip.rs`, `client_api_schema.rs` | `PicturesChanged` and its order after `Gone`; ids from `first`; the mark across batches, for success, error and exit; an old `QueueEdit` frame reads as `None`; access of the seven requests; schema and generated types are current |
| daemon: `tests/structured_input.rs`, `structured_input_saved.rs` | `detail` of each refusal over the socket; a gone entry edited to `/model` says gone; ids of a restarted daemon do not repeat |
| orchestrator, real daemon over sockets: `ws_turn_queue.rs` | E1 to E8 below |
| protocol, Jest: `tests/real/transcript.test.ts`, `RealOrchestratorApi.test.ts` | decoding; a push of another `stream` is dropped; each request and refusal |
| client, Jest: `queue.test.ts` (take-back settled after new ids, in the same run and with new ids, with an equal entry listed before and not; no `gone` on remount, `reset` or reconnect with an open edit), `TurnStrip`, `QueueCard`, `PermissionCard`, `TranscriptView`, `readOnly` tests | every acceptance scenario's view; edit and take-back state machines; reader has no control; disconnected disables; texts in both languages |
| browser, Playwright (3 engines): `turn-queue.spec.ts`, `geometry.spec.ts`, `visual/screens.ts` | the four stories with keyboard only and at 390 px; a long queue keeps composer and transcript in view, on the desk too (at 667 px height under a waiting item the opened list has no height); a 1 MB input read to its last character |

End-to-end cases (FR-024). The stand-in CLI is the daemon suite's `fake_stream_cli`, which replays recorded Claude Code lines; that
the real CLI is present and starts is covered by the image tests, which stay as they are.

| Case | Proves |
|---|---|
| E1 | a turn is stopped; its entry is `interrupted`, also after the transcript is opened again; the next message is answered by the same process (`starts` is 1) |
| E2 | two sockets see a queued message; an edit is delivered with the new text once; a removed one never reaches stdin |
| E3 | a held queue is released by two sockets at once and delivered in order, once; a message sent during the hold goes first |
| E4 | an edit, a removal and a take-back of a sent message are `queue_gone`; an edit against changed pictures is `queue_pictures_changed` and changes nothing; an edit to `/model` is `app_handled` |
| E5 | a cut permission request (input over the preview's 64 KiB) is read whole and equals the input, then is answered; after that it is `prompt_closed`; a reader may read it and is `forbidden` every change |
| E6 | with an ignored stop: overdue on both sockets (the daemon's bound shortened as its own tests do), stop again, then `stop_session` keeps the queue on hold, and the next message resumes the session |
| E7 | two sessions: a stop, an edit and a release in one leave the other's state and stdin untouched |
| E8 | on a worker whose task is on hold, `release_queue` and `edit_queued` are `on_hold`, nothing reaches stdin and the queue is unchanged; `remove_queued` works (in `hold_and_first.rs`, whose rig holds a worker's task) |

SC-001 and SC-004 are asserted in Playwright and in E2 with a 1 s bound.

## Documentation

`docs/user-guide/orchestrator-mode.md`: `session.halt` beside the other audit actions.

`docs/user-guide/web-client.md`, *Structured agent sessions*: a bullet each for stopping a turn (with the overdue notice), the queue
(edit, take back, remove, on hold, **Send queued**, after a restart), and opening a cut permission request; *As a viewer* says that
the queue is shown without its controls.

## Delivery

One milestone **M1**, one pull request titled `#3001: <issue title>`, with the `run-e2e` label so that the three browser engines run
before the merge (a pull request otherwise runs Chromium only). Work inside it goes by the phases of [tasks.md](tasks.md), each green on its own:

1. core and daemon: the three gaps, the wire change;
2. the input relay: client API types, orchestrator, protocol package, view state;
3. to 6. one user story each, from its failing tests through orchestrator, protocol package, client and guide;
7. the three browser engines, screenshots, review.

## Complexity Tracking

| Violation | Why needed | Simpler alternative rejected because |
|---|---|---|
| Task-size gate: M1 is larger than one working day | The project owner asked for as few pull requests and CI round trips as the plan allows. The phases above are the hand-over points: each ends with a commit and a ledger entry, so a fresh session can take the next one | Two milestones (stop and permission input; then the queue): stopping a turn puts messages on hold, and without the queue and its release a user could not see or send them. A server-only first milestone ships nothing a user can use. US4 (permission input) could ship alone, but stays in M1 because the owner asked for one PR |
