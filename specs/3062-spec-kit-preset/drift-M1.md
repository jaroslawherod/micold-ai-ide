# Drift M1: the diff against the paths tasks.md names

Stage S1 (T001 to T025). Each path is changed by a task of the stage although its line does not spell it out.

## The tests that the client tasks (T015, T019) write first, their fixtures and their browser config

- apps/client/e2e/named-flow.spec.ts
- apps/client/e2e/project-flow.spec.ts
- apps/client/e2e/stepsBoard.ts
- apps/client/e2e/task-steps.spec.ts
- apps/client/playwright.real.config.ts
- apps/client/tests/features/workspaces/projectFlow.test.tsx

## The card, its texts and the settings group of T015 and T019, which the tasks name by folder

- apps/client/src/features/coordination/TaskSteps.tsx
- apps/client/src/features/coordination/stepTexts.tsx
- apps/client/src/features/workspaces/ProjectFlowGroup.tsx

## The wire types and their generated files: `flow`, `flows` and `rounds` reach the client (T009, T014)

- crates/micold-core/src/platform/client_api/messages.rs
- packages/protocol/schema/client-api.schema.json
- packages/protocol/src/generated/client-api.ts

## Tests of named flows, format 2 and rounds beside the files that the tasks name (T008 to T024)

- crates/micold-core/src/coordination/task_steps/tests.rs
- crates/micold-core/tests/task_flow.rs
- crates/micold-daemon/src/coordination/task_flows/tests.rs
- crates/micold-orchestrator/tests/orchestrator/flow_worker.rs
- crates/micold-orchestrator/tests/orchestrator/task_steps_store.rs
- crates/micold-orchestrator/tests/orchestrator/worker_pods.rs

## The fake GitHub serves check runs, job repeats and labels for T002, T011 and T022

- crates/micold-e2e/src/trackers/fake_github.rs
- crates/micold-e2e/src/trackers/fake_github_runs.rs

## The orchestrator reads a preset's flows and needed skills, stores rounds and shows them (T009 to T018)

- crates/micold-orchestrator/src/coordination/flow_program.rs
- crates/micold-orchestrator/src/coordination/flow_source.rs
- crates/micold-orchestrator/src/coordination/operations/start_task.rs
- crates/micold-orchestrator/src/coordination/task_steps_store.rs

## `rerun` reads the URL of `origin` through the one git helper (T021)

- flow/micold_flow/worktrees.py

## The steps of `bug`, `bugfix`, `chore` and `triage-red` (T013, T018, T023), which the tasks name as `flow/steps/`

- flow/steps/choose-flow/instructions.md
- flow/steps/choose-flow/step.toml
- flow/steps/fix/instructions.md
- flow/steps/fix/step.toml
- flow/steps/open-flow-pr/instructions.md
- flow/steps/open-flow-pr/step.toml
- flow/steps/patch-spec/instructions.md
- flow/steps/patch-spec/step.toml
- flow/steps/plan-for-flow/instructions.md
- flow/steps/plan-for-flow/step.toml
- flow/steps/review-chore/step.toml
- flow/steps/review-patch/step.toml
- flow/steps/review-plan/step.toml
- flow/steps/triage-red/instructions.md
- flow/steps/triage-red/step.toml

## The recorded answers of `light` (T001) and the example bundle of format 2 (T023)

- flow/tests/bundles/2/bundle.json
- flow/tests/bundles/2/context.json
- flow/tests/bundles/2/journal.json
- flow/tests/bundles/light-answers/none/bundle.json
- flow/tests/bundles/light-answers/none/index.md
- flow/tests/bundles/light-answers/none/next.txt
- flow/tests/bundles/light-answers/none/show.json
- flow/tests/bundles/light-answers/none/show.txt
- flow/tests/bundles/light-answers/own/bundle.json
- flow/tests/bundles/light-answers/own/index.md
- flow/tests/bundles/light-answers/own/next.txt
- flow/tests/bundles/light-answers/own/show.json
- flow/tests/bundles/light-answers/own/show.txt

## Tests and fixtures of the framework beside the files that the tasks name (T004 to T012)

- flow/tests/fixtures/fr-003.md
- flow/tests/runner/test_formats.py
- flow/tests/runner/test_named.py
- flow/tests/test_cli.py
- flow/tests/test_combine.py

## The CI job of T003 is also in the verdict and the missed-plan checks

- scripts/ci/ci-complete-verdict.sh
- scripts/ci/ci-plan-miss.sh
- scripts/tests/ci-complete-verdict.test.sh

## Stage S2 (T026 to T032)

The runner tests for `of` of T026 in a file of their own, and what T027 needs of Git:

- flow/tests/runner/test_documents.py
- flow/micold_flow/worktrees.py
- flow/micold_flow/cli.py
- specs/3062-spec-kit-preset/contracts/runner.md

The browser test of T032, beside `flow_named_e2e.rs` that the task names:

- apps/client/e2e/named-flow.spec.ts

What the feature run and the new steps of T028 to T030 need beside the files that they name:

- crates/micold-orchestrator/tests/orchestrator/flow_worker.rs: a walk that does each step's work, parent folders for a commit
- crates/micold-orchestrator/tests/orchestrator/flow_named.rs: the preset's skills, a task that has started
- crates/micold-orchestrator/tests/orchestrator/flow_hand_off.rs: `is_settled` for `flow_feature.rs`
- crates/micold-orchestrator/tests/orchestrator/project_flow.rs: the preset's skills
- crates/micold-orchestrator/tests/orchestrator/worker_pods.rs: the module of `flow_feature.rs`
- flow/steps/choose-flow/instructions.md, flow/steps/plan-for-flow/instructions.md, flow/steps/open-flow-pr/instructions.md:
  what the flows `design` and `milestone` ask of the steps of S1
- flow/tests/test_presets.py: the steps and skills of the preset

The steps that T029 and T030 name by their names, each a folder under `flow/steps/`, and the fixture of the rubric points:

- flow/steps/{specify,clarify,review-spec,design-plan,review-design,design-tasks,review-tasks,review-documents,hand-off-design}
- flow/steps/{implement-milestone,review-milestone,close-spec,hand-off-milestone}
- flow/tests/fixtures/rubric-points.json

What the reviews of the stage changed beside the files of its tasks:

- .claude/skills/speckit-autopilot/rubrics/micold.md
- flow/steps/close-spec/instructions.md, flow/steps/design-tasks/instructions.md
- flow/tests/fixtures/fr-003.md
- specs/3062-spec-kit-preset/spec.md, specs/3062-spec-kit-preset/research.md, specs/3062-spec-kit-preset/contracts/helpers.md

The files of the steps of S2, each by its full path:

- flow/steps/clarify/instructions.md
- flow/steps/clarify/step.toml
- flow/steps/close-spec/instructions.md
- flow/steps/close-spec/step.toml
- flow/steps/design-plan/instructions.md
- flow/steps/design-plan/step.toml
- flow/steps/design-tasks/instructions.md
- flow/steps/design-tasks/step.toml
- flow/steps/hand-off-design/instructions.md
- flow/steps/hand-off-design/step.toml
- flow/steps/hand-off-milestone/instructions.md
- flow/steps/hand-off-milestone/step.toml
- flow/steps/implement-milestone/instructions.md
- flow/steps/implement-milestone/step.toml
- flow/steps/review-design/rubric.md
- flow/steps/review-design/step.toml
- flow/steps/review-documents/rubric.md
- flow/steps/review-documents/step.toml
- flow/steps/review-milestone/rubric.md
- flow/steps/review-milestone/step.toml
- flow/steps/review-spec/rubric.md
- flow/steps/review-spec/step.toml
- flow/steps/review-tasks/rubric.md
- flow/steps/review-tasks/step.toml
- flow/steps/specify/instructions.md
- flow/steps/specify/step.toml
- .claude/skills/speckit-autopilot/rubrics/spec.md: the link to the moved rubric
- .claude/skills/speckit-autopilot/rubrics/plan.md: the link to the moved rubric
- .claude/skills/speckit-autopilot/rubrics/tasks.md: the link to the moved rubric

## Stage S3 (T033 to T037)

The steps of T036, each a folder under `flow/steps/`, and the link to the rubric that moved:

- flow/steps/write-epic-plan/instructions.md
- flow/steps/write-epic-plan/step.toml
- flow/steps/review-epic/rubric.md
- flow/steps/review-epic/step.toml
- flow/steps/seal-epic/instructions.md
- flow/steps/seal-epic/step.toml
- flow/steps/create-epic-issues/instructions.md
- flow/steps/create-epic-issues/step.toml
- flow/steps/update-epic/instructions.md
- flow/steps/update-epic/step.toml
- .claude/skills/speckit-autopilot/rubrics/epic-plan.md
- .claude/skills/speckit-autopilot/rubrics/micold.md: the points of the rubric that only boardless runs rely on
- flow/tests/fixtures/rubric-points.json

What `epic` shares with `rerun` (whose comments and issues count), and the call in the program (T034):

- flow/micold_flow/github.py
- flow/micold_flow/rerun.py
- flow/micold_flow/cli.py

The fake GitHub serves sub-issues, blocked-by links, parents, timelines, the list of issues and a changed text (T035):

- crates/micold-e2e/src/trackers/fake_github.rs
- crates/micold-e2e/src/trackers/fake_github_epic.rs
- crates/micold-e2e/src/trackers/mod.rs

What the epic runs share with the other flow tests, and the step `update-epic` after each hand-off of the other flows:

- crates/micold-orchestrator/tests/orchestrator/flow_named.rs: `helper` and `gh`, which `rerun` uses too
- crates/micold-orchestrator/tests/orchestrator/flow_feature.rs
- crates/micold-orchestrator/tests/orchestrator/worker_pods.rs
- flow/tests/test_presets.py

Steps of S1 and S2 that say what the flow `plan` asks of them:

- flow/steps/plan-for-flow/instructions.md
- flow/steps/hand-off-milestone/instructions.md

The browser test of T037 is in the spec file of the other named flows, and uses the epic runs of T035:

- apps/client/e2e/named-flow.spec.ts
- crates/micold-orchestrator/tests/orchestrator/flow_epic.rs

The drift suite copies the framework's steps, where the skill's links to the moved rubrics lead (it failed since the
first link, in S1):

- scripts/tests/autopilot-schema-drift.test.sh

`update-epic` tells the coordinator of a line that does not hold with `ask_coordinator`: the hand-off report brings no
message when the task's own issue is closed (`hand_offs.rs`, `left`), and the plan adds no rule for the coordinator
(D18).

## Named by a task and unchanged

- crates/micold-orchestrator/src/coordination/operations/read_project_flow.rs (T010): it hands on what the core's
  `project_flow.rs` reads, so `flows` reaches `get_project_flow` by the change of T009. Proved by
  `flow["flows"] == show["flows"]` in `tests/orchestrator/project_flow.rs`.

## The fix of the review of S3

The runtime event `work_left` (a closed issue whose report names what remains), which the coordinator is to read and
its instructions, tool and guide name:

- crates/micold-core/prompts/coordinator.md
- crates/micold-core/prompts/worker.md
- crates/micold-core/src/coordination/wake.rs
- crates/micold-core/src/platform/mcp/tools.rs
- docs/user-guide/agent-tools.md

## Stage S4 (T038 to T047)

Tests, their stored input and the fixture, which the tasks name by folder or not at all:

- scripts/tests/autopilot-epic-both-ways.test.sh (T041 asks for a test in `scripts/tests/`)
- scripts/tests/autopilot.test.sh: the case of T040
- scripts/tests/fixtures/autopilot-moved/before.txt: the stored list of T038
- scripts/tests/fixtures/compare-runs/1-bugfix-2726.json
- scripts/tests/fixtures/compare-runs/2-feature-2903.json
- scripts/tests/fixtures/compare-runs/3-feature-2905.json
- scripts/tests/fixtures/compare-runs/4-feature-3218.json
- scripts/tests/fixtures/compare-runs/5-feature-3229.json
- scripts/tests/fixtures/compare-runs/6-feature-3230.json
- scripts/tests/fixtures/compare-runs/7-board-bug.json
- scripts/tests/fixtures/compare-runs/8-board-feature.json
- scripts/tests/fixtures/compare-runs/table.md
- scripts/tests/fixtures/micold-flow/flow.toml
- scripts/tests/fixtures/micold-flow/steps/ci-triage/step.toml
- scripts/tests/fixtures/micold-flow/steps/docs-check/step.toml
- scripts/tests/fixtures/micold-flow/steps/scoped-gate/step.toml
- scripts/tests/fixtures/micold-flow/steps/title-rules/instructions.md
- scripts/tests/fixtures/micold-flow/steps/title-rules/step.toml
- scripts/tests/fixtures/micold-flow/steps/visual-review/step.toml

The list of T039 is named in the skill's own page:

- .claude/skills/speckit-autopilot/README.md

Named by a task of S4 and unchanged: `issue.sh`, `plan-tasks.sh`, `plan.yml`, `flows/plan.md` and `plan-drift.sh` are
what T039 lists as staying (the exception of FR-018, and the point that `rubrics/micold.md` already names).

## Named by earlier tasks and unchanged

The documents of this feature that tasks cite (`contracts/helpers.md`, `contracts/preset.md`, `contracts/runner.md`,
`data-model.md`, `research.md`, `design/screens.md`), the pattern `autopilot*.test.sh` (read as `.test.sh`), and
`flow_steps_e2e.rs`, `project_flow_e2e.rs` and `read_project_flow.rs`, which run or pass on the change unchanged.
