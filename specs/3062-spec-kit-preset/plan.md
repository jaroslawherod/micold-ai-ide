# Implementation Plan: Autopilot becomes a preset

**Branch**: `claude/project-thread-ituxf5` | **Date**: 2026-12-31 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/3062-spec-kit-preset/spec.md`; ledger `autopilot.yml`

## Summary

The framework gets a second preset, `flow/presets/spec-kit.toml`, made of step folders in the form that `light` has. A default step can now
belong to named flows, so one preset holds six of them, and the program of the worker gives out the steps of the chosen one only. Reviews of
documents are steps of `build`, so a worker never starts an agent inside an agent. The board learns no new phase, tool or rule: a flow without a
pull request ends by today's `report_done`, and the coordinator learns the next milestone from today's report of a hand-off.

What touches GitHub and must not happen twice (issues of an epic, its status, repeats of a check) is code in `micold-flow`, not text. The
rubrics move to `flow/`; today's skill reads them there through links in its old places. This repository states the preset in a second pull
request, which waits for the owner's install.

## Technical Context

**Language/Version**: Python 3.11 or later, standard library only (`flow/`); Rust 1.97 (edition 2021); TypeScript with React Native; Bash for tests

**Primary Dependencies**: none new. The helpers of 6 call `gh api`, which every worker has

**Storage**: no migration. The stored flow gets format 2, only where a flow needs it; the worker's journal and the stored step view get
optional keys ([data-model.md](data-model.md))

**Testing**: `unittest` of the flow program, `cargo test`, the orchestrator suite (real orchestrator, daemon and flow program over sockets, fake
GitHub), browser tests against a real orchestrator (`mise run client-e2e-real`), which get a job in CI here, Playwright against the mock

**Target Platform**: Kubernetes pods on Linux; the web client on current Chromium, Firefox and Safari

**Project Type**: a text and Python framework used by a web service with daemons and a web client

**Performance Goals**: `micold-flow next` stays below 1 s in this repository; check of a project below 10 s (the limit of #3060)

**Constraints**: a project with `light` or without files gets byte for byte the same bundle, index and answers (SC-006); a flow stays within 200 files,
1 MiB, 96 KiB of instructions and 120 KiB of agents

**Scale/Scope**: 27 requirements, 8 stories; five milestones in two pull requests, and the result page

## Constitution Check

*Checked before research and again after design: same result.*

| Principle | Result | How |
|---|---|---|
| I. Test-First | PASS | Each milestone starts with failing tests and ships end-to-end tests over real sockets with the real daemon and flow program. Texts are tested by what `next` gives |
| II. Multi-Session | PASS | Chosen flow, results and review rounds are kept per task and start, as steps are today. What two hand-offs do at once is settled on GitHub by a claim (6) |
| III. Worktree | PASS | Nothing creates or switches a worktree; documents are written and committed in the task's own |
| IV. Kubernetes, user-owned data | PASS | No new service and no new store. GitHub is reached by the worker with its own token |
| V. TypeScript client, Rust core | **EXCEPTION** (kept from #3060) | Flow program and helpers are Python in `flow/`. What a result means for the board stays Rust; client types are generated |
| VI. Linux daemons, web client | PASS | Card, dialog and settings on Chromium, Firefox and WebKit, at 390 px too |
| VII. Documentation | PASS | `docs/user-guide/project-flows.md` and the contributor page change in the same pull requests |
| VIII. Shared components | PASS | Existing parts only: `Mark`, `AppText`, `AppDialog`; no new primitive |
| IX. Domain layout | PASS | Rust changes stay in the modules of #3060 and #3061; the framework keeps its own layout in `flow/` |

## Design

Decisions and rejected alternatives: [research.md](research.md). State: [data-model.md](data-model.md). Interfaces:
[contracts/preset.md](contracts/preset.md) (forms, preset, step list), [contracts/runner.md](contracts/runner.md) (program and runtime),
[contracts/helpers.md](contracts/helpers.md) (what touches GitHub). Pictures: [design/screens.md](design/screens.md).

### 1. Named flows in one preset (FR-001, FR-002, FR-012; concern 1)

- `presets/<name>.toml` may give an action a **list** of default entries, each with `flow`, `labels` and `paths` as a project's entry has. `flow` is one name or a
  list of names. The preset states its names in `flows`. `light.toml` does not change.
- `combine.py`: `PRESETS = ["light", "spec-kit"]`; `layers()` takes the chosen preset; `flow` of a project's entry is checked against the preset's
  `flows`, also when the project replaces `choose-flow`. Under `light` today's rule stays.
- A bundle has **format 2** when its preset is not `light` or a step uses a new form, else format 1 as today. A program or daemon from before
  refuses format 2 by itself (`_document` in `runner.py`, `TaskFlow::read`), so an old daemon never runs half of a flow: the start is answered with
  `flow_refused`, as #3060 has it. Stored format 1 and every journal stay readable; the journal stays format 1 with optional keys.
- `replace` and `skip` take the place of all defaults of an action. With `flow` on it, `replace` does so for that flow alone, as today's rule for a
  condition says (`_does_not_apply`), so story 3 scenario 3 needs nothing new.
- `show` prints for such a preset each named flow with its steps in order; `show --flow <name>` one of them; `--json` stays one document, with `flows`.

### 2. The preset's steps (FR-003 to FR-006, FR-010, FR-013; concerns 4 and 5)

The full list with flow, kind and origin of each text is in [contracts/preset.md](contracts/preset.md), *Steps*. The rules behind it:

- **What runs where** (concern 4). Everything that writes runs in the worker's conversation. Only reviews are fresh agents, given out as steps of
  their own, also those of documents inside `build`: specify, clarify, *review*, plan, *review*, tasks, *review*. A failed review is given
  again after the correction, and the third failure asks the coordinator: that is what the program does today for any step. So no agent has to start
  another, and FR-006's three rounds and FR-005's order need no text that a model could forget.
- **No step states a model.** The task's model and effort are the project's setting (`propose_worker_setting`). So no step can fail for a missing model and
  the preset assumes nothing; a project that wants another model for a review copies that step (FR-026 of #3060). What the lost split of
  strong and cheap models costs is what the comparison measures.
- **Spec Kit skills** (FR-011): a prompt step names those it uses in the new key `needs`. They are frozen with the task like today's skill steps and used
  as `task-flow:<name>`; the step still runs in the conversation. A missing one is a mistake at the line of `preset`, all of them at once.
- **Work that is already there** (FR-013): a step of documents states `of`, the files it is about. When it passed, the worker commits that fact beside the
  documents (a trailer with the digest of those files). A step is passed over when it, or a later one of its action with the same `of`, has passed for the
  files as they are. This holds after a new visit, a lost journal and a new start on the branch.
- **Nothing of this repository** (FR-010): `flow/tests/test_general.py` fails on its name, tools, languages and folders in any file of the preset.
- **Size** (concern 5): 13 skills of Spec Kit are 164 KB here, the preset's texts at most 60 KB: about 60 files and 0.3 MiB. A test holds this repository's
  own flow to half of each limit.

What a rubric or a rule loses or what the board does instead is listed in [research.md](research.md), R12 (FR-006).

### 3. The program with a chosen flow (FR-002, FR-014; concerns 2 and 3)

`flow/micold_flow/runner.py`, for a flow of format 2 only:

- `flow <name> [<why>]` takes only the preset's names; `done` of `choose-flow` is refused before it. The reason is `brief`, `label`, `text` or `answer`.
- **Changed choice** (concern 3): in Plan, also after a plan was reported invalid, `choose` gives `choose-flow` again and then Plan's steps. The board
  needs nothing: the task is in Plan already. The answer to `at plan` names the call, so the worker's instructions do not change.
- **No pull request** (concern 2): the end of Implement says `wait: report that the work is done` and names `report_done` with `succeeded` only when the task did
  not come back (`returned` is null) and each default step of `open-pr` fails its condition for flow or labels. It is read from flow and conditions, not from what ran:
  after a return no step of `open-pr` is given out in any flow, so *none applied* would end a red pull request as done. After `returned red`, `changes` or
  `conflict` the answer is always `wait: report the pull request again`, as today. The board already ends a task without a pull request as `DoneWithoutPr` and runs
  its hand-off. For `plan` the default step has the condition `labels = ["plan:file"]`, so the two places of the plan are one flow. The exact rule, also for a
  project's own steps of `open-pr`: [contracts/runner.md](contracts/runner.md), *Answers*.
- **An answer that comes late**: `answered` also gives the prompt step in hand its time anew (today it is refused without a stop), so a question asked in `choose-flow` or
  `clarify` costs no attempt and no second question.
- Steps of other flows are passed over as conditions are today, so an older reader of the journal understands them.

### 4. What the board shows and requires (FR-014, FR-015, FR-023; concern 7)

- `StepsReport` gets `flow` and `rounds`; `task_steps.rs` marks a step of another flow *left out* with the new reason `other_flow`. `missing` names no such
  step. While no flow is chosen it names `choose-flow` and the steps for all flows. Only for format 2: a `light` project's own flow names stay as they are.
- A client gets no step of another flow, and before the choice only those for all. The card names the flow in each of its forms, the dialog has one line
  with flow and review rounds, the settings say the flows of a step in the line that has its conditions.
- **Review rounds**: the program counts each verdict of a review by step in `rounds`, over all visits. `record_steps.rs` adds what an earlier journal or
  start of the task had. Tokens by kind for each task exist (#3141, `GetTokenUse`).
- **The numbers on the issue**: the prompt of a hand-off (`hand_offs.rs`, `words`) gets one line with tokens by kind and review rounds of the task, taken from the
  store; the hand-off steps of the preset put it into their comment as it is. So the comparison has a durable source for every task.

Rules of `docs/development/ui-design-rules.md` (result of `ui-design`; no deviation): **R-PRIN-1**, **R-PRIN-3** (`#principles`), **R-SPACE-1** to **R-SPACE-3**
(`#spacing-scale`), **R-TYPE-1**, **R-TYPE-2**, **R-TYPE-4** (`#type-scale-and-roles`): `caption`, `muted`; **R-COLOR-2**, **R-COLOR-4** (`#colour-roles`): no status
colour for a flow; **R-CARD-1** (`#cards`), **R-ICON-1**, **R-ICON-2** (`#iconography`), **R-DIALOG-1** (`#dialogs`), **R-STATE-1** to **R-STATE-3**
(`#empty-loading-and-error-states`). New text wraps, at 390 px too. English and Polish.

### 5. A feature as several tasks (FR-004, FR-007, FR-008; concern 8)

- `choose-flow` reads the milestones of `specs/<issue>-*/tasks.md` on the default branch with `micold-flow milestones <issue>`: name, brief, merged or not.
  A milestone is merged when its tasks are ticked there. The same call gives `hand-off` the next one and tells a milestone task whether it is the closing one,
  so neither rests on memory.
- The hand-off of a design or of a milestone that is not the last leaves the issue open and reports `left`. The runtime sends that report as `issue_left_open`
  today. Its text ends with the one task to queue now: title, brief, issue, and that it is not queued when it is on the board already. **The coordinator gets no
  new rule**: its instructions already say to queue what a report leaves.
- A hand-off that was given up wrote no report. A preset may state for a flow what its coordinator does then (`given_up` in the preset, kept in the
  bundle); `hand_offs.rs` puts it in place of the general `next` of `hand_off_given_up`. For `design` and `milestone`: queue one task of this issue with the brief
  "the first milestone in the task list on the default branch that is not merged". `choose-flow` resolves it from the list itself.
- **Closing**: the last step of `build` in `milestone` compares what is built with the specification (`speckit-converge`, `speckit-tdd-verify`) and sets the
  closed status, when the list has no other open milestone. Unbuilt work that does not fit becomes a further milestone in the same task list, which makes that one the closing one.
  `open-pr` and `hand-off` ask the list again, so a milestone that was added meanwhile takes over.

### 6. Work on GitHub that must happen once (FR-009, FR-026, FR-027)

New modules `flow/micold_flow/github.py` (calls `gh api`), `epic.py`, `milestones.py` and `rerun.py`, called as `micold-flow epic …`, `milestones …` and `rerun …`. Not tied to a
journal. Today's skill keeps its own scripts for an epic until M4 of #3059 (7); the markers in the epic are the same. Contract: [contracts/helpers.md](contracts/helpers.md).

- `epic check|read|seal|issues|progress|close|left`: form and limits of the plan (today's text form, so epics planned before the move stay usable), the digest of the
  reviewed text, one issue for each milestone, the status line and the end of the epic. Issues are found again by today's marker in a list, not in GitHub's
  search, which lags.
- **The seal is of what was reviewed.** `epic read` gives the reviewer the plan and its digest from one reading; the reviewer names the digest in its answer; `epic seal <n>
  --reviewed <digest>` refuses when the epic has another text by then, and writes that digest, not a new one. `issues` refuses a plan whose text is no longer the sealed
  one. A refused seal brings the review back (step `seal-epic`: `failed`, an empty commit, `next`), since a review counts for one commit.
- **Two hand-offs at once** see all issues closed: each writes a claim as a comment, and only the one with the lowest number goes on.
- **A hand-off that stops half way** of the end of an epic: the issue for what is left, the result and the claim have markers, each write is looked for before it is made, and the claim
  ends last. So the next run finds how far it came, does the rest, and stays with the outcome that was begun.
- `rerun <check> --class ci|flaky --evidence <line>` counts the repeats of a check for a commit by its own comments on the pull request, refuses one too many, writes
  class and evidence, asks for the repeat and returns once GitHub lists the new run. The runtime then reads the checks as today.
- **A project's own verdict** (FR-009) is a step `before` of `on-red`; `triage-red` says that it wins over the worker's own reading.

### 7. The move (FR-017 to FR-019; concern 6)

- The six rubrics become `rubric.md` of the preset's review steps, without what names this repository; the constitution, which each of them asks for, has
  most of that already. In their old place stands a **relative link** to the new file. So the skill, its prompts and a run whose texts were read before the move
  find them, and there is one copy. What is removed from a rubric and boardless runs rely on (`plan-drift.sh`, the gate list, the points that name this repository) goes to the skill's `rubrics/micold.md`, which its review task gives beside the linked rubric (FR-019). A branch from before the move has its own old files, and gets links with its next merge of `main`.
- **What an epic needs stays in the skill as a listed exception** (FR-018): `plan-tasks.sh`, the epic part of `issue.sh` (`plan`, and what `done` does to the epic),
  `render_plan` of `schema.py`, `schemas/plan.yml`, `tasks/plan-epic.md`, `tasks/create-tasks.md` and `flows/plan.md` do not change and have kind `boardless` in the list below. The reason stands there: a boardless
  run starts from a YAML template with a dry run, knows Jira (exit 3), has no step that seals, and closes the epic in the one call that closes the issue (`EPIC_CLOSED`), without the check of
  its acceptance lines. As calls of `micold-flow epic` they would need all of this in the framework, for a skill that M4 of #3059 removes. Only the rubric is shared.
- **The two kinds of runs meet in one epic**: section, markers, list and status line are the same, and what only the framework writes (seal, claim, result) leaves the scripts' parsing alone. A test holds this both
  ways: issues made by `epic issues` are `exists` for `plan-tasks.sh`, and the reverse; `issue.sh done` and `epic progress` count the same. An epic closed by a boardless run is closed for `epic progress`: it changes nothing.
  A plan from a boardless run has no seal, so a `plan` task on the board reviews it before it adds issues.
- `brief.py` keeps what reads ledgers, and takes milestones from `milestones.py`.
- `.claude/skills/speckit-autopilot/moved.toml` lists every file of the skill, of `scripts/autopilot/` and of `autopilot-issue` once, with its kind.
  `scripts/tests/autopilot-moved.test.sh` holds: the list is complete; each old path that the skill named before the move still leads to a file; nothing
  outside `flow/` repeats a passage of a moved file (6 lines in a row), but for the listed exceptions, each with its reason.

### 8. This repository as a user (FR-016, FR-020, FR-021; stories 4 and 5)

`.micold/flow/flow.toml` states `spec-kit` and has these own steps. A command step ends with 1 for *no* and anything else but 0 for *could not run*, which stops the flow, so the
scripts are not called bare; each wrapper is `run.sh` in its step's folder, and the scripts stay as they are.

| Action | Step | Kind | Does |
|---|---|---|---|
| `check` (replace) | `scoped-gate` | command, 120 minutes | first asks Git for the merge base with `origin/main`: none ends with 2. Then `scripts/autopilot/scoped-gate.sh`: 0 stays 0; 126, 127 and 128 or more (a tool is missing, a signal) become 2; every other end (`cargo fmt` 1, clippy and tests 101, a suite's own number) becomes 1 |
| `check` (after), `paths` `docs/**`, `specs/**`, `.claude/**` | `docs-check` | command, 5 minutes | `scripts/checks/check-doc-set-complete.sh origin/main HEAD`: its 0, 1 and 2 mean the same already |
| `review` (after), the paths of `visual-change.sh` | `visual-review` | review | the design rules |
| `on-red` (before) | `ci-triage` | command, 10 minutes | finds the open pull request of the branch with `gh api`, calls `scripts/ci/ci-triage.sh <pr>` and prints its verdict. Ends with 0 for every verdict, also `CODE`, for which the script ends with 1: a verdict is no failed attempt, and `triage-red` acts on it. No pull request, or no verdict in the output: 2 |
| `open-pr` (before), `flow` all but `plan`; once more for `plan` with the label `plan:file` | `title-rules` | prompt, 10 minutes | the rules for titles |

`triage-red` reads `CODE` as *code*, `KNOWN_FLAKE` as *known flaky* with the issue that the verdict names, `INFRA` as *CI trouble*; a failed check that the verdict lacks it classes itself. `.micold/prompts/worker.md`
is removed: all it says is in the runtime's instructions or the preset. `flow-own.test.sh`, which a change under `flow/` selects too, runs `micold-flow check` on the folder with `flow/` of the same commit, and each wrapper against stand-ins for its script.

It is **pull request 2**, one commit to revert. It stays a draft whose first line says what it waits for: a release with the preset, and the owner's word that the
install runs it.

## Requirements and tests

Layers: **F** `unittest` of the flow program with a real git repository and a stand-in `gh`; **C** unit test in `micold-core`; **O** orchestrator suite: real
orchestrator, daemon and flow program, fake GitHub that the stand-in `gh` talks to; **B** browser against a real orchestrator, in CI from M1; **W** Playwright against the mock on
three engines; **T** `scripts/tests`.

| Requirement | Where | Tests | Milestone |
|---|---|---|---|
| FR-001 | 1 | F: bundle, index, `show` and answers of `light` against recorded ones from before; O: the suites of #3060 and #3061 unchanged | M1 |
| FR-002 | 1, 3 | F: for each flow the walk of `next` equals `show --flow`; no other name; the end of Implement for each flow, with and without `plan:file`, first and after each of `returned red`, `changes`, `conflict` and `merged`: `report_done` only for `plan` without the label; `answered` with a prompt or skill step in hand and no stop gives it its whole time again, is refused for a command, a review or nothing in hand; with no flow chosen the answer asks for `flow <name>`, never `report_done`; O and B below | M1 to M3 |
| FR-003 | preset.md, *Labels* | F: the text of `choose-flow` has each label and contradiction of the spec's table (from a fixture of the table); O: flow label over type label, a contradiction asked once with no plan before the answer, label written | M1 |
| FR-004, FR-007 | 5 | F: `milestones` over lists with none, one, all merged and one added; O: design, two milestones, one issue; next one only after the hand-off, with auto-start on; one added on the way; a hand-off given up | M2 |
| FR-005, FR-006 | 2; R12 | F: order and conditions of each action; F: each point of the old rubrics is in the new one or in R12's list; O | M1 to M3 |
| FR-008 | 2 | F: no text of the preset tells to merge, approve or wait for CI; O: `report_pr` leads to CI and the task stays the runtime's | M1 |
| FR-009 | 6 | F: `rerun` over counts (flaky: first yes, second no; CI trouble: two yes, third no), commits, a lower limit, an owner's go-ahead, a check that is no Actions job; O: each class; a red `bug` whose check is run again, whose worker then reports the pull request with `report_pr` and is in CI again, never `report_done`; CI trouble to the board's limit; a report that reads the old failure | M1 |
| FR-010 | 2 | F: `test_general.py` | M1 |
| FR-011 | 2 | F: no skill, one missing, all missing: every name in one answer; O: refused start with the same text; B | M1 |
| FR-012 | 1 | F: mistakes for flow names, `skip` or an unconditional `replace` of `open-pr` under a preset with named flows, `copy` of a preset's step; O: `get_project_flow` equals `show --json` | M1 |
| FR-013 | 2 | F: passed work kept over a new visit, a deleted journal and a changed document; O: a design whose worker gets a new pod | M2 |
| FR-014 | 3, 4 | C: view and `missing` before and after the choice; O: a report with only the own flow's steps passed; W, B | M1 |
| FR-015 | 4 | W, B | M1 |
| FR-016, FR-021 | 8 | T: `check` on the own files, also with a mistake put in; each wrapper against a stand-in that ends with 0, 1, 2, 101, 127 and by a signal, without a merge base, and a triage of each class; O, with stand-ins for `cargo` and the triage: a task with a copy of them, a change in the client's sources and one elsewhere; a failing test (101) gives the check again after the fix and stops nothing; a red check with verdict `CODE` reaches the fix without a failed attempt | M4 with the copy as a fixture; M5 |
| FR-017, FR-018 | 7 | T: `autopilot-moved.test.sh`, each rule with a case that breaks it; T: one epic worked on by the scripts and by `micold-flow epic`, both ways (7) | M4 |
| FR-019 | 7 | T: the suites of the skill; every path from before the move, from a stored list; SC-007 by real runs | M4 |
| FR-020 | 8 | the order of the pull requests; T: PR 2 reverts clean | M5 |
| FR-022 | below | O and B | each |
| FR-023 | 4 | C: rounds over visits and journals; O: rounds and tokens of a finished task, and the line in the hand-off's prompt | M1 |
| FR-024 | `comparison.md` | T: the numbers of the baseline come out of `scripts/autopilot/compare-runs.py` again from its stored input | M4; rows after M5 |
| FR-025 | docs | docs build, link check | M1 to M5 |
| FR-026, FR-027 | 6 | F: `epic issues`, `close` and `left` stopped after each of their writes and run again: nothing twice, nothing missing; a text changed between review and seal, and between seal and `issues`; a changed plan, more than 12 milestones, two at once; O: a plan changed after its review is reviewed again; scenarios of story 8, in the issue and as a file | M3 |

**End to end (FR-022).** `crates/micold-orchestrator/tests/orchestrator/flow_named.rs` (M1), `flow_feature.rs` (M2) and `flow_epic.rs` (M3) walk real tasks from the label to the
end; the test plays the model by doing what `next` says, and compares each step with `show --flow`. `flow_named_e2e.rs` with `apps/client/e2e/named-flow.spec.ts` does it with the web client: a
bug from start to merge, a feature's cards, settings, and the refused project. A stand-in `gh` (`crates/micold-orchestrator/tests/support/gh.py`) sends `gh api` to the fake GitHub, so
the helpers run unchanged. The suites in O speak the web client's own protocol to the orchestrator; the browser is there where the
spec asks what the owner sees. Each test is run once with its behaviour taken away (`tdd/cycle-log.md`).

**In CI.** The browser tests against a real orchestrator run by hand today, so they catch nothing on a pull request. M1 adds the job `client e2e real` to `ci.yml`: the tests of
`flow_named_e2e.rs`, `flow_steps_e2e.rs` and `project_flow_e2e.rs` in Chromium, for changes under `flow/`, `apps/client/` and `crates/`.

## Milestones and pull requests

The design has its own pull request; then **two pull requests** of code, then the result page.

| Milestone | Delivers | Seen when done | Pull request |
|---|---|---|---|
| **M1 Named flows; bug, bugfix, chore** (US1, US3, US7) | design 1, 3, 4; the steps of these three flows with their rubrics moved; `rerun`; card, dialog, settings; the CI job; guide | a labelled bug goes to its merged pull request in a project with a file of two lines | PR 1 |
| **M2 A feature** (US2) | flows `design` and `milestone`, `of`, `milestones`, `given_up`; guide | a feature with two milestones ends with three merged pull requests and one closed issue | PR 1 |
| **M3 An epic** (US8) | flow `plan`, `epic`, update after an issue; guide | an epic is planned, its issues run, and the last one closes it | PR 1 |
| **M4 The move** (US5, US6) | links in place of moved files, `moved.toml` and its test, what is dropped, baseline in `comparison.md`, contributor page | the suites of the skill are green and nothing exists twice | PR 1 |
| **M5 The switch** (US4) | `.micold/flow/`, `worker.md` removed, CI check of the own files | the end-to-end test with this repository's own files | PR 2 |

Why two: FR-020 needs the switch in its own pull request behind a release. All else ships together: a preset without `design` would send features nowhere, and
without M4 the moved rubrics would exist twice on `main` (a link is set in the same commit as the move of each file, from M1 on). The feature flow's one milestone for each pull
request is departed from as in #3060 and #3061, since the owner asks for few. Each milestone has its own commits, cheap checks and reviews A and B on the branch.
In [tasks.md](tasks.md) a milestone is one pull request, so M1 to M4 above are the four stages of its M1, and M5 is its M2.

**After PR 2** (owner's stack): one bug and one feature on the board and one bug or chore in a cloud thread; M5 itself is the feature milestone run after the move (SC-007). Their rows and the
conclusion go into `comparison.md` in a last pull request of documents, which also closes the spec. The issue stays open until then.

## Risks

| Risk | Answer |
|---|---|
| A real model does not follow a text | What must be exact is a step, a condition or code. The rest is seen in the two real runs, before M4 of the epic removes the skill |
| A design runs on one model and gets dearer or worse | Measured by the comparison; a project can state a model by a copied step |
| Two programs write an epic until M4 of #3059 | Same markers, held by a test with one epic for both; the scripts do not change |
| Links are not followed by a tool | Claude Code's Read, `grep -r` with a named file, `git` and the packing of #3060 follow or keep them; `autopilot-moved.test.sh` reads each through its old path |
| PR 1 is large | Four milestones reviewed one after the other, each on its own commits; `light` is held by recorded results |
| The new CI job is slow or flaky | Chromium only, three files, shared build cache; it is not required for changes outside the paths above |
| Spec Kit changes its skills or folders | The preset names skills and `specs/<number>-*` only; a missing skill is refused with its name |
| An install is rolled back while tasks of format 2 run | Their flow is refused as unreadable, as #3060 says for every newer format; other tasks go on |

## Project Structure

### Documentation (this feature)

```text
specs/3062-spec-kit-preset/
├── spec.md, plan.md, research.md, data-model.md, quickstart.md, autopilot.yml
├── contracts/  preset.md  runner.md  helpers.md
├── design/screens.md
└── comparison.md                      # M4, rows after M5; its input in scripts/tests/fixtures/compare-runs/
```

### Source Code

New files are marked.

```text
flow/presets/spec-kit.toml                         # new
flow/steps/<the steps of contracts/preset.md>/     # new
flow/micold_flow/combine.py, runner.py, text.py, cli.py
flow/micold_flow/github.py, epic.py, milestones.py, rerun.py     # new
flow/tests/                                        # new test_general.py, test_presets.py, test_epic.py, test_milestones.py, test_rerun.py
crates/micold-core/src/coordination/task_flow.rs, task_steps.rs
crates/micold-core/src/platform/client_api/task_steps.rs, project_flow.rs
crates/micold-orchestrator/src/coordination/hand_offs.rs, operations/record_steps.rs, operations/read_project_flow.rs
crates/micold-orchestrator/tests/orchestrator/     # new flow_named.rs, flow_feature.rs, flow_epic.rs, flow_named_e2e.rs
apps/client/src/features/coordination/TaskSteps.tsx, features/workspaces/ProjectFlowGroup.tsx, i18n/en.json, pl.json
apps/client/e2e/                                   # new named-flow.spec.ts; task-steps.spec.ts, project-flow.spec.ts
.claude/skills/speckit-autopilot/                  # links in rubrics/, new moved.toml
scripts/autopilot/brief.py; new compare-runs.py
scripts/tests/                                     # new autopilot-moved.test.sh; flow.test.sh
.github/workflows/ci.yml, mise.toml
docs/user-guide/project-flows.md, docs/development/ (new project-flow.md with its docs/SUMMARY.md entry)
.micold/flow/                                      # new, PR 2; .micold/prompts/worker.md removed
```

## Complexity Tracking

| Violation | Why Needed | Simpler Alternative Rejected Because |
|---|---|---|
| V: Python beside Rust (kept from #3060) | The framework runs in other projects' CI and in every worker without a build | A Rust program would need a build for each platform of a foreign CI; decided in #3060, R1 |
