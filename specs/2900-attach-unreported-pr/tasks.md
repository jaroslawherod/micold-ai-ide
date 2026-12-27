# Tasks: A worker's open pull request is attached to its task

**Input**: [spec.md](spec.md), [plan.md](plan.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/agent-tools.md](contracts/agent-tools.md), [quickstart.md](quickstart.md)

**Tests**: mandatory (Constitution I). Each test task is written first and seen to fail before the task that makes it pass.

**Paths**: `core/` is `crates/micold-core/src/`, `orch/` is `crates/micold-orchestrator/`.

**Order**: the three stories share one code path. US1 alone would attach where US2 and US3 forbid it, so all three ship together (see *Milestones*).

## Phase 1: Setup

No setup: no new crate or dependency.

## Phase 2: Foundational (blocking)

- [ ] T001 [P] Write failing unit tests for `newest_open(list, branch)` in `core/review/pull_request.rs`: the first of a `parse_list` answer (newest first) that is `Open` or `Draft` and whose `head_branch` is `branch`; none for closed, merged, another head, a fork and the default branch (both through `parse_list`)
- [ ] T002 Implement `newest_open(list, branch) -> Option<&BranchPullRequest>` in `core/review/pull_request.rs`, with `list_args` and `read_list_outcome` unchanged
- [ ] T003 [P] Write failing tests of the step function in the new module `core/coordination/turn_lookup.rs`, one per row of data-model.md, *In memory*: `LookUp` once per spell key and again for a new key; `Hold` while `Asking` under 25 s and while `Attaching`; `Tell` at 25 s, when no report is awaited, and in `Over`; `Go` and `Drop` for `Found` and `Attach` (other spell, not fit, too late); `Ended` says whether the spell counts as told, and in `Over` or with another key changes nothing
- [ ] T004 Implement the step function in `core/coordination/turn_lookup.rs` with `LOOKUP_SECS = 25` and no clock, and declare it in the module list of `coordination`
- [ ] T005 [P] Write failing store tests in `orch/tests/orchestrator/pr_monitors.rs`, run on both dialects: every row of data-model.md, *Stored* (`register`, `monitor_only`, `set_only_monitored` both ways, new `linked_seq` only where the table says, `Registered::Elsewhere` for another coordinator); a marked link is absent from `Facts::prs` and `readiness` and present in `links()`, `monitor_value` and `mark_children`; after an earlier report a marked link moves, blocks and merges nothing
- [ ] T006 Add `0042_only_monitored_links.sql` (`only_monitored BIGINT NOT NULL DEFAULT 0` on `pr_monitor_units`) to `orch/migrations/sqlite` and `orch/migrations/postgres`, with the `v0042.sql` seed fixtures under `orch/tests/fixtures/orchestrator/` for both dialects
- [ ] T007 In `orch/src/coordination/pr_monitors_store.rs` add `Link::only_monitored`, make `register` clear the mark with a new `linked_seq`, add `monitor_only` (same transaction; sets the mark on a new link, never on an existing one) and `set_only_monitored(unit, monitors, bool)` returning the links it changed
- [ ] T008 Leave marked links out of the `Facts::prs` query in `orch/src/coordination/board_store.rs` and out of `pr_watch::readiness` in `orch/src/coordination/pr_watch.rs`; `monitor_value`, `pr_row` and `mark_children` keep them (FR-002a)

**Checkpoint**: core and store tests pass; no behaviour changed for agents.

## Phase 3: User Story 1 - A forgotten report no longer keeps the slot (P1)

**Goal**: an unreported ready pull request on the task's branch is attached at the unfinished turn end.

**Independent test**: quickstart.md step 4.

### Tests

- [ ] T009 [P] [US1] In `crates/micold-e2e/src/trackers/fake_github.rs` let `POST /__pr` take an optional `branch` and `fork`; the `p0: pullRequests` answer holds the scripted pull requests of the asked repository and branch, and today's fixed one when none is scripted for it
- [ ] T010 [US1] Write the failing end-to-end test `orch/tests/unreported_pr.rs` with its `[[test]]` entry in `orch/Cargo.toml` (`autotests = false`): real orchestrator, daemon and sockets; the cases run at the same time because each waits out the real 30 s. Ready pull request: within 2 minutes the task is in CI, IMPLEMENT has room, `get_pr` answers, no `worker_idle`, no new message to the worker, one list request, no write seen by the fake GitHub, and `returned` after a red check. Draft: stays in IMPLEMENT with one `worker_idle`, `get_pr` answers, and is attached after it was made ready and the next turn ended
- [ ] T011 [US1] Write failing service tests in `orch/src/coordination/operations/attach_unreported.rs`, with the repository source and runner injected as for `poll_once`: ready is attached; newest per repository; several repositories with one unreadable; one draft leaves all only monitored; no room in CI leaves it waiting as after a report; a newer one after a closed one; a report that fails after linking leaves the mark, and the next turn end attaches it
- [ ] T012 [US1] Write failing supervisor unit tests in `orch/src/coordination/unit_supervision.rs`: `look_up` is called once when the idle notice is due for a task that awaits a report, no notice is told while it runs, none after an attachment, and the next spell looks again; and failing tests of `Loaded::awaits_report` in `orch/tests/orchestrator/board.rs` on both dialects (PLAN, hold, pause, question, reported open, only-monitored and closed pull request)
- [ ] T013 [US2] Write failing service tests in `orch/src/coordination/operations/attach_unreported.rs`: none open, closed, merged, fork, other head, default branch and another coordinator's monitor attach and monitor nothing; no token and a failing GitHub end quietly, the log names task, repository and `ReadingFailure` and no token; `Shared::observe_unit` (test beside it in `orch/src/platform/runtime.rs`) returns while the scripted runner still blocks; a panicking or early-ending job still releases the notice; a GitHub request that does not answer is given up at 20 s; a watch without a task gets linked to the task; a worker with no task of a queue is not looked up
- [ ] T014 [US2] Write failing supervisor unit tests in `orch/src/coordination/unit_supervision.rs`: the notice goes out after `Ended` without attachment and at 25 s, a later result is dropped, and no `look_up` after a report in the turn
- [ ] T015 [US3] Write failing tests: in `orch/src/coordination/unit_supervision.rs` no `look_up` for PLAN, hold, parked, open question, permission prompt, a turn cut off by a restart and a running background agent, and a lookup once the question is answered and the next turn ends; in `orch/src/coordination/operations/attach_unreported.rs` a hold, a report, a question, a permission prompt, a background agent, new work and a whole further turn that arrive during the lookup drop its result, and a report at the same time leaves one monitor

### Implementation

- [ ] T016 [US1] Add `orch/src/coordination/operations/report_pull_requests.rs`: take over `pr_watch::reported_fresh` and the poller wake and announcement its callers repeat (time of the report, `refresh` when something brought the task back before, count on the board), with a step before the count that the lookup uses (checks, `Attach`, clear the marks, set them again on a refusal or error) and the refusal returned to the caller; `serve_prs` and `serve_messages` in `orch/src/coordination/coordinator_calls.rs` call it, and `serve_prs` keeps the wake and announcement for a registration without a task. Existing `report_pr`, `watch_pr` and `report_done` tests stay green
- [ ] T017 [US1] Add `Loaded::awaits_report(task)` in `orch/src/coordination/board_store.rs` (`wants_session`, phase IMPLEMENT, no open question, no open pull request in `Facts::prs`); fill `About::awaits_report` in `queue::about` (`orch/src/coordination/queue.rs`)
- [ ] T018 [US1] In `orch/src/coordination/unit_supervision.rs` add `Telling::look_up: &dyn Fn(&StoredUnit, &str)`, keep the `turn_lookup` state in the unit's row, give the step `Due` in `spell` after every check of today and for the idle event only, and add `lookup_found`, `lookup_attaches` and `lookup_ended` (fit, plan.md section 3: not parked and the latest observation gave the job's spell, recorded in the row at every observation; an attached spell counts as told)
- [ ] T019 [US1] Implement one lookup in `orch/src/coordination/operations/attach_unreported.rs` as plan.md section 4 says: `source_in` per repository, all asked at once with a 20 s limit each for `unit.record.worktree`; `newest_open`; drop another coordinator's; check the conditions and `Found`; `monitor_only`, wake, announce; a draft ends it; else `report_pull_requests` with the checks and `Attach` just before the marks are cleared, and set them again when the board refuses (`checks_still_failed`) or fails
- [ ] T020 [US1] Wire in `orch/src/platform/runtime.rs`: `unit_supervision` becomes an `Arc`, `Shared::observe_unit` starts the lookup with `spawn_blocking` through a small starter function that takes the repository source and runner (the seam for T013's blocking runner) and passes `look_up` to the outbox, and a guard ends the lookup as not attached on an early return or a panic

**Checkpoint**: T010 to T015 pass.

## Phase 4: User Story 2 - Nothing changes when there is nothing to attach (P1)

**Goal**: without an attachable pull request a turn end goes as today (FR-006, FR-007, FR-010).

**Checkpoint**: T013 and T014 pass with T016 to T020; fix what they still show.

## Phase 5: User Story 3 - A task that must not move is left alone (P2)

**Goal**: a task in PLAN, held, paused, parked, waiting or cut off is not looked up or moved (FR-005, FR-009).

**Checkpoint**: T015 passes; fix what it still shows.

## Phase 6: Documentation

- [ ] T021 Update `docs/user-guide/agent-tools.md` (the paragraph on `report_pr` and phases, the `worker_idle` row, the PR tools section) with the five points of contracts/agent-tools.md (FR-012)

## Dependencies & Execution Order

Phase 2 before Phase 3; T001→T002, T003→T004, T005→T006→T007→T008. In Phase 3: every test task (T010 to T015) is written and seen to fail before T016 to T020; T009→T010; T016 and T017→T018→T019→T020. T021 needs none of the code but ships with it.

## Parallel Example

T001, T003 and T005 touch separate files and can be written together; so can T009 beside them.

## Implementation Strategy

One pull request. Phase 2 first, then US1 test-first, then the two stories that bound it, then the guide. The MVP (US1) is not merged without US2 and US3.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Attach the unreported pull request 🎯 MVP

- **Tasks**: T001–T021
- **Deliverable**: a worker that ends its turn with an unreported ready pull request on its task's branch has its task moved to CI, the slot freed and `get_pr` answering; a draft is only monitored.
- **Satisfies**: US1 acceptance scenarios 1–8; US2 1–4; US3 1–3; FR-001, FR-002, FR-002a, FR-003, FR-004, FR-005, FR-006, FR-007, FR-008, FR-009, FR-010, FR-011, FR-012; SC-001, SC-002, SC-003, SC-004
- **Verify**: quickstart.md steps 1–5
- **Depends on**: —
- **Tier**: full
