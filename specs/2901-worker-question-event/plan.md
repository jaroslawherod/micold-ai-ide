# Implementation Plan: A worker turn that ends with a question is surfaced to the coordinator at once

**Branch**: `task-b25c31ed` | **Date**: 2026-12-28 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/2901-worker-question-event/spec.md`

## Summary

When a structured session's turn ends, the daemon looks in the closing text that the CLI reports for a question that ends it, and keeps the question on the live session until the session works again. The session's summary carries it to the orchestrator. There `UnitSupervisor` sends one `worker_question` event for that turn end on its first look, without the 30 s settle and without the pull request lookup, and leaves out `worker_idle` for it. One milestone, one PR.

## Technical Context

**Language/Version**: Rust (workspace toolchain)

**Primary Dependencies**: existing only: `micold-core`, `micold-daemon`, `micold-orchestrator`; `unicode-segmentation` (already a dependency of `micold-core`)

**Storage**: none new. The event is a row of the message store; no migration

**Testing**: `cargo test`: unit tests in the crates, a daemon test with the stand-in CLI, one end-to-end test with a real orchestrator and daemon over sockets

**Target Platform**: Linux pods

**Project Type**: daemon and orchestrator services; no client change

**Constraints**: event within 10 s of the turn end (FR-001); question text at most 2,000 characters and never in a log (FR-004, FR-013)

**Scale/Scope**: one parse of the closing text per turn end; one read of the coordinator's messages and of the board per turn end with a question

## Constitution Check

| Principle | Result |
|---|---|
| I. Test-First | PASS: each design part has a failing test first |
| II. Multi-Session | PASS: the question is kept per live session, what was told per unit |
| III. Worktree Integration | PASS: no git or worktree operation |
| IV. Kubernetes Runtime, User-Owned Data | PASS: no new runtime or store; the text goes only from the worker's daemon to the user's orchestrator |
| V. TypeScript Client, Rust Core | PASS: Rust only; the client API types do not change |
| VI. Linux Daemons, Web Reach | PASS: no browser-specific code |
| VII. Documentation | PASS: `docs/user-guide/agent-tools.md` in the same PR (FR-014) |
| VIII. Reusable UI | PASS: no UI |
| IX. Standard, Domain-Named Layout | PASS: the detector is in `micold-core`'s `sessions`, the rest extends `coordination` and existing daemon code where it is, as the principle allows for code that predates it. No new trait or folder. No new import of a domain by `platform` (`scripts/checks/check-platform-imports.py`): the wire type is in `platform/protocol`, and the daemon's `sessions` calls the detector. Rule 3: nothing new runs over time; what decides is a comparison of stored times |

Same result after the design. No violation, so no Complexity Tracking.

## Design

Decisions and rejected alternatives: [research.md](research.md). State and rules: [data-model.md](data-model.md). What agents see: [contracts/agent-tools.md](contracts/agent-tools.md).

### 1. The detector (core)

New `crates/micold-core/src/sessions/closing_question.rs`: `closing_question(text: &str) -> Option<String>`, pure.

1. **Blocks.** Split the text by lines into paragraphs, lists and code blocks. A code block is fenced (three or more backticks or tildes; one that is not closed runs to the end) or indented by four spaces outside a list. A list item starts with `-`, `*`, `+` or a number or single letter with `.` or `)`, and a space. A list may follow a paragraph line directly, and its items may have blank lines between them. A marker indented deeper than the list's first one, and indented or directly following lines, belong to the item. A heading is a paragraph of its own. A thematic break only separates.
2. **Closing part** (FR-002), by the last block: a paragraph is the part itself. A list: its last item, and the paragraph directly before the list. A code block: it is left out, with any code block directly before it, and the rule is applied to the block before; so a list before it counts with the paragraph directly before the list.
3. **A question in a part.** Code blocks inside an item and inline code (backtick runs of equal length) are blanked first. A mark `?`, `？` or `؟` counts when, after any `*`, `_`, `~`, closing quotes and closing brackets, a whitespace, a line end or the end of the part follows; `？` always counts.
4. **The text** (FR-003) is the end of the closing text from the start of the paragraph that holds the question, else from the start of the list that does. So what was written after the question, the choices and the code block are in it.
5. **The cut** (FR-004), when the text has more than 2,000 `char`s. The mark is `[…]`. When the last counted question mark lies within what a cut at the end keeps, only the end is cut. Else the start is cut too, and up to half of the room goes to what follows the question. Each cut moves inwards to a grapheme boundary, the marks are part of the 2,000, and the text up to and with the last question mark is always kept to its end.

### 2. The question on the session (daemon)

- `sessions/structured.rs`: `TurnClosed` gets `closing_text: Option<String>` (so it is no longer `Copy`). `read_events` fills it from a `StructuredEvent::Result` that is no error and whose turn was not interrupted; it is `None` for an error, an interrupted turn and a process end. Its doc comment says that it is never logged.
- `sessions/input_driver.rs`, `drive`: on its blocking thread, before `turn_closed`, take the closing text out of the `TurnClosed`, mask it with `state.secret_mask().apply` and then run the detector, so a cut cannot split a secret (FR-013).
- `platform/state.rs`, `turn_closed` gets the question found as a second parameter, `Option<String>`; its direct callers in the daemon's `tests/secret_mask.rs`, `tests/structured_input.rs` and `tests/structured_effort.rs` follow. Under the lock, after `follow_turn`: when the closed turn is of the current process, no delivery went out and the session is `AwaitingInput`, `LiveSession::closing_question` is set to the question and the time, or to `None`. When it changed, the catalog is broadcast also if the activity did not change: a turn that the CLI began itself may not change it.
- `apply_activity` clears it when the signal is no longer `AwaitingInput`, and `note_process_started` with the rest of the turn's state.
- `overlay_live_summaries` copies it to the summary.

### 3. On the wire

`SessionSummary::closing_question: Option<ClosingQuestion>`, a last, defaulted field in `crates/micold-core/src/platform/protocol/messages.rs`, where the struct `ClosingQuestion` is defined too. `PROTOCOL_VERSION` goes from 137 to 138 with its note, and `MIN_COMPATIBLE_PROTOCOL_VERSION` stays 97: an older daemon sends none, so everything goes as today. The literals of `SessionSummary` and the version pin in `crates/micold-core/tests/schema_hash.rs` follow.

### 4. The event (orchestrator)

`crates/micold-orchestrator/src/coordination/unit_supervision.rs`, at the start of `spell`, after it noted a running agent, and so only for a running, unparked unit for which `observe` had nothing else to tell. A new `question` step returns whether `spell` goes on.

1. It goes on at once when the summary has no closing question, stands at a prompt (`paused_on_user`), was cut off (`interrupted_at`) or is not `AwaitingInput`. A running agent does not matter.
2. The key is `<unit>:question:<ended_at>`. The unit's row keeps the key, when it was seen first, and the result once there is one. When a new key is noted, `spell_seen` is cleared, so a lookup that still runs for an earlier turn end is dropped by `lookup_found`, also while the store or the board cannot be read. The result is one of two: told (`spell` stops) or passed over (`spell` goes on, so the idle notice comes as today).
3. Read the coordinator's messages. When they cannot be read, `spell` stops, and the next look tries again.
4. An event under the key exists: told by an earlier process. `outbox` gets `pointer_again`, as `spell` does, and the result is told.
5. **Passed over** when the turn end was not an unseen one (FR-006, FR-007). `end` is the smaller of `ended_at` and the first look:
   - the unit has a question pending (`asks`), or one that was dismissed or whose asker went after `end`;
   - a message to the worker's session was stored after `end`; an answer to a question is one;
   - the unit was unparked after `end`.
6. Read `telling.about`. When it gives none, `spell` stops and the next look tries again. Neither the phase nor a missing task matters.
7. `tell` stores the event with the question's text and parks its pointer in the outbox, which wakes the coordinator as for the idle notice. On success the result is told. On failure the next look tries again.

A look happens at each summary the daemon pushes and every 5 s (`UNIT_WATCH_EVERY`), so also after a `context_full` or `compacted` that took the first one, the event is there within 10 s. The daemon keeps the question while the orchestrator is down.

`tell` gets the text as a parameter of its own and not in `UnitEvent`, so an action that is printed never shows it. `next_of` gets the hint of FR-005. The check of point 5 is a pure function beside `asks` in `coordination/messages.rs`.

### 5. Words

- `docs/user-guide/agent-tools.md`: a row in the table of worker events, the sentence on the 30 seconds, and the paragraph on unreported pull requests.
- `crates/micold-core/prompts/coordinator.md`: one entry under *Your inbox*. No other prompt changes.

## Requirement map and test strategy

| Requirement | Design | Tested by |
|---|---|---|
| FR-001 | 2, 4 | supervisor unit tests: first look, in each phase and without a task, messages or board that cannot be read, `context_full` first; end to end: within 10 s |
| FR-002 | 1 | core unit tests, one case for each rule and each edge case of the spec |
| FR-003 | 1, 4 | core unit tests of the text; supervisor unit test of the event's fields |
| FR-004 | 1 | core unit tests: 2,000 and 2,001 characters, long text before, after and both, one question longer than the limit, an emoji sequence at the cut; supervisor unit test: a text of characters that JSON escapes stays a readable body |
| FR-005 | 4 | supervisor unit test of `next` |
| FR-006 | 2, 4 | supervisor unit tests: open question, one closed before the first look by an answer, a dismissal or a lost asker, message sent after the end and before it, a daemon clock that is ahead; daemon test: a new turn clears it |
| FR-007 | 2, 4 | daemon tests: error, interrupted turn, process end; supervisor unit tests: prompt, cut off, parked, unparked since, ended unit, session without a unit |
| FR-008 | 4 | supervisor unit tests: many looks, a new supervisor over the same store, a pointer that could not be stored, a second turn end |
| FR-009 | 4 | supervisor unit tests: no idle notice and no `look_up`, also from a new supervisor; a lookup of the turn end before is dropped, also when it returns while the board cannot be read; end to end with an unreported pull request |
| FR-010 | 4 | supervisor unit test: told at the second of the turn end |
| FR-011 | 4 | supervisor unit test: the pointer in the outbox |
| FR-012 | 4 | the existing tests of `unit_supervision` unchanged; new: a turn end that is passed over, and a later one without a question, give the idle notice at the time of today |
| FR-013 | 2, 4 | daemon test in `tests/secret_mask.rs`, through `platform::server::spawn_input_driver`, as the driver masks: a token in the question is masked in the summary; end to end: the captured log has no question text |
| FR-014 | 5 | `crates/micold-core/tests/role_prompt_contract.rs` for the prompt; docs checks and review |

The wire field: round trip and an older frame without it, in `crates/micold-core/tests/protocol_roundtrip.rs`.

The end-to-end test is a case in `crates/micold-orchestrator/tests/unreported_pr.rs`, whose rig it needs whole; `Rig::start` takes the stand-in's answer as a parameter. The worker's turn ends with a question while a ready pull request is unreported. Within 10 s the coordinator's inbox has the event with the text, and after more than 30 s neither `worker_idle` nor `unreported_pr`. An answer through the daemon's `send_session_input` tool starts a turn, whose question raises a second event.

No Kubernetes, visual or browser test: nothing there changes.

## Project Structure

```text
specs/2901-worker-question-event/   plan.md research.md data-model.md quickstart.md contracts/agent-tools.md
crates/micold-core/
├── src/sessions/closing_question.rs                      new: the detector
├── src/platform/protocol/{messages,version}.rs           ClosingQuestion, the summary's field, version 138
└── prompts/coordinator.md                                one entry
crates/micold-daemon/src/sessions/{structured,input_driver}.rs   the closing text of a turn end, masked and searched
crates/micold-daemon/src/platform/state.rs                kept on the live session
crates/micold-orchestrator/src/coordination/{unit_supervision,messages}.rs   the event
crates/micold-orchestrator/tests/unreported_pr.rs         end to end
docs/user-guide/agent-tools.md
```

**Structure Decision**: one new core module; the rest extends the turn end of the daemon and the supervision of the orchestrator where they are.
