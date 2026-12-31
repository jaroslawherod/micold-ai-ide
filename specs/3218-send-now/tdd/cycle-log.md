# Cycle log: "Send now" (#3218)

There is no `test-list.md`: the tasks name their tests. One entry per test task.

- **T001/T002** red: `cargo test -p micold-core --lib sessions::structured::receipt` with a stub: `left: None right: Some(Receipt { … state: Queued })`; `user_message`: 3 failed, the line had no `uuid`. The golden line was written by hand before the code and not seen red apart: the filter named no target. Green: 299 of the core's structured, client_api and work_order unit tests.
- **T003/T004** red: `cargo test -p micold-core --test main`: `cannot find HandOverTime in messages`, `no variant named SendNow found for enum ClientMsg`, `QueuedSummary has no field named unsure` (types only, so the red is a compile error). Green: the whole target, 1900 passed; `tsc --noEmit` in packages/protocol and apps/client is clean; micold-daemon structured_input 26 and structured_input_saved 7 passed.
- **T005/T006**, with the `input.rs` and `turn.rs` part of T013 to T015, T017 and T018: red: `cargo test -p micold-core --lib sessions::structured::input`: `unresolved import input::Outgoing` (a compile error; the tests were never seen to fail on behaviour, all passed at the first run that compiled). Green: 150 of `sessions::structured`; the target's structured_input 30 passed with only its `pump` calls moved to `step`.

## Deviation from constitution I

Constitution I wants each test seen failing before its code. M1 did not do that for most behaviours: the golden
line of T001 was not seen red apart; T003/T004, and T005/T006 with their part of T013 to T018, saw only a compile error; and the tests of T008 to T020 were written with their code, but
for the one named below. The broken rules below show that the tests catch the faults; they do not show the order, and
they do not replace it. The user accepted this deviation for M1 on 2026-12-30
(option A on PR #3241, as the coordinator reports). From M2 on each test is written and seen red before its code.

## Rules broken on purpose (T008 to T020)

The tests of T008 to T020 were written with their code, not before it. So each rule was then broken in the code, the
tests were run, and the code was restored. The one test seen red before its code is
`a_message_started_after_a_turn_of_the_clis_own_is_received_after_all` (2 failures, then 60731cf18).

**Core** (`cargo test -p micold-core --lib -- sessions::structured client_api::content`), in `input.rs`, `turn.rs`, `saved_queue.rs`, `content.rs`:

| Broken rule | Test that failed |
|---|---|
| no hold on a return; wrong order of returns; an edit keeps `unsure`; a late `started` ignored, or taken for an edited entry; process end returns nothing | `messages_that_were_not_received_come_back_on_hold_in_their_order` |
| a returned opener forgotten at a `result`, or its turn not opened again | `a_message_started_after_a_turn_of_the_clis_own_is_received_after_all` |
| `step` writes a slash command in a turn | `a_command_sent_now_with_others_keeps_its_place_until_the_turns_end` |
| `send_now` takes a slash command in a turn | `a_slash_command_waits_for_the_turns_end` |
| an emptied queue stays on hold | `sent_now_on_hold_the_first_opens_a_turn_and_the_others_follow_it` |
| the last press first | six tests of `input.rs` |
| `received` not looked up | `a_repeat_is_done_already_and_a_gone_entry_is_refused` |
| a waiting message goes out beside a handed-over one | four tests of `input.rs` |
| `next` shown as `next_pause` | four tests of `input.rs` |
| the answer receives although receipts are known; a `result` receives without `started`; no answer receives | `a_turn_opener_is_received_by_the_answer_only_while_no_receipt_was_seen` |
| written in a turn before any receipt | `without_a_receipt_nothing_is_written_during_the_turn_and_it_opens_the_next` |
| written while an interrupt is asked | `nothing_is_written_while_an_interrupt_is_asked` |
| a `result` leaves the turn idle with messages written | `a_result_with_messages_left_opens_the_first_ones_turn_at_once` |
| the saved file is always version 2 | `a_marked_message_makes_the_file_version_two_and_both_are_read` |
| `UserSent` clears the stop mark | `a_message_received_after_a_stop_keeps_the_turns_mark` |

**Daemon** (`--test structured_input --test structured_input_saved`, and `--lib` for the capability):

| Broken rule | Test that failed |
|---|---|
| `Queues::held` not asked | `a_held_session_refuses_send_now` |
| no process is `gone`, not `not_running`; process end returns nothing | `a_process_that_dies_on_its_first_message_sent_now_returns_it` |
| a deferred model goes out before a hand-over in a turn | `a_picture_is_handed_over_unchanged_and_a_deferred_model_stays_behind` |
| a failed write returns nothing | `a_failed_write_of_a_message_sent_now_returns_it` |
| no step at the first receipt | `a_message_sent_now_before_the_first_receipt_is_written_when_it_comes` |
| handed-over messages are not saved | `a_message_sent_now_comes_back_marked_after_a_restart` |
| the answer does not receive | `without_receipts_a_message_sent_now_opens_the_next_turn` |
| `send-now/1` not announced | `the_announced_capabilities_include_send_now` |

**Orchestrator** (`--test orchestrator -- ws_send_now`):

| Broken rule | Test that failed |
|---|---|
| the name `session_held`; the name `needs_turn_end` | N8; N2 |
| the capability not checked | `a_daemon_without_send_now_is_refused_as_outdated` |
| `handed` not in the view | N1 to N5, N8 |
| the last press first | N2, N4, N7 |
| an edit keeps `unsure` | N6 |
| **Stop** does not hold | N3, N8 |

**Not caught at first.** These broken rules passed, or were not run. Each has a test now that fails on it:

| Broken rule | Test that fails now |
|---|---|
| a message sent behind a handed-over one, with no turn open, is delivered beside it | `a_message_sent_behind_one_sent_now_waits_also_with_no_turn_open` |
| a failed write does not return the message (core) | `a_message_whose_write_failed_comes_back_and_can_be_sent_now_again` |
| process start returns nothing; `to_save` leaves out the handed-over ones (core) | `messages_that_were_not_received_come_back_on_hold_in_their_order`, extended |
| `write_hand_over` does not wait for the message decided before it | `a_message_sent_now_is_written_after_the_ones_decided_before_it` in the daemon's `structured_session.rs`; the 20 presses of `messages_sent_now_are_written_in_the_order_of_the_presses` do not meet the race |
| `cancelled` returns nothing (not run at first: the script did not find the line) | the two `cancelled` tests of `input.rs`; two of `structured_input.rs` |

Two passed in the orchestrator's tests only: the next turn open at a `result`, and the hold on a return. The core's tests
above catch both; over the wire the first is a state of milliseconds, and N6's restart sets the hold again by itself. No test is missing.

**After review A.** Each fix came with its test, written together with it. Then each rule was broken alone and the test seen red:

| Test | Rule broken | Failure |
|---|---|---|
| `a_hold_made_by_a_return_ends_when_the_message_was_received_after_all` | the hold of a return does not end | still held |
| `an_edited_message_that_returned_stays_on_hold_when_another_was_received` | an edit leaves the hold to the return | not held |
| `a_restored_history_cut_off_after_a_stop_ends_its_turn` | a stop does not count as an open turn | the history ends with the stop |
| `a_turn_end_handled_late_leaves_the_next_turns_request_waiting` | a pending request is not looked at | `Working` for `AwaitingInput` |
| the same | the question of a turn that is not the last is kept | "Which way?" shown |
| the same | a withdrawn request does not let the open turn go on | `AwaitingInput` for `Working` |

## M2: each test seen red before its code

The red tests are committed before their code; the commit is named `test(3218): … (red)`.

| Task | Command | Red |
|---|---|---|
| T022 | `pnpm --filter @micold/client exec jest --selectProjects protocol -t "sent now\|send_now"` | 8 of 8 failed: `sendNow is not a function`; a stop drops `handed` |
| T023 | `pnpm --filter @micold/client exec jest tests/ui/kit.test.tsx -t 3218` | 3 of 3 failed: no reason, no divider, a disabled menu button is not disabled |
| T024, T028 | `… exec jest tests/features/sessions/transcript/queue.test.ts tests/i18n/refusal-reasons.test.ts` | 14 failed: `offersSendNow`, `offersSendAll`, `handedGroups`, `commandRuns` are not functions; three reasons have no text |
| T025, T026, T027 | `… exec jest tests/features/sessions/transcript/QueueCard.test.tsx` | 19 of 46 failed: no **Send now**, no **Send all now**, no menu, no `handed-row`, no sentence, the old hold hint. Four new ones passed at once, they say that a control is absent (no turn, older daemon, open edit, agent not running) |
| Review A, round 1 | `… exec jest` of `queue.test.ts`, `QueueCard.test.tsx`, `kit.test.tsx`; `pnpm --filter @micold/protocol test queue.test` | 4 failed: a lost take-back of a message sent now settles as `taken`; **Send now** stays enabled while its message is taken back; a menu that is disabled keeps its overlay entry (1 for 0); the mock takes commands only for sent |
| Review A, round 1 | `playwright test send-now --project=chromium` against the export before the fix | 3 failed, `toBeFocused` is `inactive`: after a removal that is cancelled at 390 px, after a refusal because the message is gone, after a refused **Send now** (the case kept is **Send all now**, run on the fix only) |

T030 ran for the first time after its code (T025 to T029) and passed: it is the end-to-end proof, not a red test.

No red run is on record for `2fe421012` (the two fixes of review A, round 2): it falls short of the commitment above
(`verification.md` F5) and cannot be redone.

## M3

- **T032** red (tests that compile before the types): `cargo test -p micold-core --test main -- schema_hash protocol_roundtrip`:
  76 passed, 3 failed (`the_protocol_version_is_the_one_the_schema_hash_pins`,
  `the_wire_changes_for_this_feature_cost_exactly_one_version_bump`, `the_interrupt_and_send_messages_are_in_the_hashed_source`).
- **T032** red with inert stubs: `cargo test -p micold-core --lib -- platform::client_api coordination::work_order sessions::structured::input`:
  167 passed, 5 failed (the empty `CAP_INTERRUPT_AND_SEND`, `interrupt_and_send` not a request kind, its JSON not read, the view
  field always false, `TurnEnded` without a wire name).
- **T032** green: the three filters above and `--test main`: 752 and 1932 passed; the stale schema was regenerated (`scripts/dev/api-types.sh`).
- **T033** red with a stub that answers `Ok(None)`: `cargo test -p micold-core --lib -- sessions::structured::input`: 18 passed, 6 failed (the six new tests).
- **T033** green: `-- sessions::structured`, 166 passed.
- **T034** red: `cargo test -p micold-daemon --test structured_input` (the five new cases): 0 passed, 5 failed (the request is not answered; the input does not say `interrupt_and_send`). `--lib announced_capabilities`: `send-now/2` missing.
- **T034** green: `cargo test -p micold-daemon --test structured_input`, 45 passed; `--lib` announced capability passed; clippy -D warnings of the daemon clean. One test line added: wait for both results before reading the turns (the events arrive after the idle input). `write_interrupt` needed no change: `unwritten.up_to` already covers a later written turn.
- **T035** red: `cargo test -p micold-orchestrator --test orchestrator -- ws_send_now`: 8 passed, 2 failed (N9 and the older daemon: the request is answered "not served yet"). Green: 10 passed; `older_daemon` of the tests now also drops `send-now/2`. The `holds` wake of `InterruptAndSend` has no test of its own.
- **T036** red: `jest queue.test.ts QueueCard.test.tsx refusal-reasons.test.ts` with the client project: 17 failed (no `offersInterrupt`, no menu item or dialog, `turn_ended` without a text); `--selectProjects protocol -t 3218`: 6 failed (`interruptAndSend is not a function`). The two cases that say the item is absent passed at once.
- **T036** green: `jest tests/features/sessions/transcript tests/i18n packages`, all passed; typecheck of the client and the protocol clean. Two test lines corrected (an undefined constant, an exact text match against a banner with its button).
- **T037** red: `jest queue.test.ts`: 1 failed (`offersInterrupt` of the message the turn was started for: expected false, received true); `cargo test -p micold-daemon --test structured_input interrupt_and_send`: 1 failed (`seen.busy() && !seen.hold`: the request interrupted and held). No commit of its own: tests and code are in 52be3179a.
- **T037** green: the same daemon filter 3 passed; `jest tests/features/sessions/transcript` 668 passed. The check is in `SessionInput::interrupt_and_send` (core), so `state.rs` needs nothing.
- **T038** is an end-to-end proof written after its code, not a red/green step: `playwright test --project=chromium send-now turn-queue`, 39 passed, 1 skipped (real orchestrator).
- **Review A, F1** (d8d44c439, no interrupt for a message being taken back): the test was written with the fix, not before it. Checked afterwards with the fix removed: `cannot be chosen for a message that is being taken back` fails (expected true, received false).
- **Review A, F2**: `every_request_that_wakes_a_worker_names_it` got the `interrupt_and_send` case; it covers code that was there, so it passed at once.
