---
feature: 2901-worker-question-event
loop: outside-in
profile: .specify/memory/tdd-profile.md
spec_criteria: 13
planned_at: e81cfda02
updated_at: e81cfda02
suite_baseline: unknown
---

# Test List: a worker turn that ends with a question is surfaced to the coordinator

## Outer loop: acceptance behaviors

Only A1 to A3 run through a real orchestrator and daemon. The others run at the composed
supervisor over its store, with daemon summaries given to it, which is weaker than end to end.

| id | behavior | traces | kind | state | test |
|----|----------|--------|------|-------|------|
| A1 | A turn that ends with a question puts one `worker_question` with worker, task and text in the inbox within 10 s and wakes the coordinator | US1-1 | example | PENDING | crates/micold-orchestrator/tests/unreported_pr.rs |
| A2 | A worker left idle after its question gets no second event and no `worker_idle` | US1-2 | example | PENDING | crates/micold-orchestrator/tests/unreported_pr.rs |
| A3 | An answer by `send_session_input` starts a turn whose question raises a new event | US1-3 | example | PENDING | crates/micold-orchestrator/tests/unreported_pr.rs |
| A4 | The event comes in every task phase and without a task, for a worker that is not parked | US1-4 | example | PENDING | `unit_supervision.rs` tests |
| A5 | A question followed by a list of choices arrives with the choices | US1-5 | example | DONE | `closing_question.rs` tests |
| A6 | "Should I merge? I recommend yes." arrives with both sentences | US1-6 | example | DONE | `closing_question.rs` tests |
| A7 | A turn end without a question gives no event, and `worker_idle` at the time of today | US2-1 | example | PENDING | `unit_supervision.rs` tests |
| A8 | A turn end with an open question gives no event, also after that question is closed | US2-2 | example | PENDING | `unit_supervision.rs` tests |
| A9 | A turn end after which something was sent to the worker gives no event | US2-3 | example | PENDING | `unit_supervision.rs` tests |
| A10 | A prompt, an interrupted, failed or cut-off turn gives no event | US2-4 | example | PENDING | `structured_input.rs`, `unit_supervision.rs` tests |
| A11 | A parked worker or a session that is no worker gives no event | US2-5 | example | PENDING | `unit_supervision.rs` tests |
| A12 | The event is typed `worker_question`, marks the worker's words and says how to answer | US3-1 | example | PENDING | `unit_supervision.rs` tests |
| A13 | A worker silent in its turn for the silent window is still `stuck` | US3-2 | example | PENDING | `unit_supervision.rs` tests |

## Inner loop: unit behaviors

### `crates/micold-core/src/sessions/closing_question.rs`

| id | behavior | traces | kind | state | test |
|----|----------|--------|------|-------|------|
| U1 | A last paragraph with a sentence ending in `?`, `？` or `؟` is a question; emphasis, closing quotes and brackets after the mark are ignored; `？` needs no space | FR-002 | example | DONE | a_last_paragraph_with_a_question_is_one, marks_quotes_and_brackets_after_the_question_mark_do_not_hide_it, the_question_marks_of_other_scripts_count |
| U2 | No question for: no text, a statement, a question only in an earlier paragraph, a mark inside a word or in inline or block code, a following paragraph that is no list | FR-002 | example | DONE | a_text_that_ends_without_a_question_has_none, a_question_mark_in_a_word_or_in_code_does_not_count |
| U3 | A list counts by its last item (with nested items) or the paragraph directly before it, and by no earlier item | FR-002 | example | DONE | a_list_counts_by_its_last_item_or_the_paragraph_before_it |
| U4 | A trailing code block is left out and the rule applied to the block before it, also a list | FR-002 | example | DONE | a_code_block_at_the_end_is_left_out |
| U5 | The text starts at the paragraph, else the list, that holds the question and runs to the end | FR-003 | example | DONE | the_text_starts_where_the_question_does_and_runs_to_the_end |
| U6 | 2,000 characters stay whole; 2,001 are cut with `[…]` to at most 2,000 | FR-004 | example | DONE | two_thousand_characters_stay_whole_and_one_more_is_cut |
| U7 | A cut keeps the end of the last question up to its mark, with long text before, after or both, or a question over the limit, and splits no grapheme | FR-004 | example | DONE | a_cut_keeps_the_last_question_up_to_its_mark, a_cut_splits_no_grapheme |

### `crates/micold-core/src/platform/protocol/messages.rs`

| id | behavior | traces | kind | state | test |
|----|----------|--------|------|-------|------|
| U8 | `SessionSummary::closing_question` round-trips; an older frame without it reads as none; the protocol version is 138 | FR-001 | example | DONE | a_session_summary_carries_its_closing_question_and_reads_an_older_frame_as_none, the_protocol_version_is_the_one_the_schema_hash_pins |

### `crates/micold-daemon (structured.rs, input_driver.rs, state.rs)`

| id | behavior | traces | kind | state | test |
|----|----------|--------|------|-------|------|
| U9 | A turn end with a question puts text and end time on the summary; a new turn clears it | FR-001, FR-006 | example | PENDING |  |
| U10 | A token in the question is masked in the summary | FR-013 | example | PENDING |  |
| U11 | An error, an interrupted turn, a process end or a delivery of a queued message leaves no question | FR-006, FR-007 | example | PENDING |  |

### `crates/micold-orchestrator/src/coordination/unit_supervision.rs`

| id | behavior | traces | kind | state | test |
|----|----------|--------|------|-------|------|
| U12 | Told on the first look, at the second of the turn end, also with a background agent running or after `context_full` | FR-001, FR-010 | example | PENDING |  |
| U13 | Messages or board that cannot be read: nothing else is told and the next look tries again | FR-001 | example | PENDING |  |
| U14 | One event per turn end over many looks, a new supervisor and a pointer that failed; a second turn end is told; each worker's event goes to its own coordinator only | FR-008 | example | PENDING |  |
| U15 | A told turn end has no `worker_idle` and no `look_up`, and a lookup of the turn end before is dropped | FR-009 | example | PENDING |  |
| U16 | The pointer of the event is in the outbox | FR-011 | example | PENDING |  |
| U17 | Passed over at a prompt, cut off, in a turn again, parked, unparked since, ended, or without a unit | FR-007 | example | PENDING |  |
| U18 | Passed over with a question pending, or one answered, dismissed or orphaned after the end; a message after the end passes it over, one before does not, also with a daemon clock ahead | FR-006 | example | PENDING |  |
| U19 | After a passed-over turn end `worker_idle` comes at the time of today | FR-012 | example | PENDING |  |
| U20 | The body has `task` or null, `ref`, `cause`, `question`, `next`; text that JSON escapes stays readable | FR-003, FR-005 | example | PENDING |  |

### `crates/micold-core/prompts/coordinator.md`

| id | behavior | traces | kind | state | test |
|----|----------|--------|------|-------|------|
| U21 | The coordinator prompt names `worker_question` and answering it with `send_session_input` | FR-014 | example | PENDING |  |

## Invariants and edge cases still to place

None. The question text is not logged (FR-013): asserted on the captured log in the A1 case.

## Out of scope

- The user guide (FR-014): prose, checked by review.
- What the spec's *Out of scope* lists: worker prompts, `answer_question`, judging questions, terminal mode.

## Verification commands

- Single test: `scripts/dev/build-lock.sh cargo test --test {file} {name} -- --exact`
- Unit test in `src/`: `scripts/dev/build-lock.sh cargo test -p {crate} --lib {module}::tests::{name} -- --exact`
- Full suite: `scripts/dev/build-lock.sh cargo test --workspace` (left to CI, CLAUDE.md)
- Coverage: `mise run coverage-diff`
- Mutation (changed files): `mise run mutants-diff`
