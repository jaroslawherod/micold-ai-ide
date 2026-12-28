---

description: "Tasks for the worker_question event (#2901)"
---

# Tasks: A worker turn that ends with a question is surfaced to the coordinator at once

**Input**: Design documents from `specs/2901-worker-question-event/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/agent-tools.md, quickstart.md

**Tests**: Mandatory (Constitution I). Each test task is written first and seen failing before the task
that makes it pass.

**Organization**: By user story. There is nothing to set up: no new crate, dependency or migration.

## Phase 2: Foundational

**Purpose**: the detector and the wire field that every story needs.

- [X] T001 [U1][U2][U3][U4][U5][U6][U7][A5][A6] Write failing unit tests in a `tests` module of the new `crates/micold-core/src/sessions/closing_question.rs` (declared in `crates/micold-core/src/sessions/mod.rs`, with a stub `closing_question(text: &str) -> Option<String>`): one case for each rule of plan.md §1 points 1-4 and each detector edge case of spec.md (FR-002, FR-003), and for the cut of point 5 (FR-004): 2,000 and 2,001 `char`s, long text before, after and both, one question longer than the limit, an emoji sequence at the cut.
- [X] T002 [U1][U2][U3][U4][U5][U6][U7][A5][A6] Implement `closing_question` in `crates/micold-core/src/sessions/closing_question.rs` as plan.md §1 says: pure; the returned text has "at most 2,000 characters, the mark of a cut included" (the mark is `[…]`), and always keeps the end of the last question up to its question mark.
- [X] T003 [P] [U8] Write failing tests for the wire field: in `crates/micold-core/tests/protocol_roundtrip.rs` a round trip of `SessionSummary::closing_question` and an older frame without it; the pins of `PROTOCOL_VERSION` 138 in `crates/micold-core/tests/schema_hash.rs` and in `protocol_roundtrip.rs` (`the_protocol_version_is_the_one_the_schema_hash_pins`).
- [X] T004 [U8] Add `ClosingQuestion { text: String, ended_at: i64 }` and the last, defaulted field `SessionSummary::closing_question: Option<ClosingQuestion>` in `crates/micold-core/src/platform/protocol/messages.rs`; raise `PROTOCOL_VERSION` from 137 to 138 with its note in `crates/micold-core/src/platform/protocol/version.rs`, keep `MIN_COMPATIBLE_PROTOCOL_VERSION` at 97; give every `SessionSummary` literal the new field.

**Checkpoint**: `mise run check` passes; a daemon sends no question yet.

---

## Phase 3: User Story 1 - The coordinator reads the question at once (Priority: P1) 🎯 MVP

**Goal**: a turn that ends with a question reaches the coordinator's inbox within 10 seconds.

**Independent Test**: quickstart.md step 4.

### Tests for User Story 1

- [ ] T005 [US1] [A1][A2][A3] Write the end-to-end case in `crates/micold-orchestrator/tests/unreported_pr.rs` (`Rig::start` takes the stand-in's answer as a parameter): a question while a ready pull request is unreported; within 10 s the coordinator's inbox has the event with the text, after more than 30 s neither `worker_idle` nor `unreported_pr`; an answer through `send_session_input` starts a turn whose question raises a second event; the captured log has no question text (FR-013). See it fail: no event comes.
- [ ] T006 [P] [US1] [U9][U10][U11][A10] Write failing daemon tests. In `crates/micold-daemon/tests/structured_input.rs`: a turn that ends with a question puts it, with its end time, on the session's summary; the next turn clears it; so does a new process after a cut-off turn; the catalog is broadcast when the question changed although the activity did not; no question after a `result` that is an error, an interrupted turn, a process end, or a `result` after which a queued message went out (FR-006, FR-007). In `crates/micold-daemon/tests/secret_mask.rs`, through `platform::server::spawn_input_driver`: a token in the question is masked in the summary (FR-013).
- [ ] T007 [P] [US1] [U12][U13][U14][U15][U16][U20][A4][A12] Write failing supervisor tests in the `tests` module of `crates/micold-orchestrator/src/coordination/unit_supervision.rs`: told on the first look at the second of the turn end, in each phase, without a task, with a background agent running (FR-001, FR-010); messages or board that cannot be read are tried again; `context_full` first; no `worker_idle` and no `look_up`, also from a new supervisor, and a lookup of the turn end before is dropped, also when it returns while the board cannot be read (FR-009); once per turn end over many looks, a new supervisor over the same store and a pointer that could not be stored; a second turn end is told (FR-008); two workers that ask at once each have an event, and a worker of another coordinator is told to that one only; the pointer is in the outbox (FR-011); type, subject and body as contracts/agent-tools.md (`task` or null, `ref`, `cause`, `question`, `next`: answer with `send_session_input`, ask the user when the decision is the user's; FR-003, FR-005); a text of characters that JSON escapes stays a readable body.

### Implementation for User Story 1

- [ ] T008 [US1] [U9][U10][U11][A10] Daemon, plan.md §2: add `closing_text: Option<String>` to `TurnClosed` and fill it in `read_events` in `crates/micold-daemon/src/sessions/structured.rs` (`None` for an error, an interrupted turn and a process end; never logged); in `crates/micold-daemon/src/sessions/input_driver.rs` mask it with `state.secret_mask().apply` and then run `closing_question`; in `crates/micold-daemon/src/platform/state.rs` pass the question to `turn_closed`, keep it on `LiveSession::closing_question`, broadcast the catalog when it changed, clear it in `apply_activity` and `note_process_started`, and copy it in `overlay_live_summaries`; update the callers in `crates/micold-daemon/tests/{secret_mask,structured_input,structured_effort}.rs`.
- [ ] T009 [US1] [U12][U13][U14][U15][U16][U20][A1][A2][A3][A4][A12] Orchestrator, plan.md §4 points 2-4, 6 and 7: add the `question` step at the start of `spell` in `crates/micold-orchestrator/src/coordination/unit_supervision.rs`, with the row keyed `<unit>:question:<ended_at>` (result open, told or passed over), `spell_seen` cleared for a new key, `pointer_again` for an event an earlier process stored, `tell` taking the question text as a parameter of its own (not in `UnitEvent`), and `cause`, `question` and `next` (`next_of`) as contracts/agent-tools.md words them; T005 goes green.

**Checkpoint**: the event arrives end to end.

---

## Phase 4: User Story 2 - No event without an unseen question (Priority: P1)

**Goal**: no `worker_question` without an unseen question; every other message as today.

**Independent Test**: end turns with a statement, with a question only in an earlier paragraph, with no
text and with an open question; the coordinator's inbox equals that of today. The daemon's cases are
in T006.

### Tests for User Story 2

- [ ] T010 [US2] [U17][U18][U19][A7][A8][A9][A10][A11] Write supervisor tests in `crates/micold-orchestrator/src/coordination/unit_supervision.rs`: no event at a prompt, cut off, unparked since the end, in a turn again (a summary with a question that is not `AwaitingInput`) (red before T011); parked, ended unit, session without a unit (green already by the guards of `observe` and `spell`) (FR-007); open question, and one closed before the first look by an answer, a dismissal or a lost asker; a message sent after the end against one sent before it; a daemon clock that is ahead (FR-006); a passed-over turn end and a later one without a question give `worker_idle` at the time of today, and the existing tests stay unchanged (FR-012).

### Implementation for User Story 2

- [ ] T011 [US2] [U17][U18][U19][A7][A8][A9][A10][A11] plan.md §4 points 1 and 5: go on without an event at a prompt, a cut-off or a session not `AwaitingInput` in the `question` step of `crates/micold-orchestrator/src/coordination/unit_supervision.rs`; add the pure "was this turn end unseen" check beside `asks` in `crates/micold-orchestrator/src/coordination/messages.rs` (with `end` the smaller of `ended_at` and the first look) and use it in the step.

**Checkpoint**: the cases of User Story 2 give the messages of today.

---

## Phase 5: User Story 3 - The event is told apart from the others (Priority: P2)

**Goal**: the coordinator knows from the event that the worker asks and how to answer. The event's
type and body come with User Story 1.

**Independent Test**: compare type and `next` of `worker_question`, `stuck` and `worker_idle`; read the
user guide and the coordinator's list of events.

### Tests for User Story 3

- [ ] T012 [US3] [U21][A13] Write a failing test in `crates/micold-core/tests/role_prompt_contract.rs`: the coordinator prompt names `worker_question` and `send_session_input` for it (FR-014); confirm a supervisor test shows a silent turn is still `stuck` (existing behaviour, green).

### Implementation for User Story 3

- [ ] T013 [US3] [U21] Add the entry under *Your inbox* in `crates/micold-core/prompts/coordinator.md`, as contracts/agent-tools.md words it; no other prompt changes.
- [ ] T014 [US3] Update `docs/user-guide/agent-tools.md` as contracts/agent-tools.md lists: the row in the table of worker events, the sentence on the 30 seconds, and *Pull requests the runtime watches* (FR-014).

**Checkpoint**: all three stories work.

---

## Dependencies & Execution Order

- T001 → T002; T003 → T004. Phase 2 blocks the stories.
- US1: T005, T006, T007 (need T004) → T008 (needs T002), T009. T005 goes green after T009.
- US2: T010 (after T009) → T011.
- US3: T012 → T013 → T014.

## Parallel opportunities

T001 and T003; T006 and T007 (daemon and orchestrator). Polish has no code: the quickstart run is the
milestone's **Verify**.

## Implementation Strategy

US1 first, then the guards of US2, then the words of US3. All three ship in one pull request: US1
alone would wake the coordinator for turn ends that US2 rules out.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Worker questions reach the coordinator 🎯 MVP

- **Tasks**: T001–T014
- **Deliverable**: a worker whose turn ends with a question, with none open, gets its coordinator a `worker_question` event with the question text within 10 seconds, in place of `worker_idle`.
- **Satisfies**: US1 acceptance scenarios 1–6; US2 acceptance scenarios 1–5; US3 acceptance scenarios 1–2; FR-001–FR-014
- **Verify**: quickstart.md steps 1–4
- **Depends on**: —
- **Tier**: full
