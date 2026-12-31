# Tasks: Autopilot becomes a preset

**Input**: [spec.md](spec.md), [plan.md](plan.md), [research.md](research.md), [data-model.md](data-model.md),
[contracts/](contracts/), [design/screens.md](design/screens.md), [quickstart.md](quickstart.md).

**Tests**: mandatory (Constitution I). In each phase the test tasks come first and must fail before their implementation; each
end-to-end test is run once with its behaviour taken away, recorded in `specs/3062-spec-kit-preset/tdd/cycle-log.md`.

**Format**: `- [ ] T### [P?] [US#?] description with paths`. [P]: other files than its neighbours, no dependency between them.

The phases follow the stages of [plan.md](plan.md), *Milestones and pull requests*, so US3 and US7, which stage 1 needs, stand
before US2.

## Phase 1: Setup

- [x] T001 Before any change of the framework, record the bundle, index, `show`, `show --json` and `next` answers of a `light` project and of one without files under `flow/tests/bundles/`, and a test in `flow/tests/test_presets.py` (new) that compares byte for byte (FR-001, SC-006)
- [x] T002 [P] Write the stand-in `gh` `crates/micold-orchestrator/tests/support/gh.py` (sends `gh api` to the fake GitHub of the suite, refuses every other call), with the endpoints the helpers need added to the fake
- [x] T003 [P] Add the job `client e2e real` to `.github/workflows/ci.yml` (Chromium, changes under `flow/`, `apps/client/`, `crates/`, listed in `ci complete`): the tests of `flow_steps_e2e.rs` and `project_flow_e2e.rs`; cases in `scripts/tests/ci-plan.test.sh`, and `docs/development/ci-pipeline.md`

## Phase 2: Foundational (named flows)

- [x] T004 Tests in `flow/tests/test_presets.py`: lists of defaults with `flow`, `labels`, `paths`; `flows` and `given_up`; a project's `flow` as one name or a list, unknown name with the nearest; `skip` and unconditional `replace` of `open-pr` refused; `needs`/`of` mistakes; format 2 only when not `light` or a new form is used; `show`, `show --flow`, `--json` with `flows`; `copy` of a preset's step proposes its flows; a project's `replace`, `before` and `after` with `flow = "bug"`, and a `skip`, each against an action whose defaults are a list: `show --flow bug` has the change and `show --flow` of every other flow is as before (US3 scenario 3) (FR-012; contracts/preset.md)
- [x] T005 Implement named flows and format 2 in `flow/micold_flow/combine.py`, `text.py`, `cli.py` (plan.md, design 1; `PRESETS`, `layers()` takes the preset)
- [x] T006 Tests in `flow/tests/runner/`: `flow <name> [<why>]` and its refusals, `done choose-flow` before it refused, `choose` in Plan (also after an invalid plan), `answered` with a prompt or skill step in hand and no stop and its refusals, *No pull request* for each flow, first and after `returned red`, `changes`, `conflict`, `merged`, with and without `plan:file`, no flow chosen asks `flow <name>`, `rounds` over visits (FR-002, FR-023; contracts/runner.md)
- [x] T007 Implement them in `flow/micold_flow/runner.py` and `cli.py`; a format 1 flow keeps today's answers word for word
- [X] T008 Tests in `crates/micold-core`: format 2 with `flows` and `given_up` is read and format 3 refused; a view and `missing` before and after the choice, `other_flow` and `no_flow_yet`, `for_client` drops them, `rounds` over an earlier journal or start (FR-014, FR-023; data-model.md)
- [X] T009 Implement in `crates/micold-core/src/coordination/task_flow.rs` (`BUNDLE_FORMAT`, `CONTEXT_FORMAT`), `task_steps.rs`, `platform/client_api/task_steps.rs`, `project_flow.rs`; regenerate the client types
- [X] T010 Orchestrator: tests for `rounds` kept over journals and `get_project_flow` equal to `show --json`, then `crates/micold-orchestrator/src/coordination/operations/record_steps.rs`; `read_project_flow.rs` needs no change, it hands on what the core reads (FR-012, FR-023)

## Phase 3: US1, a bug, bugfix and chore through the board (P1) 🎯 MVP

**Goal**: a labelled bug reaches its merged pull request with the preset. **Independent test**: `flow_named.rs` against `show --flow`.

- [x] T011 [US1] Write `crates/micold-orchestrator/tests/orchestrator/flow_named.rs`: `bug`, `chore` and `bugfix` from label to merged pull request with the steps compared to `show --flow`; flow label over type label; a contradiction asked once with no plan before the answer, then the label written; an issue without label chosen by its text; the change of flow of story 1, scenario 4; a review fault, a fresh review, the third asks; no merge or auto-merge asked (US1; FR-002, FR-003, FR-008, SC-002)
- [x] T012 [P] [US1] Write `flow/tests/test_general.py` (no name, tool, language or folder of this repository in any file of the preset, FR-010), and in `test_presets.py`: every label and contradiction of the spec's FR-003 table (copied to a fixture under `flow/tests/`, since no test reads `specs/**`, which is documentation for CI) is in `choose-flow`; no text tells to merge, approve or wait for CI (FR-008); this preset's size is within half of each limit; and a test of the rubrics' points (FR-006): `flow/tests/fixtures/rubric-points.json` lists each point of an old rubric with the preset step whose `rubric.md` has it, or with the entry of research.md R12 that drops or replaces it (the R12 entries are copied into the fixture); this task lists `bug.md`, and T029, T030 and T036 add their rubrics to it
- [x] T013 [US1] Write `flow/presets/spec-kit.toml` and the steps `ready`, `choose-flow`, `plan-for-flow`, `review-plan`, `fix`, `review`, `review-chore`, `open-flow-pr`, `hand-off` in `flow/steps/`, reusing `light`'s steps where contracts/preset.md says so (FR-002, FR-003, FR-005, FR-006, FR-013)
- [x] T014 [US1] Write `patch-spec` and `review-patch`; move `.claude/skills/speckit-autopilot/rubrics/bug.md` to `review-patch`'s `rubric.md` without what names this repository, and leave a relative link in each old place, in the same commit; the points removed from a rubric that boardless runs rely on go to `.claude/skills/speckit-autopilot/rubrics/micold.md` (new), which `tasks/review.md` adds to every rubric it gives a reviewer (FR-018, FR-019)
- [x] T015 [US1] Add to the card and dialog the flow and its review rounds: `apps/client/e2e/named-flow.spec.ts` (new) and cases in `task-steps.spec.ts` first, then `apps/client/src/features/coordination/TaskSteps.tsx` and `i18n/en.json`, `pl.json` (R-PRIN-1, R-SPACE-1 to 3, R-TYPE-1, 2, 4, R-COLOR-2, 4, R-CARD-1, R-ICON-1, 2, R-DIALOG-1, R-STATE-1 to 3; design/screens.md; 390 px, three engines) (FR-014)
- [x] T016 [US1] Write `crates/micold-orchestrator/tests/orchestrator/flow_named_e2e.rs` (tests named `…in_the_browser`): a labelled bug from start to merge in the web client with the flow on the card and no step of another flow; add it to `mise.toml` `client-e2e-real` and to the CI job of T003 (FR-022)

## Phase 4: US3, another project chooses the preset (P1)

**Goal**: one file of three lines and Spec Kit are enough. **Independent test**: a fixture project with published files only.

- [x] T017 [US3] Tests: no Spec Kit skill, one missing and all missing name every skill in one answer at the line of `preset` (`test_presets.py`); a start refused with the same text, and a project with only the preset runs a bug with its check command named (`flow_named.rs`, `flow_named_e2e.rs`); a project with one entry for `flow = "bug"` alone runs it in a `bug` task and not in a `chore` task (`flow_named.rs`; US3 scenario 3) (FR-011, SC-003)
- [x] T018 [US3] Implement `needs` in `flow/micold_flow/combine.py` and `runner.py`: frozen with the task as `task-flow:<skill>`, run in the conversation; state it in the steps that use a skill
- [x] T019 [US3] Settings show each step's flows: cases in `apps/client/e2e/project-flow.spec.ts`, then `apps/client/src/features/workspaces/ProjectFlowGroup.tsx` and `i18n` (FR-015; design/screens.md)

## Phase 5: US7, red checks are triaged (P3, needed by stage 1)

**Goal**: each failed check is classed before anything changes. **Independent test**: `flow_named.rs` with stored logs of each class.

- [x] T020 [US7] Write `flow/tests/test_rerun.py`: counts per check and commit (flaky yes then no, CI trouble twice then no, `--go-on`), a lower limit, a check that is no Actions job, a token without the right to run a job again (exit 1, `ask your coordinator`, not counted), a newer run not yet listed, `--class flaky` without an issue or record line (FR-009; contracts/helpers.md)
- [x] T021 [US7] Implement `flow/micold_flow/github.py` (only `gh api`), `rerun.py` and the subcommand in `cli.py`
- [x] T022 [US7] Tests in `flow_named.rs` and `flow_named_e2e.rs` for story 7, scenarios 1 to 8: a project's verdict step before `on-red`; code is not repeated; known flaky once; CI trouble up to the board's limit; a report that still reads the old failure; a repaired bug is reported with `report_pr`, never `report_done`; a failure on the default branch goes to the coordinator
- [x] T023 [US7] Write the step `triage-red` in `flow/steps/` (class first, then code, `rerun` or the coordinator; FR-009)
- [x] T024 [US7] The hand-off's prompt line with tokens by kind and review rounds: unit test in `crates/micold-orchestrator` and a check in `flow_named.rs`, then `crates/micold-orchestrator/src/coordination/hand_offs.rs` (`words`) (FR-023)
- [x] T025 [US7] User guide `docs/user-guide/project-flows.md`: the preset, how to choose it, install of Spec Kit and its two extensions, flows and labels of `bug`, `bugfix`, `chore`, what a project usually adds, a check command, and the rights the worker's token needs to repeat a check (FR-025)

## Phase 6: US2, a feature as design and milestone tasks (P1)

**Goal**: three tasks, three merged pull requests, one closed issue. **Independent test**: `flow_feature.rs`.

- [X] T026 [US2] Write `flow/tests/test_milestones.py` (none, one, all merged, one added, `part`, no file, unknown task id) and runner tests for `of`: the trailer and digest, passed work kept over a new visit, a lost journal and a new start, a changed document brings its review back, uncommitted files refused (FR-007, FR-013)
- [X] T027 [US2] Implement `flow/micold_flow/milestones.py` with its subcommand, and `of` with the trailer in `runner.py`
- [X] T028 [US2] Write `crates/micold-orchestrator/tests/orchestrator/flow_feature.rs`: a design with a failing review, two milestones, one closed issue; a small feature as design and one milestone; the next milestone only after the hand-off, also with auto-start; one added on the way; a hand-off given up; a design whose worker gets a new pod; a slow answer (US2 scenarios 1 to 9; FR-004, FR-007, SC-001)
- [X] T029 [US2] Write the steps of `design` (`specify`, `clarify`, `review-spec`, `design-plan`, `review-design`, `design-tasks`, `review-tasks`, `review-documents`, `hand-off-design`) and add `design` to `spec-kit.toml`; move rubrics `spec.md`, `plan.md` and `tasks.md` to the `rubric.md` of `review-spec`, `review-design` and `review-tasks`, with links in their old places and the removed points into `rubrics/micold.md`, and add their points to the fixture of T012 (FR-004, FR-005, FR-006)
- [X] T030 [US2] Write the steps of `milestone` (`implement-milestone`, `review-milestone`, `close-spec`, `hand-off-milestone`), move `rubrics/conformance.md` with a link (with the point for files no task names; `plan-drift.sh`, the gate list and the constitution points go to `rubrics/micold.md`), and the `given_up` texts of `design` and `milestone`; add the points of `conformance.md` to the fixture of T012
- [X] T031 [US2] Implement `given_up` in `crates/micold-orchestrator/src/coordination/hand_offs.rs` (`hand_off_given_up`), with its test
- [X] T032 [US2] Add the feature run to `flow_named_e2e.rs` (cards of the three tasks) and describe the feature on the board in `docs/user-guide/project-flows.md`

## Phase 7: US8, an epic as a plan (P2)

**Goal**: a reviewed plan, one issue for each milestone, the last closes the epic. **Independent test**: `flow_epic.rs`.

- [X] T033 [US8] Write `flow/tests/test_epic.py` for `check`, `read`, `seal`, `issues`, `progress`, `close`, `left` (contracts/helpers.md): each fault of `check`; a text changed between review and seal and between seal and `issues`; a plan in a file (`read` names it, `seal` without `--reviewed`); more than 12 milestones; `issues`, `close` and `left` stopped after each write and run again; two hand-offs at once; `progress` on a closed or unfinished epic (FR-026, FR-027)
- [X] T034 [US8] Implement `flow/micold_flow/epic.py` and its subcommand on `github.py`
- [X] T035 [US8] Write `crates/micold-orchestrator/tests/orchestrator/flow_epic.rs`: a plan in the issue and as a file, a plan changed after its review reviewed again, no pull request and its hand-off run twice, two issues' tasks to the status line and the closed epic, one acceptance line that does not hold, an epic that is one deliverable (US8 scenarios 1 to 8)
- [X] T036 [US8] Write the steps `write-epic-plan`, `review-epic`, `seal-epic`, `create-epic-issues`, `update-epic`, add `plan` to `spec-kit.toml`, move `rubrics/epic-plan.md` with a link (removed points to `rubrics/micold.md`), add its points to the fixture of T012, and add the epic to the guide
- [X] T037 [US8] Add the epic to `flow_named_e2e.rs` (card and settings of a `plan` task)

## Phase 8: US5 and US6, the move and the comparison (P2, P3)

**Goal**: what moved exists once; boardless runs go on; a baseline is written. **Independent test**: `autopilot-moved.test.sh`.

- [X] T038 [US5] Write `scripts/tests/autopilot-moved.test.sh`: each file of the skill, `scripts/autopilot/` and `autopilot-issue` listed once; each path the skill named before the move (stored list) still leads to a file, also for a branch from before; no copy of 6 lines in a row outside `flow/` but for listed exceptions; each rule with a case that breaks it (FR-017, FR-018, SC-004)
- [X] T039 [US5] Write `.claude/skills/speckit-autopilot/moved.toml` with `moved`, `own-step`, `boardless` (`plan-tasks.sh`, the epic part of `issue.sh`, `render_plan`, `plan.yml`, the epic tasks and `flows/plan.md`, with the reason) and `dropped`; delete what is dropped with its tests and docs; `rubrics/micold.md` is `own-step` (US5 scenario 4)
- [X] T040 [US5] `scripts/autopilot/brief.py` takes milestones from `flow/micold_flow/milestones.py`, with its existing tests
- [X] T041 [US5] Test both ways on one epic: issues of `epic issues` are `exists` for `plan-tasks.sh` and the reverse, `issue.sh done` and `epic progress` count the same, a closed one changes nothing (in `scripts/tests/`, stand-in `gh`)
- [X] T042 [US5] Run `autopilot-moved.test.sh` also on a change of documentation alone, which skips the `shell suites` job (`.claude/skills/**` and `docs/**` are `micold-docs`): a step of the `docs` job of `.github/workflows/ci.yml`; map `flow/**` and `scripts/autopilot/**` to it in `scripts/ci/ci-plan.sh`, with cases in `ci-plan.test.sh`; run the whole `scripts/tests/autopilot*.test.sh` suites
- [X] T043 [US6] Test (`scripts/tests/autopilot-compare-runs.test.sh`) then write `scripts/autopilot/compare-runs.py`: a board row from recorded `Figures` and `rounds`, a skill row from a ledger's `tokens` or `Tokens:` line, the price formula of `autopilot-tokens.py`; a feature adds up its tasks; numbers reproduced from stored input under `scripts/tests/fixtures/compare-runs/` (FR-024)
- [X] T044 [US6] Write `specs/3062-spec-kit-preset/comparison.md` with the baseline (at least three bug and three feature runs, or all there are, with sources) and its input in `scripts/tests/fixtures/compare-runs/*.json`, named there as the source; the board rows say the runs have not happened (FR-024, SC-008)
- [ ] T045 [US4] Write this repository's own flow as a fixture in `scripts/tests/fixtures/micold-flow/` (steps of plan.md, design 8, with their `run.sh` wrappers) and `scripts/tests/flow-own.test.sh`: each wrapper against a stand-in ending 0, 1, 2, 101, 127 and by a signal, without a merge base, triage of each class; `micold-flow check` on the fixture, also with a mistake in it; `scripts/ci/ci-plan.sh` selects the suite for `flow/**`, with its case in `ci-plan.test.sh` (FR-016, FR-021)
- [ ] T046 [US4] Add to `flow_named_e2e.rs` a task with that fixture and stand-ins for `cargo` and the triage: a change in the client's sources gets `visual-review`, one elsewhere not; a failing test (101) gives the check again; verdict `CODE` reaches the fix without a failed attempt (US4 scenarios 1, 2)
- [ ] T047 [US5] Contributor page `docs/development/project-flow.md` with its `docs/SUMMARY.md` entry: where the framework is, own steps, that today's skill serves boardless runs until M4 (FR-025)

## Phase 9: US4, this repository is an ordinary user (P2, after the owner's install has the preset)

**Goal**: `.micold/flow/` states `spec-kit`. **Independent test**: `flow-own.test.sh` on the real folder.

- [ ] T048 [US4] Point `scripts/tests/flow-own.test.sh` at `.micold/flow/` (CI runs `micold-flow check` of the same commit on it, FR-021) and `flow_named_e2e.rs` of T046 at a copy of it; add to the suite the revert case (US4 scenario 4, SC-009): first assert that `.micold/flow/flow.toml` exists and `.micold/prompts/worker.md` does not; then, in a temporary copy of the tree, remove `.micold/flow/`, restore a `.micold/prompts/worker.md` of the old form (the replace marker and a line) and assert that `micold-flow show --json` gives `worker_prompt` "replacement" and `actions` names only "hand-off" (`[a["action"] for a in actions] == ["hand-off"]`) (a start by the old rules is held by the suites of #3060); the revert case's first assertions fail before T049, the other two cases before the folder exists
- [ ] T049 [US4] Move the fixture to `.micold/flow/` (`flow.toml` with `preset = "spec-kit"`, own steps), delete `.micold/prompts/worker.md`, add to `.micold/` only what holds here alone; in the same commit remove from `crates/micold-core/tests/role_prompt_contract.rs`, which `include_str!`s the deleted file, `OWN` and the test `this_repositorys_workers_read_what_they_read_before_the_flows`, drop `OWN` from the other loops, and drop the import `REPLACE_MARKER` then unused (FR-016, SC-005)
- [ ] T050 [US4] Note in `docs/development/project-flow.md` and `docs/user-guide/project-flows.md` that this repository uses the preset
- [ ] T051 [US4] Write in the ledger `specs/3062-spec-kit-preset/autopilot.yml` and in the first line of the pull request's body that it stays a draft until a release has the preset and the owner says that the install runs it (FR-020)

## Phase 10: Polish (close unit, no code)

- [ ] T052 [US6] After the owner's runs (quickstart.md §C) and the cloud-thread run: fill the board rows and the conclusion in `comparison.md`, record both board runs and both boardless runs on issue #3062 by their pull requests (FR-024, SC-007, SC-008), close #2719 as replaced

## Dependencies and order

- Phase 1, then 2, then 3. Phases 4 and 5 need 3. Phase 6 needs 3 and 5 (triage in its flows). Phase 7 needs 6 (`milestones`, `github.py`). Phase 8 needs 7.
  Phase 9 needs the merge of the first pull request and a release the owner has installed. Phase 10 needs Phase 9 merged and the owner's runs.
- Within a phase: tests first. `spec-kit.toml`, `combine.py`, `runner.py`, `cli.py` and `flow_named_e2e.rs` are shared files: tasks that touch one do not run at the same time.

## Parallel work

T002 and T003; T012 beside T011; the Rust core (T008, T009) beside the Python runner (T006, T007); T019 beside T017, T018.

## Implementation strategy

MVP is Phases 1 to 3 (a bug through the board). All of Phases 1 to 8 ship in one pull request by the owner's rule to bundle work, built as four stages with their
own commits and reviews.

## Milestones

Each milestone merges to `main` on its own, through one pull request (speckit-autopilot). The design (spec, plan, tasks) ships with its own pull request before M1.

### M1 — The preset and the move 🎯 MVP

- **Tasks**: T001–T047
- **Deliverable**: a project that states `preset = "spec-kit"` takes bugs, chores, features and epics from their label to their end on the board, red checks triaged, and what moved from the skill exists once.
- **Satisfies**: US1, US2, US3, US5, US6 (baseline), US7, US8; FR-001 to FR-015, FR-017 to FR-019, FR-022, FR-023, FR-024 (baseline), FR-025 to FR-027; FR-016 and FR-021 for the fixture
- **Verify**: every row of [quickstart.md](quickstart.md) §A (framework, view, orchestrator, `client-e2e-real`, the card and settings specs on three engines, the move and the skill's suites, among them the baseline's numbers by `autopilot-compare-runs.test.sh`); `scripts/tests/flow-own.test.sh`
- **Depends on**: —
- **Tier**: full
- **Size**: far over 15 tasks and 800 lines, kept whole: the owner asks for as few pull requests as possible (spec, FR-020; plan.md, decision D20), and a preset without `design` would send features nowhere while moved rubrics may not exist twice. Built in four stages, each with its cheap checks and reviews A and B on its commits, and each a point to hand over: **S1** T001–T025 (bug, bugfix, chore, triage), **S2** T026–T032 (feature), **S3** T033–T037 (epic), **S4** T038–T047 (move, baseline, fixture of the switch)

### M2 — This repository states the preset

- **Tasks**: T048–T051
- **Deliverable**: a task of this repository runs the preset's steps and its own steps, each shown with its layer.
- **Satisfies**: US4; FR-016, FR-020, FR-021; SC-005, SC-009
- **Verify**: `scripts/tests/flow-own.test.sh`; `cargo test -p micold-core --test role_prompt_contract`; `mise run client-e2e-real` (or the CI job `client e2e real`)
- **Depends on**: M1, a release with the preset in the owner's install
- **Tier**: full

T052 is not a milestone (no code): the close unit does it after the owner's runs.
