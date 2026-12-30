# Tasks: Wake a coordinator only when it can act, and group inbox events

**Input**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/inbox-wake.md](contracts/inbox-wake.md), [quickstart.md](quickstart.md)

**Tests**: mandatory and test-first (Constitution I, FR-021). Each test task is run and seen failing before the task that makes it pass.

**Paths**: `C` = `crates/micold-core/src/coordination`, `O` = `crates/micold-orchestrator/src/coordination`, `T` = `crates/micold-orchestrator/tests/orchestrator`. Unit tests are inline in the named source file unless a task says otherwise.

## Phase 1: Setup

None: no new crate or dependency.

## Phase 2: Foundational (classes, marks and the rule)

No behaviour changes in this phase, except that a withdrawn message leaves the inbox (nothing withdraws yet).

- [ ] T001 Write failing tests in new `C/wake.rs` (declare the module in `C/mod.rs`) for FR-001, FR-002, FR-010: every type of spec.md *Which message has which class* with its class through `class_of(&NewMessage)`; both cases of `worker_back` (body field `resumed`; without the field *grouped* when `next` starts with "its session did not resume", else *quiet*) and of `worker_no_room` (`task` null: *grouped*, else *quiet*); an unreadable body is *grouped*; an unknown stored type, every `question`, `done` and answer notice are *now*; `parse` and `as_str` agree over `CoordinatorEvent::ALL` (research R1, R2)
- [ ] T002 Implement `WakeClass` (`Now`, `Grouped`, `Quiet`), `GROUPED_SECS = 60`, `QUIET_SECS = 1800`, `CoordinatorEvent` (`as_str`, `parse`, `ALL`, `class(body)` with a `match` without wildcard) and `class_of` in `C/wake.rs`
- [ ] T003 Make every sender to a coordinator take `CoordinatorEvent`: split `O/messages.rs#event` (the constructor behind `store_event*` and behind the direct calls in `announce.rs`, `auto_fix.rs`, `hand_offs.rs`, `holds.rs`, `unit_supervision.rs`, `worker_pods.rs`, `worker_proposals.rs` and `operations/report_not_ready.rs`), and `store_event`/`store_event_for` with it, into an enum form for the coordinator's inbox and a text form for a worker's session (a type that goes to both uses `as_str`; a sender whose target session is optional picks the form by it). Replace the coordinator event type constants and the literals `stuck`, `context_full`, `escalated` in `O/` and the coordinator types of `C/pr_monitor.rs`; add `"resumed"` to the `worker_back` body in `O/worker_pods.rs`. The user-only worker-setting question in `O/worker_proposals.rs` is built on `event` but is no event of the inbox and has no class: it takes the text form. First write a failing test in `O/messages.rs` that no source file under `O/` contains `kind: MessageKind::Event` but `messages.rs` and `operations/record_parent_input.rs` (`parent_input` is history and has no class) (FR-021). A type found to reach a coordinator that spec.md's table does not name gets a variant of class *now* and a row in that table
- [ ] T004 Add `crates/micold-orchestrator/migrations/sqlite/0051_wake_classes.sql` and `migrations/postgres/0051_wake_classes.sql` as data-model.md says: `message_state.listed_at BIGINT NULL`, `message_state.withdrawn_at BIGINT NULL`, and table `capacity_offers` (`tenant_id TEXT`, `message_id TEXT`, `task_id TEXT` as primary key; `coordinator_id TEXT`, indexed with `tenant_id`; `phase TEXT`; `held`, boolean as in the other tables). Add the fixtures `crates/micold-orchestrator/tests/fixtures/orchestrator/{sqlite,postgres}/v0051.sql` (from `v0050.sql`, with the two new `message_state` columns and a `capacity_offers` row), which `T/store_migrations.rs` requires. The table is used from T019 on. First write failing store tests on both dialects (`T/store_suite.rs`, `T/store_migrations.rs`) for the new fields and for `MessageStore::mark(ids, patch)`: all marks stored or none, `listed_at` overwrites, `withdrawn_at` keeps the first time. Then add the fields to `MessageState` and `StatePatch` and `mark` to the `MessageStore` trait in `C/message.rs` and implement them in `O/messages_store.rs`
- [ ] T005 Write failing tests in `C/wake.rs` for the *Derived* table of data-model.md (FR-003 to FR-009, FR-012): waiting, due (the second before and after: more than 60 and more than 1800 whole seconds; later events do not move it), outstanding, first line, can be repeated; a closed question, `asker_gone_at`, an acknowledged and a withdrawn message hold nothing back; a message from before the update (`listed_at` null) with and without `pointer_pending`; and `wake::line(reason)`, which says whether a line has to be typed for the first-line or the repetition reason (research R5, R7)
- [ ] T006 Implement `outstanding`, `first_line` and `can_be_repeated` in `C/wake.rs` as pure functions over `&[(StoredMessage, MessageState)]` and `now`; `inbox` in `C/message.rs` leaves out withdrawn messages; `needs_pointer` stays for workers. `type_line` judges through `line`, which takes the reason (first line or repetition) and uses the matching function

## Phase 3: User Story 1 - What waits for the coordinator still reaches it at once (P1)

**Goal**: one function types every line of a coordinator, and reading the inbox ends the outstanding line.

**Independent test**: each *now* type stored for an idle coordinator with an empty inbox types a line at once (spec US1 scenarios 1-5).

- [ ] T007 [US1] Write failing tests in `O/coordinator_wakes.rs` and `O/operations/read_inbox.rs`: `type_line` types with the count of the inbox and marks every counted message only after the line was typed; a session that is away or refuses marks nothing and leaves the coordinator asked; two callers at once type once; a *now* event that is only parked is typed on the next 1 second tick; `read_inbox` returns every class, also before it is due, sets `listed_at`, passes over withdrawn, unknown and foreign ids in `ack`, answers an empty inbox without error, and fails with `internal` when the marks cannot be stored (contract *`read_inbox` of a coordinator*; FR-008, FR-012, FR-018). Also: a *now* event flushes the waiting ones (count 4, no later line of their own, US1 scenario 3); a question answered after its line was typed holds nothing back (US1 scenario 5); a replayed coordinator event marks nothing
- [ ] T008 [US1] Implement `coordinator_wakes::type_line` and `watch` (research R5, R6: a loop of its own, spawned beside `retry_parked` in `O/messages.rs#watch_worker_exits`, a tick each second that types for the asked coordinators; each `type_line` is a blocking task the loop does not wait for; a set of coordinators being typed for). `pointers_of` in `O/messages.rs` returns a coordinator's pointer when `wake::first_line` says so and marks nothing; `store_quiet` is removed; `tell_in` sets `pointer_pending` for a worker only; `deliver_or_skip` in `O/coordinator_calls.rs` hands a coordinator's pointer to `type_line`; `Outbox::park` in `O/outbox.rs` only notes the coordinator as asked, and `holds_one_of` and the coordinator branch of `take_due` go; `untyped` in `O/queue.rs` covers workers only. The coordinator branch sits in `pointer_of`, which `pointer_again` also calls: `first_line`, and no patch
- [ ] T009 [US1] In `O/operations/read_inbox.rs` implement the contract's three steps with `MessageStore::mark`. Update the existing tests that expected a pointer from `store_event` for a type that is now *grouped* or *quiet*, and list each changed test in the commit message; tests of the worker's inbox stay unchanged (FR-019)

## Phase 4: User Story 2 - Events that arrive close together cause one wake-up (P1)

**Goal**: a due line is typed within 10 seconds, once, over restarts.

**Independent test**: several grouped events within 60 seconds type exactly one line (spec US2 scenarios 1-7).

- [ ] T010 [US2] Write failing tests in `O/coordinator_wakes.rs` for the look: a due grouped event is typed, one that is not due is not; nothing is typed while the session is not up and one line follows when it is back; a daemon that does not answer delays no other coordinator's due line; a removed coordinator gets none; a stop between typing and marking repeats that line once
- [ ] T011 [US2] Write failing end-to-end tests in new `T/coordinator_wake.rs` (add the module to `T/main.rs`), real orchestrator and daemon over sockets, moving `created_at` back instead of waiting: a question and a `done` for an idle coordinator type at once; ten grouped events type one line (SC-002); a restart of the orchestrator and one of the coordinator's session with a grouped and a quiet event waiting lose nothing and type no extra line (FR-011, SC-005). Also: quiet events alone type nothing for 30 minutes and one line after (US3 scenarios 1 and 2, SC-004), and a steady stream of grouped events types at most one line a minute when the inbox is read and acknowledged (SC-003)
- [ ] T012 [US2] Implement the look in `O/coordinator_wakes.rs`: the first tick of `watch` and every second one after it run `look` over all live coordinators, which types a first line while the session is up; remove the call of `coordinator_wakes::look` from `board_tick` in `O/queue.rs`

## Phase 5: User Story 3 - An event that needs no action wakes nobody, but does not wait for ever (P1)

**Goal**: quiet events wait 30 minutes; the repetitions cover only what FR-009 names.

**Independent test**: quiet events alone type nothing for 30 minutes and one line after (spec US3 scenarios 1-9).

- [ ] T013 [US3] Write failing tests in `O/coordinator_wakes.rs` and `T/coordinator_wake.rs` for research R7 and FR-009: the repetition set; back and 30 seconds at rest, once for each message; a quiet event that was returned types nothing; a quiet event that arrives while a line is outstanding types nothing in its first 30 minutes and one line after; `owed` keeps a repetition that could not be typed; a line typed just after the session is back is not followed by a second one; the mark "reminded" outlives a line for another message
- [ ] T014 [US3] Implement the repetitions in `O/coordinator_wakes.rs`: `Row` keeps today's rules over `wake::can_be_repeated`, with `owed`, the last typing (session, time, number) and the kept "reminded" mark (research R7); a first line wins over a repetition in the same look and is the only one that marks

## Phase 6: User Story 5 - Users and agents can look up what wakes a coordinator (P3)

Ships with M1, because the guide changes with the behaviour (Constitution VII).

- [ ] T015 [US5] Write a failing test `crates/micold-core/tests/coordinator_event_guide.rs` (wire it into `crates/micold-core/tests/main.rs`; the table sits between `<!-- coordinator-events:start -->` and `<!-- coordinator-events:end -->`; reuse `marked_section` of `tests/support/marked_table.rs` and add to that helper a row reader for any number of columns, as `rows()` takes two) that holds the guide's marked table in `docs/user-guide/agent-tools.md` equal to `CoordinatorEvent::ALL` with its classes in both directions (contract *The guide's table*, SC-008), and a failing test in `C/briefing.rs` that each coordinator briefing has the sentence of FR-020. Add `/docs/user-guide/agent-tools.md -micold-docs` to `.gitattributes` beside the other exceptions, since a test now reads the page; run `bash scripts/tests/documentation-set.test.sh`
- [ ] T016 [US5] Write the table and the text on the 60 seconds and the 30 minutes under *Being told a message is waiting* in `docs/user-guide/agent-tools.md`, the table between the `coordinator-events` markers of T015 (columns `Message`, `Wakes the coordinator`, `When it comes`; `worker_back` and `worker_no_room` two rows each; rows for questions, dones and notices; second column `at once`, `within about a minute` or `not by itself`), and add the sentence of FR-020 (an event without a need for action can arrive late and together with others) to the briefings in `C/briefing.rs` and to the `read_inbox` description in `crates/micold-core/src/platform/mcp/tools.rs`. Rewrite what becomes false on the page: *Being told a message is waiting* separates the worker (unchanged) from the coordinator (`read_inbox` ends the outstanding line; repetitions as FR-009), and the sentences that each change wakes an idle coordinator and that `compacted` wakes nobody

## Phase 7: User Story 4 - The coordinator is not told again what it knows, nor what is no longer true (P2)

**Goal**: `stuck` and `capacity_free` are withdrawn when out of date and not repeated.

**Independent test**: the same silence twice, a silent worker that goes on within the window, and the same room taken away and given back (spec US4 scenarios 1-9).

### `stuck`

- [ ] T017 [US4] Write failing tests (research R8; FR-013, FR-014, FR-018, FR-019): in `C/unit_ladder.rs` for a pure `silence_over` (unit not running or parked, session ended or restarted after the start of the silence, last activity later); in `O/unit_supervision.rs` for one `stuck` per silence also with a new supervisor, and a restart after two silences as today; in `O/coordinator_wakes.rs` for the withdrawal before lines are judged; in `T/coordinator_wake.rs` for a silent worker that goes on before the window ends typing nothing (SC-007). Today's tests of the ladder stay unchanged. Also the same silence reported 10 times types at most one line (SC-006)
- [ ] T018 [US4] Implement `silence_over` in `C/unit_ladder.rs`, `active_at` and `ended_at` in the rows of `UnitSupervisor` and the check that no earlier `stuck` of the unit began at or after the last activity (`O/unit_supervision.rs`), and the withdrawal of an unacknowledged `stuck` (start of silence from the request id `<unit>:stuck:<last activity>`) in the look of `O/coordinator_wakes.rs`; `assess`, the ladder and `stuck_sent_at` stay

### `capacity_free`

- [ ] T019 [US4] Write failing tests (research R9, R10; FR-015 to FR-018): in `C/queue.rs` for the pure functions "startable now", "not startable for another reason than room" and "covered" (one `message_id` has all (task, phase), rows `held`, acknowledged, not withdrawn; two offers whose union would cover do not), and each row of the table of R10; in `T/store_suite.rs` for the store of `capacity_offers` on both dialects
- [ ] T020 [US4] Implement the pure functions in `C/queue.rs` (`look` takes the offers that count and room as yes, no or unknown, and returns what is withdrawn, spent, covered and what `held` becomes) and new `O/capacity_offers_store.rs` (rows written with the message, deleted as R9 says, also a method that drops a coordinator's rows, called beside `prs.remove_coordinator` in `O/coordinator_runtime.rs`, with its case in the store test of T019)
- [ ] T021 [US4] Write failing tests in `O/announce.rs` and `T/queue.rs` for the sender with pods of their own: withdrawn and then room gives a new offer; room that goes and comes gives none; one more task gives one that names all; every task cancelled in the quiet time withdraws; an acknowledgement in the quiet time covers nothing; a hold and release in the quiet time gives a new offer; a withdrawn offer does not hold back the next. Also the same acknowledged offer with room taken and given back 10 times types no further line (SC-006)
- [ ] T022 [US4] Implement it in `O/announce.rs` and `O/beside_store.rs` (offer rows, withdrawals, deletions and the forgetting of `told_at` in the transaction it has; `Looks::look` calls `announce` with room unknown instead of returning early when the template or cluster was not read; `unread` leaves out withdrawn offers; a covered list sets `told_at` and sends nothing)
- [ ] T023 [US4] Write failing tests in `O/queue.rs` for the sender without pods of their own: the same cases as T021 that apply; a restart whose daemon links late withdraws nothing, and one whose daemon never links withdraws after `RESUME_WINDOW` (15 minutes); the request id gets `:w<n>` after n > 0 withdrawn offers. Add one end-to-end case to `T/coordinator_wake.rs`: an acknowledged offer whose room goes and returns types no line, and one more task gives one line (US4 scenarios 6 and 7)
- [ ] T024 [US4] Implement it in `O/queue.rs#emit_capacity_free` and `board_tick`, with the start time of the process and the daemons online since then passed by the capacity watch in `O/messages.rs#watch_worker_exits`; `untold` leaves out withdrawn offers, and a withdrawal marks the coordinator as refused for capacity again
- [ ] T025 [US4] Write a failing test and then implement in `O/operations/start_task.rs`: the coordinator's `start_task` deletes all its offer rows, whether it starts a task or is refused; auto-start does not
- [ ] T026 [US4] Add to `docs/user-guide/agent-tools.md`, beside the table of T016, what withdrawn events are (`stuck`, `capacity_free`) and when an offer is not sent again. Rewrite the sentence on when `capacity_free` arrives and the `stuck` row of the event table (withdrawn, once for each silence)

## Dependencies

- Phase 2 before all others: T001 -> T002 -> T003 -> T004 (both edit `O/messages_store.rs`); T005 (needs T002, T004) -> T006.
- US1 (T007-T009) before US2 (T010-T012) before US3 (T013, T014): they share `O/coordinator_wakes.rs`.
- US5 (T015, T016) needs T002.
- US4 (T017-T026) needs M1. `stuck` (T017, T018) and `capacity_free` (T019-T025) are independent of each other; T026 needs T016.

## Parallel opportunities

Few: most tasks share `O/coordinator_wakes.rs` or `O/queue.rs`. In US4 the `stuck` and `capacity_free` halves can run side by side.

## Implementation Strategy

MVP is US1. It does not ship alone: US1, US2 and US3 are one mechanism (one rule decides when any line is typed), so M1 holds all three with their guide text. Work test-first in task order. [quickstart.md](quickstart.md) §A is part of each milestone's **Verify**; §B needs the kind stack and changes no code, so the close unit takes it.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

M1 is larger than a usual milestone (16 tasks, and likely over 800 changed lines) and is not split: the classes, the marks and the rule of phase 2 show nothing on `main` alone, and US1 to US3 are one rule that types every line. An implementing unit that runs out of context hands over in the ledger.

### M1 — Classes, grouping and quiet events 🎯 MVP

- **Tasks**: T001–T016
- **Deliverable**: a coordinator is woken at once for what waits for it, once after about a minute for grouped events, and for quiet events only after 30 minutes; the agent-tools guide lists each event with its class.
- **Satisfies**: US1 scenarios 1–5; US2 scenarios 1–7; US3 scenarios 1–9; US5 scenarios 1–2; FR-001–FR-012, FR-019, FR-020 (all but withdrawn events), FR-021 (all but withdrawal, `stuck` and `capacity_free`); SC-001–SC-005, SC-008
- **Verify**: `scripts/dev/build-lock.sh cargo test -p micold-orchestrator --test orchestrator coordinator_wake` and `scripts/dev/build-lock.sh cargo test -p micold-core coordinator_event_guide`
- **Depends on**: —
- **Tier**: full

### M2 — Nothing out of date and no repeats

- **Tasks**: T017–T026
- **Deliverable**: a `stuck` or `capacity_free` that is no longer true leaves the inbox, and the same silence or the same unused offer wakes the coordinator once.
- **Satisfies**: US4 scenarios 1–9; FR-013–FR-018, the rest of FR-020 and FR-021; SC-006, SC-007
- **Verify**: `scripts/dev/build-lock.sh cargo test -p micold-orchestrator --test orchestrator coordinator_wake` and `scripts/dev/build-lock.sh cargo test -p micold-orchestrator coordination::`
- **Depends on**: M1
- **Tier**: full
