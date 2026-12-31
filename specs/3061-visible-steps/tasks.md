# Tasks: The owner sees each step

**Input**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md),
[contracts/](contracts/), [quickstart.md](quickstart.md)

**Tests**: mandatory (constitution I). In each phase the test tasks come first and must fail before the code.

**Phases 2 to 6 are the plan's milestones, written "plan M1" to "plan M5"**; "M1" and "M2" alone are the two
under *Milestones*, in the order of work. They ship as two pull requests
(*Milestones* below). Paths: `core/` = `crates/micold-core/src/`, `daemon/` = `crates/micold-daemon/src/`, `orch/` =
`crates/micold-orchestrator/src/`, `orch-tests/` = `crates/micold-orchestrator/tests/orchestrator/`, `client/` =
`apps/client/src/`. A new file of `orch-tests/` that takes the helpers of `flow_worker.rs` or `flow_start.rs`
(`flow_steps.rs`, `flow_steps_e2e.rs`, `project_flow.rs`, `project_flow_e2e.rs`) is a module of `worker_pods.rs`,
listed there with `#[path]`; the others are listed in `main.rs`.

## Phase 1: Setup

No task: no new crate, package or folder of code. The one shared fixture is in phase 4.

## Phase 2: Foundational, results and the rule (plan M1)

**Goal**: the flow program keeps each step's last result, and the core says what is missing for a commit.

- [x] T001 Write `flow/tests/runner/test_results.py` (contracts/steps.md, *Journal*): a result for each end of a step with its `code` and `value`; `reason` at most 1,000 characters, then `cut`; `found` keeps the last clean result for each set of commits, the latest 8, newest last (nine commits, and a clean failure after a pass on the same commit), unchanged by a run with uncommitted files or without `heads`; `answered` keeps the result and clears the count; a new visit keeps `results`; the fast path and back to Plan set `planned`; a journal of format 1 from `flow/tests/bundles/1/` gets `results` from `marks` and the last `log` entry; a command that prints a mark and a variable with a mark leave nothing of the output in a result; one expected journal per kind of result, written by hand and committed in `flow/tests/steps/`, is compared with what the program writes
- [x] T002 Keep the results in `flow/micold_flow/runner.py` where `_note`, `_mark` and `_count` are called: keys `began`, `changes`, `planned`, `results`, `current.heads`, `current.clean`; `run` takes the commit from before the command; format stays 1; change the program until it matches the journals of `flow/tests/steps/`, not the journals
- [x] T003 After T001, write the unit tests of `core/coordination/task_steps.rs`: `StepsReport` read from each example of `flow/tests/steps/`; a text over 1,000 characters is cut with `cut`; `view` for each row of data-model.md *State of a step*, a skipped action and one with `nothing_to_do`; `missing` as a table over every kind of `known`, a commit found though the last result is not clean or is for another commit, two repositories, conditions, `replace`, `skip`, a flow without required steps
- [x] T004 Implement `core/coordination/task_steps.rs` (`StepsReport`, `StepsView`, `ActionView`, `StepView`, `MissingStep`, `view`, `missing`), pure, and list it in `core/coordination/mod.rs`

**Checkpoint**: `scripts/tests/flow.test.sh` and `cargo test -p micold-core task_steps` are green.

## Phase 3: Foundational, to the orchestrator (plan M2)

**Goal**: a real worker's steps reach the orchestrator, are stored and can be asked for.

- [x] T005 [P] Write daemon tests beside `daemon/coordination/task_flows.rs` and the new `daemon/fleet/orchestrator_link/task_steps.rs`: only `StepsReport` leaves (no `log`, no `stop.reason`, no unknown key, also after a stop); no journal gives a report in which nothing ran; a journal without `results`, one that is no journal and one whose report is over 4 MiB give null and a log line; a disk error is an error; a changed journal is pushed once, all after linking and every 60 s, nothing without `task-steps/1` in the verdict; `ReadTaskSteps` is answered
- [x] T006 [P] Write `orch-tests/task_steps_store.rs` on both dialects, over `record_steps`: another daemon, an earlier start (digest), a repeat, an older `(began, changes)`, a new journal with a later `began`, a new start deletes the row, a removed task deletes it, the row stays when the task is over
- [x] T007 [P] Add the link messages to `core/platform/protocol/messages.rs` and `routing.rs` (`ClientMsg::TaskSteps { task, digest, steps }`, `ClientMsg::ReadTaskSteps { req, task, digest }`, `OperationResult::TaskSteps`), `PROTOCOL_VERSION` + 1 in `version.rs` (`MIN_COMPATIBLE_PROTOCOL_VERSION` stays), and `task-steps/1` in both capability lists (`core/coordination/work_order.rs`, `ORCHESTRATOR_CAPABILITIES`), with their tests
- [x] T008 Write first, must fail (the types of T007 may come before it; requests go as JSON over the socket), in `orch-tests/flow_steps.rs` (real orchestrator, real daemon, real flow program, fake GitHub; take the helpers of `orch-tests/flow_worker.rs`): the walk of `flow_worker.rs` fills every step; the steps outlive a restart of the orchestrator and a new pod; a lost journal keeps the last known ones; `get_task_steps` answers a viewer, is an error when the steps are not known, leaves out `found`, and its `version` moves with a change
- [x] T009 Implement the daemon side: `TaskFlows::steps(flow) -> Result<Option<String>, String>` in `daemon/platform/task_flows.rs`, the reading in `daemon/coordination/task_flows.rs`, the push in `daemon/fleet/orchestrator_link/task_steps.rs` (once a second by time and size of the file), the answer in `daemon/platform/server.rs` (within 3 s)
- [x] T010 Add `crates/micold-orchestrator/migrations/{sqlite,postgres}/0053_task_steps.sql` (tables `task_steps` and `step_reports` of data-model.md; take the next free number) with `crates/micold-orchestrator/tests/fixtures/orchestrator/*/v0053.sql`; write `orch/coordination/task_steps_store.rs`
- [x] T011 Implement `orch/coordination/operations/record_steps.rs` (only from the daemon with the live session of the unit, only the digest of the task's stored flow, only a larger `(began, changes)`; stores view and short form; `messages_changed`), `ReadSteps` in `orch/coordination/daemons.rs`, and the wiring in `orch/fleet/{link,directory}.rs` and `orch/fleet/directory/for_coordination.rs`; a new start deletes both rows in the transaction that claims it, and a removed task takes them
- [x] T012 Add `get_task_steps { task }` (answer `task_steps { version, steps }`, `found` not sent, an error when not known, every role that sees the board; `StepsView` of the core goes as it is) in `core/platform/client_api/messages.rs`, `classify.rs` and `orch/platform/ws.rs`; regenerate `packages/protocol/src/generated`, with `api.ts`, `real/RealOrchestratorApi.ts` and the mock

**Checkpoint**: T008 is green: `get_task_steps` answers with a real worker's steps.

## Phase 4: User Story 1, a pull request without its review does not go on (P1, plan M3)

**Independent test**: spec.md User Story 1; the first test of `orch-tests/flow_steps.rs`.

- [x] T013 [US1] Write first in `orch-tests/flow_steps.rs` the acceptance line of the issue: the worker skips the review and reports, the answer is `steps_missing` naming `review` and the commit, the task stays in Implement also when the checks turn green; the review passes, the report is accepted and the task is in CI
- [x] T014 [US1] Add to `orch-tests/flow_steps.rs` spec.md User Story 1 scenarios 3 to 16 (7, 12, 13, 14 and 14 with a merge of the accepted pull request on GitHub included): push held back (a report counts the result; one before any push is refused with the review named; the worker ends its last step and calls `report_hand_off`, and in another run `report_not_ready`, and the stored steps have that last result), GitHub fails then answers, a daemon without `task-steps/1`, a replacing `worker.md`, a flow that skips `review`, all passed still waits for CI and the approval, each turn-end text sent as often as today
- [x] T015 [P] [US1] Write unit tests in `core/coordination/board.rs` for `Facts.refused`: in Implement no wish for CI and no `Merged` or `DoneWithoutPr` (accepted one merged, or worker said `done`), both after the refusal ended, the line for CI with another task, a part handed over meanwhile; in CI and later nothing held; a refusal that ends on a merge, a new start, To do or the end of the task
- [x] T016 [P] [US1] Write tests of the use cases on both dialects in `orch-tests/judge_report.rs`: the seven rules of plan.md design 4 (stored steps with the daemon unlinked: accept when none missing, else `steps_unread`; no row: `steps_unread`; the accepted commit needs no steps); each of `report_pr`, `watch_pr` with a task and `report_done` (accepted and refused, refused and `not_linked` of another project and of another coordinator, `not_linked` alone, refused alone, one commit unread stores nothing, the same call again); a returned task with two repositories gets `checks_still_failed` and keeps report and refusal; not the task's pull request leaves no monitor, link, refusal or event; a merged one of the task's branch is only monitored; every end of a refusal of FR-016 (closed while only monitored, monitor ended, closed and opened again, older refused after and before the newer was accepted, and an accepting report whose `next` does not name an older refusal it ends); both turn-end texts name the missing steps, also with another accepted pull request of the task open (`awaits_report`); a report of success without a pull request needs no step; several pull requests one after the other; three pull requests with a slow GitHub end within 18 s; no client request changes a refusal
- [x] T017 [P] [US1] Add to `core/platform/mcp/errors.rs` `steps_missing`, `pr_commit_unread`, `steps_unread` with their tests, and one function in `core/coordination/task_steps.rs` that writes the refusal for a worker and for a coordinator (contracts/tools-and-client.md; both ways on, the third line past Implement, the "holds up nothing" reasons, the words of each `known`)
- [x] T018 [US1] Give `PrRead` the head branch (`core/coordination/pr_monitor.rs`, `orch/coordination/pr_watch.rs`; `read_batch` takes its time limit), and `Facts.refused` with the hold in `core/coordination/board.rs` `observe`
- [x] T019 [US1] Implement `orch/coordination/operations/judge_report.rs` (one end time of 18 s, 8 s of it for judging, daemon 3 s beside one GitHub request per token) and call it from `report_pr.rs` and `watch_pr.rs` before anything is stored; refuse with `monitor_only` then `Loaded::refuse`; accept through `board::reported` with the commits, which in the same `board::change` stores the acceptances, deletes their refusals and ends older refusals before it judges, so `next` names only standing ones (`orch/coordination/board.rs`, `board_store.rs`, `task_steps_store.rs`); the end of a refusal at each look; `report_hand_off.rs` and `report_not_ready.rs` ask for the steps first
- [x] T020 [US1] `report_done` in `orch/coordination/operations/report_done.rs`: judge first; unread refuses the whole call; `pr_link` `refused` with `missing`; `next` as in contracts/tools-and-client.md; `reported_fresh` only when one was linked or none refused; `refresh` gets the time that is left; `queue.rs`, `coordinator_calls.rs` carry `refused_reports` in `list_queue`
- [x] T021 [US1] Name the missing steps at a turn's end: `About.refused` and `awaits_report` in `orch/coordination/unit_supervision.rs`, `next` of `unreported_pr` in `operations/monitor_unreported.rs`, body of `worker_idle`; request ids unchanged
- [x] T022 [US1] Say in `crates/micold-core/prompts/worker.md` that a report can be refused and what then; put the project flow that skips `review` with a reason in one shared fixture, `seed_review_skipped` of `crates/micold-e2e/src/trackers/fake_github.rs` (the fake GitHub of the kind suite needs it too), and give it to the existing tests that report pull requests with a real daemon (under `crates/micold-orchestrator/tests/`: `bounce_limit.rs`, `unreported_pr.rs`, `hold_and_first.rs`, `hold_and_first/auto_fix_e2e.rs`, and in `orchestrator/` `flow_hand_off.rs`, `flow_worker.rs`, `token_use_e2e.rs`, `worker_pods.rs`, `worker_pods/done.rs`, `worker_pods/merged.rs`), or walk the flow where a test is about it, changing no expectation; check that the walk in `crates/micold-e2e/tests/workers/flow/rules.json` reports only after the review and correct the rules when not
- [x] T023 [P] [US1] Guide: when a report is refused, what to do then, and that results are what the worker says and no proof, in `docs/user-guide/project-flows.md`, `coordinators.md`, `agent-tools.md`

**Checkpoint**: T013 and T014 are green; `cargo test -p micold-orchestrator` is green.

## Phase 5: User Story 2, the card shows what ran (P1, plan M4)

**Independent test**: spec.md User Story 2. Rules: plan.md design 5; screens: design/screens.md.

- [x] T024 [P] [US2] Write `apps/client/e2e/task-steps.spec.ts` (mock, three engines): line `a` in each case, the refused block without opening anything (FR-016), **Steps** in the one menu, every state with word and icon, used attempts not called failures, the reason of a skip, of *did not apply* and of *replaced by*, a stop with its reason, a cut reason marked, a Done task keeps its steps, a flow of the hand-off alone, order, two repositories, older commit, uncommitted, fast path, viewer, unknown, loading, failed read with **Try again**, a long flow and long names at 390 px, light and dark, both languages, axe; text of a project or worker shown as text; the new texts in the pseudo locale (`apps/client/e2e/pseudo.spec.ts`)
- [x] T025 [US2] Write `orch-tests/flow_steps_e2e.rs` (`#[ignore]`, name ends `in_the_browser`, form of `flow_refusal_e2e.rs`) with the real part of `task-steps.spec.ts`: add `task-steps` to `testMatch` in `apps/client/playwright.real.config.ts` and to the description of `client-e2e-real` in `mise.toml` and `docs/development/client.md`; a run of the flow program followed in two windows with the dialog open, each change within 5 s; the refused block, then gone after the review and the second report
- [x] T026 [US2] Write first, must fail, in the acceptance test of `orch-tests/flow_steps.rs` (T013): the board row read over the real socket has `steps` that move with the run, `refused_reports` naming `review` and the commit after the refusal, and none after the second report
- [x] T027 [US2] Put `steps` (short form) and `refused_reports` in `TaskRow` (`core/platform/client_api/messages.rs`, `orch/coordination/board.rs`; no bundle read), `orch/coordination/{queue,task_steps_store}.rs`; regenerate `packages/protocol`, extend the mock with the cases of T024; test in `orch-tests/task_steps_store.rs`
- [x] T028 [US2] Add `client/features/coordination/TaskSteps.tsx` (line and dialog; reread when `steps.version` changes; `head_full` against each result's commit) with its words in `stepTexts.tsx`, and `RefusedReports.tsx`, export `Refusal` from `StartRefusal.tsx`, wire `BoardItem.tsx` and `BoardPane.tsx` (the dialog, so that it stays open when the task moves to another column); texts `board.steps.*` and `board.refusedReport.*` in `client/i18n/{en,pl}.json`; add the screens to `apps/client/e2e/visual/screens.ts`
- [x] T029 [P] [US2] Guide: the steps on the card in `docs/user-guide/project-flows.md` and `coordinators.md`

**Checkpoint**: `playwright test task-steps` and `mise run client-e2e-real` are green.

## Phase 6: User Story 3, the settings show the combined flow (P2, plan M5)

**Independent test**: spec.md User Story 3; `orch-tests/project_flow.rs`.

- [X] T030 [P] [US3] Write `orch-tests/project_flow.rs`: `get_project_flow` equals `show --json` over projects with own steps, skips, replace, no files and a `worker.md` that adds or replaces; each folder of `flow/tests/mistakes/` gives the text of the refused start; no answer, no token, no repository; a viewer reads; a merged change is read again; files and tasks unchanged; a task started before the files changed keeps its own steps while the settings show the new flow (US3 scenario 8); nothing of the project runs (the test of #3060 over this request); answered within 10 s, two readings at once at most
- [X] T031 [P] [US3] Write `apps/client/e2e/project-flow.spec.ts` (mock, three engines): each row of the table in design/screens.md, **Read again** once for every role, 390 px, light and dark, both languages, axe, markup shown as text, the other settings usable while it loads, the new texts in the pseudo locale
- [X] T032 [US3] Write `orch-tests/project_flow_e2e.rs` (`#[ignore]`, `in_the_browser`) with the real part of `project-flow.spec.ts`: a project with its own steps and one with a mistake; add `project-flow` to `testMatch` in `apps/client/playwright.real.config.ts`
- [X] T033 [US3] Split `fixed_flow` of `orch/coordination/operations/start_task.rs`: its first part becomes `combined_flow` in the new `orch/coordination/project_flow.rs`, same variables, limits and refusals
- [X] T034 [US3] Add `get_project_flow` with `ProjectFlow` (`combined`, `mistakes`, `unreadable`; data-model.md) in `core/platform/client_api/project_flow.rs`, `classify.rs` (a viewer may ask), `orch/coordination/operations/read_project_flow.rs`, `orch/platform/ws.rs`; regenerate `packages/protocol` and the mock
- [X] T035 [US3] Add `client/features/workspaces/ProjectFlowGroup.tsx` to `ProjectCard.tsx` (`weight` 2, D36, loads by itself, not gated by `useMayChange`), move the list of mistakes of `StartRefusal.tsx` into `features/coordination/FlowMistakes.tsx`; texts `settings.project.flow.*` in `client/i18n/{en,pl}.json`; add the screen to `apps/client/e2e/visual/screens.ts`
- [X] T036 [P] [US3] Guide: the flow in the project's settings in `docs/user-guide/project-flows.md`

**Checkpoint**: `cargo test ... project_flow` and `playwright test project-flow` are green.

## Phase 7: Polish

No task with code. quickstart.md §B by eye is left to the close unit.

## Dependencies & Execution Order

Phase 2, then 3, then 4, then 5; phase 6 needs only `main` after M1. Tasks marked [P] touch other files than their
neighbours and can run at once; T005 with T006, T015 to T017.
In one file they run in order: T025 after T024, T032 after T031.

## Implementation Strategy

M1 is the MVP: phases 2 to 5. Its phases are the handover points: each ends green and committed, and a fresh unit
takes the next on the same branch. No pull request between them: phase 4 without phase 5 refuses reports that the
owner cannot see. The design ships in M1's pull request. M2 adds the settings.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — The owner sees each step 🎯 MVP

- **Tasks**: T001–T029
- **Deliverable**: a pull request report is refused while a required step is missing for its commit, naming the step, and the card lists each step's result.
- **Satisfies**: US1 and US2; FR-001 to FR-018, FR-025 to FR-027
- **Verify**: `cargo test -p micold-orchestrator --test orchestrator flow_steps`; `playwright test task-steps`; `mise run client-e2e-real`
- **Depends on**: —
- **Tier**: full
- **Size**: over 10 tasks and 800 lines, kept whole: the only split with a deliverable would add a CI run, and M3 without M4 is half-wired (plan.md, *Milestones and pull requests*)

### M2 — Project settings show the combined flow

- **Tasks**: T030–T036
- **Deliverable**: a project's settings show the combined flow, the layer of each step and any mistake in the files.
- **Satisfies**: US3; FR-019 to FR-024, FR-026, FR-027
- **Verify**: `cargo test -p micold-orchestrator --test orchestrator project_flow`; `playwright test project-flow`; `mise run client-e2e-real`
- **Depends on**: M1
- **Tier**: full
