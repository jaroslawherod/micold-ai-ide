# Tasks: The coordinator is told when CI on main fails

**Input**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md),
[contracts/events.md](contracts/events.md), [quickstart.md](quickstart.md)

**Tests**: mandatory (Constitution I). Each test task is written and seen to fail before the code it covers.

**Documentation**: the user guide changes in the same pull request (FR-015).

Short paths below: `core/` is `crates/micold-core/src/coordination/`, `orch/` is
`crates/micold-orchestrator/src/coordination/`, `orch-tests/` is `crates/micold-orchestrator/tests/`.

## Phase 1: Setup

- [X] T001 Add the empty modules `main_ci` to `core/mod.rs`, and `main_ci_store` and `main_ci_watch` to
  `orch/mod.rs`, with the files `core/main_ci.rs`, `orch/main_ci_store.rs` and `orch/main_ci_watch.rs`, and the
  serialisable types of `data-model.md` without behaviour: `RepoState`, `Run`, `JobResult` in `core/main_ci.rs`,
  `Budget`'s fields in `orch/main_ci_watch.rs`

## Phase 2: Foundational

- [X] T002 [P] Tests for the store in `orch-tests/orchestrator/main_ci.rs` (new, `mod main_ci` in
  `orch-tests/orchestrator/main.rs`), on SQLite and on PostgreSQL as `store_suite.rs` does: state and budget
  round-trip over a reopened store; `state` is none before the first list; state and events are saved in one
  transaction, and a message that cannot be inserted saves nothing; a state that cannot be read is an error and
  is not replaced
- [X] T003 Migration `0051_main_ci.sql` (next free number at the merge) in
  `crates/micold-orchestrator/migrations/{sqlite,postgres}/`: table `main_ci` with `tenant_id TEXT NOT NULL`,
  `repository TEXT NOT NULL` (`owner/name`, lower case), `state TEXT`, `requests TEXT NOT NULL`, primary key
  (`tenant_id`, `repository`); its upgrade fixtures
  `crates/micold-orchestrator/tests/fixtures/orchestrator/{sqlite,postgres}/v0051.sql` with a row in `main_ci`
  (same number as the migration), so that `store_migrations::every_shipped_version_upgrades_to_the_newest_with_its_data_intact` passes
- [X] T004 `SqlMainCiStore` in `orch/main_ci_store.rs` (`load`, `save_requests` before a request is sent,
  `save` with `messages_store::insert_in`, rolled back whole when it answers `None`), a field of
  `CoordinationService` in `orch/service.rs`
- [X] T005 [P] Move the reason of a failed answer out of `read_batch` into `reason_of` in `orch/pr_watch.rs`;
  behaviour unchanged, `orch-tests/orchestrator/pr_monitors.rs` and `merge_gate.rs` pass as they are (FR-014)
- [X] T006 [P] Scripted runs in `crates/micold-e2e/src/trackers/fake_github.rs`, with its own tests there:
  `POST /__main_ci` as `contracts/events.md` gives it (a run with a higher attempt keeps the jobs of its
  earlier ones), and the five `GET` routes with the filters `branch`, `event`, `status`, `page`, `per_page`

## Phase 3: User Story 1 - The coordinator learns of a failure on main (P1)

**Goal**: a failed main run raises one `main_ci_failed` within 60 seconds.

**Independent Test**: let a run on main end as failed and read the coordinator's inbox.

- [X] T007 [US1] Core tests in `core/main_ci.rs` (`mod tests`), for FR-002, FR-004, FR-005, FR-008 and FR-012:
  request paths (branch percent-encoded) and parsing of recorded answers; which runs count (R3, unknown
  workflow asked once); job results of failed and passed runs, skipped jobs, the nameless job; first read and
  its 24 hours, the newest run with a result by each of the three events; further pages to `read_to` and after
  a gap; runs in progress, a run that vanished from both lists, a deleted run (404); older run ending later;
  re-runs and attempt 1 unread while attempt 2 runs; looks at old runs; settled; a changed default branch; no
  event for passed, waiting or running runs or a pull request's run; two workflows give two events;
  the body of `main_ci_failed` with 20 jobs, `more_failed_jobs`, long and multi-byte names
  within `MAX_BODY_BYTES`, and `meaning`; every event here is for a coordinator not yet told; failed runs' jobs are
  requested first, newest first, and a passed run's jobs are urgent only for a broken or told job (R5)
- [X] T008 [US1] `next`, `take`, `tell` in `core/main_ci.rs` as `research.md` R2 to R5, R7 and R8 and `data-model.md`
  give them, only as far as T007 tests: `tell` answers `main_ci_failed` for the broken jobs, all new; comparing
  them with what was told is T017, `main_ci_recovered` is T020; `messages::clipped` moves to
  `core/` (the orchestrator uses it from there, no copy)
- [X] T009 [US1] Orchestrator tests in `orch-tests/orchestrator/main_ci.rs` with a scripted `GhRunner`: one
  cycle raises one event and its pointer (FR-011), to the coordinator only; two coordinators with the project
  and a third without it; a stopped one, told when it runs again; a project no longer selected; two projects
  with one repository; two tokens of which one is refused; a repository not on GitHub and one without a token;
  each `CiReason` stores no event, keeps the state and logs the reason once, without the token (FR-009); each one-event assertion
  covers a single `cycle_once`
- [X] T010 [US1] Orchestrator tests for the request budget in `orch-tests/orchestrator/main_ci.rs` (FR-013):
  requests counted over a simulated hour with many ended runs stay at most 300, also with a restart after the
  other requests are used; the distances hold over a restart; a time is saved before its request is sent; passed-run jobs that are not urgent
  stop at 35 of the 55 requests, urgent ones go on
- [X] T011 [US1] `Budget` (`cycle` 40 s, `branch` 5 min, `look` every second cycle, `other` at most 55 in 60
  minutes, passed-run jobs only under 35), `watched`, `cycle_once` and `watch` (one blocking task for each
  repository; `MICOLD_PR_POLL_SECS` shortens the cycle) in `orch/main_ci_watch.rs`; events through
  `messages::pointers_of` and `coordinator_calls::deliver_or_park`
- [X] T012 [US1] End-to-end test in `orch-tests/main_ci.rs` (new `[[test]] main_ci` in
  `crates/micold-orchestrator/Cargo.toml`, the rig of `unreported_pr.rs`): wait for the first
  `main_ci_failed` that a failed run puts into `read_inbox` and assert its run, commit and jobs; that there is no
  further one is T016
- [X] T013 [US1] Start `main_ci_watch::watch` beside `pr_watch::watch` in
  `crates/micold-orchestrator/src/platform/runtime.rs`; T012 passes

## Phase 4: User Story 2 - The same failure is told once (P1)

**Goal**: no second event for the same failure; one more for a job that newly breaks.

**Independent Test**: raise the event, read again, restart, re-run and fail again, and count the events.

- [X] T014 [US2] Core tests in `core/main_ci.rs` for the *Transitions* table of `data-model.md` and FR-006:
  same run read again; re-run failing in the same or fewer jobs; newer run failing in them; a new job gives one
  event with `already_failing` and `new`; a told job that passes and fails again before a recovery; several
  failed runs between two reads; told entries of one coordinator do not count for another; passed results older
  than 30 days that are no told job are dropped, told entries of coordinators that no longer exist too (R6); in the body, the new jobs first
- [X] T015 [US2] Orchestrator tests in `orch-tests/orchestrator/main_ci.rs` (FR-007, FR-010): store reopened
  gives no further event, on both databases; two failure events about one run are both stored; a stop between
  the transaction and the pointer: `pointer_again` in the first cycle, no second message; an outage and then the
  same failure gives none
- [X] T016 [US2] Extend `orch-tests/main_ci.rs`: exactly one event after further cycles; read again,
  re-run and fail again: no further one
- [X] T017 [US2] Make T014, T015 and T016 pass in `core/main_ci.rs` and `orch/main_ci_watch.rs`

## Phase 5: User Story 3 - The coordinator learns that main is well again (P2)

**Goal**: one `main_ci_recovered` when no job of a told workflow is broken.

**Independent Test**: after a failure event, let a newer run or the re-run pass and read the inbox.

- [X] T018 [US3] Core tests in `core/main_ci.rs` (FR-003): newer run passes; the re-run passes; another
  workflow, a waiting or running run, or one cancelled without a failed job give none; an older passed run with the failed one re-running
  gives none; a broken job skipped gives none, then one; the nameless job; two passed runs between two reads
  name the newer; never told gives none; a later failure after a recovery is told again; body of
  `main_ci_recovered` with `meaning`
- [X] T019 [US3] Extend `orch-tests/main_ci.rs`: a newer run passes: one `main_ci_recovered`
- [X] T020 [US3] Make T018 and T019 pass in `core/main_ci.rs`

## Phase 6: Documentation

- [X] T021 [P] Name both events, when they come and when not, and that the project's token needs
  *Actions: Read-only* and *Metadata*, in `docs/user-guide/coordinators.md`, `docs/user-guide/agent-tools.md`
  and `docs/user-guide/projects.md` (FR-015)
- [x] T022 Run `quickstart.md` section A; `mise run check`, `cargo fmt --check` and the clippy of the touched
  crates pass

## Phase 7: Cancelled runs (the user's answer to the escalation of review A, ledger D6)

**Goal**: a job of main that hits its time limit is told, though GitHub ends its run as cancelled.

- [X] T023 Core tests in `core/main_ci.rs` (FR-008, SC-004; US1 scenarios 4 and 9, US3 scenario 3): a cancelled run
  with a failed or timed-out job is told, with its cancelled jobs; one without such a job, or without jobs, changes
  nothing and its jobs are read once; a cancelled attempt keeps an earlier one that is not read yet; nothing is told while
  a cancelled run is unread; the first read without a run that passed or failed takes the cancelled ones after the newest that did
- [X] T024 `Outcome` in place of `Unread::failed` in `core/main_ci.rs`, as `data-model.md` and `research.md` R4 and R5 say, so that T023 passes
- [X] T025 Orchestrator tests in `orch-tests/orchestrator/main_ci.rs` (FR-004, FR-013): a cancelled run with a failed job is told in
  one cycle over the store; each replaced run costs one request, once, over a restart too, and with a day of them the
  failure is still told; the hour of at most 300 requests has cancelled runs in it
- [X] T026 The user guide says it (`docs/user-guide/agent-tools.md`, FR-015)

## Dependencies & Execution Order

Phase 1, then 2, then US1, US2, US3 in that order (all three work in `core/main_ci.rs`), then 6 and 7.
T002, T005 and T006 can run in parallel. Within a story the tests come first. T021 is the only other task that
can run beside code.

## Parallel Examples

- US1: the core tests (T007) and the fake GitHub (T006) touch different crates.
- US2, US3: no parallel work beyond T021; the core file is shared.

## Implementation Strategy

US1 is the MVP, but the three stories ship together in one pull request, as the run is set: a failure told at
every cycle or never taken back is not fit for `main`.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot). This run has one milestone,
and its PR carries the spec and the code.

### M1 — Events for CI on main 🎯 MVP

- **Tasks**: T001–T026
- **Deliverable**: a failed CI run on main puts one `main_ci_failed` into the coordinator's inbox, and the pass
  that makes main well puts one `main_ci_recovered` there.
- **Satisfies**: US1, US2, US3 acceptance scenarios; FR-001 to FR-015
- **Verify**: `quickstart.md` section A
- **Depends on**: —
- **Tier**: full
