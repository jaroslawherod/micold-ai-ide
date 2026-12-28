# Tasks: A worker's unreported pull request is monitored, and the worker is told to report it

**Input**: [spec.md](spec.md), [plan.md](plan.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/agent-tools.md](contracts/agent-tools.md), [quickstart.md](quickstart.md)

**Tests**: mandatory (Constitution I). Each test task is written first and seen to fail before the task that makes it pass.

**Paths**: `core/` is `crates/micold-core/src/`, `orch/` is `crates/micold-orchestrator/`.

**Order**: the three stories share one code path, so all three ship together (see *Milestones*).

## Phase 1: Setup

No setup: no new crate or dependency.

## Phase 2: Foundational (blocking)

- [x] T001 [P] Write failing unit tests for `newest_open(list, branch)` in `core/review/pull_request.rs`: the first of a `parse_list` answer (newest first) that is `Open` or `Draft` and whose `head_branch` is `branch`; none for closed, merged, another head, a fork and the default branch (both through `parse_list`)
- [x] T002 Implement `newest_open(list, branch) -> Option<&BranchPullRequest>` in `core/review/pull_request.rs`, with `list_args` and `read_list_outcome` unchanged
- [x] T003 [P] Write failing tests of the step function in the new module `core/coordination/turn_lookup.rs`, one per row of data-model.md, *In memory*
- [x] T004 Implement the step function in `core/coordination/turn_lookup.rs` with `LOOKUP_SECS = 25` and no clock, and declare it in the module list of `coordination`
- [x] T005 [P] Write failing store tests in `orch/tests/orchestrator/pr_monitors.rs`, run on both dialects: every row of data-model.md, *Stored* (`register` and `monitor_only`, new `linked_seq` only where the table says, `Registered::Elsewhere` for another coordinator); a marked link is absent from `Facts::prs` and `readiness` and present in `links()`, `monitor_value` and `mark_children`; a marked link with green checks moves, blocks, makes ready and merges nothing in a project without approval, also after an earlier report
- [x] T006 Add `0044_only_monitored_links.sql` (`only_monitored BIGINT NOT NULL DEFAULT 0` on `pr_monitor_units`) to `orch/migrations/sqlite` and `orch/migrations/postgres`, with the `v0044.sql` seed fixtures under `orch/tests/fixtures/orchestrator/` for both dialects
- [x] T007 In `orch/src/coordination/pr_monitors_store.rs` add `Link::only_monitored`, make the link insert of `register` clear the mark with the new `linked_seq` and leave an unmarked link as it is, and add `monitor_only` in the same transaction code (a marked link when there is none, no change else)
- [x] T008 Leave marked links out of the `Facts::prs` query in `orch/src/coordination/board_store.rs` and out of `pr_watch::readiness` in `orch/src/coordination/pr_watch.rs`; `monitor_value`, `pr_row` and `mark_children` keep them (FR-003)

**Checkpoint**: core and store tests pass; no behaviour changed for agents.

## Phase 3: User Story 1 - A forgotten report is noticed (P1)

**Goal**: an unreported ready pull request on the task's branch is monitored at the unfinished turn end, and the worker is reminded once.

**Independent test**: quickstart.md step 4.

### Tests

- [x] T009 [P] [US1] In `crates/micold-e2e/src/trackers/fake_github.rs` let `POST /__pr` take an optional `branch` and `fork`; the `p0: pullRequests` answer holds the scripted pull requests of the asked repository and branch, and today's fixed one when none is scripted for it
- [x] T010 [US1] Write the failing end-to-end test `orch/tests/unreported_pr.rs` with its `[[test]]` entry in `orch/Cargo.toml` (`autotests = false`): real orchestrator, daemon and sockets; the cases run at the same time because each waits out the real 30 s. Reported after the reminder: within 2 minutes `get_pr` answers and the worker has one `unreported_pr`, its task in IMPLEMENT also with green checks in a project without approval, one list request and no write seen by the fake GitHub; `report_pr` then moves it to CI. Ignored: the next turn end brings `worker_idle` and no second `unreported_pr`. Draft: `worker_idle`, `get_pr` answers, no message to the worker; once made ready, one `unreported_pr` at the next turn end
- [x] T011 [US1] Write failing service tests in `orch/src/coordination/operations/monitor_unreported.rs`, with the repository source and runner injected as for `poll_once`: a ready one is linked with the mark and gives one `unreported_pr` with the body of contracts/agent-tools.md and its pointer in the outbox; a second lookup, a new head and new stores over the same database (a restart) send none; a stored event whose pointer could not be made gets it at the next lookup, and one that is outstanding or acknowledged gets none; newest per repository; several repositories with one unreadable; a newer one after a closed one; a watch without a task gets linked; the task's phase and `reported_at` stay
- [x] T012 [US1] Write failing supervisor unit tests in `orch/src/coordination/unit_supervision.rs`: `look_up` is called once when the idle notice is due for a task that awaits a report, no notice is told while it runs, the next spell looks again, and after a message to the worker the notice of the same spell comes 30 s later and not before; and failing tests of `Loaded::awaits_report` in `orch/tests/orchestrator/board.rs` on both dialects (PLAN, hold, pause, reported open, only-monitored and closed pull request)
- [x] T013 [US2] Write failing service tests in `orch/src/coordination/operations/monitor_unreported.rs`: a draft is linked with the mark and sends the worker nothing; once ready it gives one `unreported_pr`; with a draft in one repository and a ready one in another, only the ready one does
- [x] T014 [US3] Write failing service tests in `orch/src/coordination/operations/monitor_unreported.rs`: none open, closed, merged, fork, other head, default branch and another coordinator's monitor link and send nothing; no token and a failing GitHub end quietly, the log names task, repository and `ReadingFailure` and no token; a request that does not answer is given up at 20 s; a hold, a report, a question and new work that arrive during the lookup drop its result, and a report at the same time leaves one monitor without the mark. In `orch/src/platform/runtime.rs`: the starter function of T019 returns while the scripted runner still blocks, and a panicking or early-ending job still releases the notice
- [x] T015 [US3] Write failing supervisor unit tests in `orch/src/coordination/unit_supervision.rs`: the notice goes out after `Ended` and at 25 s, and `lookup_found` is `Drop` after that, for a session that works, stands at a prompt, runs a background agent or ended another turn; no `look_up` for PLAN, hold, parked, open question, permission prompt, a turn cut off by a restart, a running background agent, a report in the turn, and a worker with no task of a queue

### Implementation

- [x] T016 [US1] Add `Loaded::awaits_report(task)` in `orch/src/coordination/board_store.rs` (`wants_session`, phase IMPLEMENT, no open pull request in `Facts::prs`); fill `About::awaits_report` in `queue::about` (`orch/src/coordination/queue.rs`)
- [x] T017 [US1] In `orch/src/coordination/unit_supervision.rs` add `Telling::look_up: &dyn Fn(&StoredUnit, &str)`, keep the `turn_lookup` state in the unit's row, give the step `Due` in `spell` after every check of today and for the idle event only, and add `lookup_found` and `lookup_ended` (fit: plan.md section 3)
- [x] T018 [US1] Implement one lookup in `orch/src/coordination/operations/monitor_unreported.rs` as plan.md section 4 says: `source_in` per repository, all asked at once with a 20 s limit each for `unit.record.worktree`; `newest_open`; the conditions and `Found`; `monitor_only`, wake, announce; for each ready one of this coordinator without an earlier message, `store_event_for` the worker's session and park the pointer, and for one with a message park what `pointer_again` returns
- [x] T019 [US1] Wire in `orch/src/platform/runtime.rs`: `unit_supervision` becomes an `Arc`, `Shared::observe_unit` starts the lookup with `spawn_blocking` through a small starter function that takes the repository source and runner (the seam for T014's blocking runner), and a guard observes `Ended` on every return and on a panic

**Checkpoint**: T010 to T012 pass.

## Phase 4: User Story 2 - A draft is monitored without a word to the worker (P1)

**Goal**: a draft is readable with `get_pr` and wakes nobody but the coordinator (FR-004).

**Checkpoint**: T013 passes with T016 to T019; fix what it still shows.

## Phase 5: User Story 3 - Nothing changes where there is nothing to monitor (P1)

**Goal**: without such a pull request, or in an excluded state, a turn end goes as today (FR-007, FR-008, FR-009, FR-011, FR-013).

**Checkpoint**: T014 and T015 pass; fix what they still show.

## Phase 6: Documentation

- [x] T020 Update `docs/user-guide/agent-tools.md` (the paragraph on `report_pr` and phases with the `unreported_pr` event, the `worker_idle` row, the PR tools section) with the three points of contracts/agent-tools.md (FR-015)

## Dependencies & Execution Order

Phase 2 before Phase 3; T001→T002, T003→T004, T005→T006→T007→T008. In Phase 3: every test task (T010 to T015) is written and seen to fail before T016 to T019; T009→T010; T016→T017→T018→T019. T020 needs none of the code but ships with it.

## Parallel Example

T001, T003 and T005 touch separate files and can be written together; so can T009 beside them.

## Implementation Strategy

One pull request. Phase 2 first, then US1 test-first with the two stories that bound it, then the guide. US1 is not merged without US2 and US3.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Monitor the unreported pull request and remind its worker 🎯 MVP

- **Tasks**: T001–T020
- **Deliverable**: when a worker ends its turn with an unreported open pull request on its task's branch, `get_pr` answers for it; the worker of a ready one is told once to call `report_pr`; no task moves and nothing is merged without that call.
- **Satisfies**: US1 acceptance scenarios 1–7; US2 1–2; US3 1–6; FR-001, FR-002, FR-003, FR-004, FR-005, FR-006, FR-007, FR-008, FR-009, FR-010, FR-011, FR-012, FR-013, FR-014, FR-015; SC-001, SC-002, SC-003, SC-004, SC-005, SC-006
- **Verify**: quickstart.md steps 1–5
- **Depends on**: —
- **Tier**: full
