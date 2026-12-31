# Contract: a preset with named flows, and the Spec Kit preset

Adds to [#3060's flow-files.md](../../3060-project-flows/contracts/flow-files.md). What is not said here stays.

## A project's files

- `preset`: `light` or `spec-kit`.
- `flow` of an entry: one name or a list of names; any one matches. Names are those of the preset (`unknown flow "<name>"` with the nearest), also beside a replaced
  `choose-flow`. Under `light`: as before, one name or a list.
- `step.toml` of a `prompt` or `skill` step may have
  - `needs = ["<skill>"]`: skills of the project that its text uses. Frozen with the task as `task-flow:<skill>`. It does not make the step an agent.
  - `of = ["specs/*/spec.md"]`, also on a `review`: the documents the step is about, globs in the harness repository. Only on steps of `write-plan`, `review-plan` and `build`.
- `skip` and an unconditional `replace` take the place of every default step of the action, but are refused for `open-pr` (below); a `replace` with conditions only where they match.

| Mistake | Reason text |
|---|---|
| skill that a step of the preset needs is not there | `the preset "spec-kit" needs the skill "<name>", which .claude/skills does not have: see "Install Spec Kit" in docs/user-guide/project-flows.md`, at the line of `preset`, one for each |
| the same for a project's own or copied step | `skill "<name>" does not exist` at its `step.toml`, as before |
| `open-pr` with `skip`, or a `replace` without conditions, under a preset with named flows | `open-pr cannot be skipped or replaced for every flow: name the flows in replace.flow` |
| `choose-flow` with `skip`, under a preset with named flows | `choose-flow cannot be skipped: the preset has named flows` |
| `needs` on a command or review, `of` on a command or in another action | `a <kind> cannot state <key>` / `of has no use in <action>` |

A project's file of a flow that uses a list or one of the two keys gives a bundle of format 2.

## `flow/presets/<name>.toml`

```toml
flows = ["bug", "bugfix", "design", "milestone", "chore", "plan"]

[actions]
ready.default = { step = "ready" }
review.default = [
  { step = "review", flow = ["bug", "bugfix", "milestone"] },
  { step = "review-milestone", flow = "milestone" },
]

[given_up]               # what the coordinator does after a hand-off that was given up
design = "…"
```

A default is one entry or a list; an entry has `step` and the conditions of a project's entry. `light.toml` is unchanged and has no `flows`.

## Bundle, format 2

As [bundle.md](../../3060-project-flows/contracts/bundle.md) with: `format` 2; `flows`, the preset's names; `given_up`, by flow, `{}` without; `when.flow` is null, a text or a list; a step has `of`
(empty list without). `flow.json` in the frozen folder has `format`, `flows` and `actions`. Format 1 is written for every other flow, byte for byte as before.

## Steps

*Kind*: p prompt in the conversation, r review by a fresh agent. *Min*: `harness.minutes`, stated in each `step.toml` (at most 120, and 30 in `hand-off`). *From*: where today's text or rule comes from. Steps without a new name are those of `light`.

| Action | Step | Flows | Kind | Min | Does | From |
|---|---|---|---|---|---|---|
| ready | `ready` | all | p | 30 | | |
| choose-flow | `choose-flow` | all | p | 30 | *Labels* below; asks, and goes on by `answered` when the answer has come; calls `flow <name> <why>` and writes the one flow label | flows/choose.md, issue.sh |
| prepare | - | | | | | |
| write-plan | `plan-for-flow` | all | p | 60 | the plan that the flow asks for; for `milestone` from `milestones`; for a flow that does not fit: `choose` | flows/*.md, tasks/bug.md |
| review-plan | `review-plan` | all | r | 30 | does the plan fit issue and flow, does each acceptance line have a test | new |
| build | `specify` | design | p, of spec | 60 | `speckit-specify`; the folder is `specs/<issue>-<name>` | tasks/spec.md |
| | `clarify` | design | p, of spec | 60 | `speckit-clarify`; answers itself what the repository settles, asks the rest at once, works on what does not depend on it, and goes on by `answered` when the answer has come | tasks/clarify.md |
| | `review-spec` | design | r, of spec | 60 | rubric spec | rubrics/spec.md |
| | `design-plan` | design | p, of plan | 120 | `speckit-plan` | tasks/plan.md |
| | `review-design` | design | r, of plan | 60 | rubric plan | rubrics/plan.md |
| | `design-tasks` | design | p, of tasks | 120 | `speckit-tasks`, `speckit-tdd-plan`, `speckit-analyze`; milestones, few and large | tasks/tasks.md, milestones.md, milestone-format.md |
| | `review-tasks` | design | r, of tasks | 60 | rubric tasks | rubrics/tasks.md |
| | `patch-spec` | bugfix | p, of record and spec | 120 | reproduce; `speckit-bugfix-report`, `-patch`, `-verify` | tasks/bugfix.md |
| | `review-patch` | bugfix | r, of record and spec | 60 | rubric bug | rubrics/bug.md |
| | `fix` | bug, bugfix, chore | p | 120 | reproduce, failing test first, least fix, limits of size | tasks/bug.md, chore.md |
| | `implement-milestone` | milestone | p | 120 | `speckit-implement`, `speckit-tdd-run`; this milestone only; ticks its tasks, one commit for each, so a step given again goes on there | tasks/implement.md, verify.md |
| | `close-spec` | milestone | p | 120 | asks `milestones` whether it is the closing one; then `speckit-converge`, `speckit-tdd-verify`, status Closed; else it is done | tasks/close.md |
| | `write-epic-plan` | plan | p | 120 | the plan in the epic, or in `specs/<epic>-<name>/plan.md` with `plan:file`; ends with `epic check` | tasks/plan-epic.md, split-milestones.md |
| check | - | | | | nothing until the project names its command | |
| review | `review` | bug, bugfix, milestone | r | 30 | correctness | code review of today |
| | `review-chore` | chore | r | 60 | correctness; for documents alone truth and completeness | tasks/docs-only.md |
| | `review-milestone` | milestone | r | 60 | conformance to the milestone, its documents and the constitution | rubrics/conformance.md |
| | `review-documents` | design | r | 60 | the documents together: truth, completeness, no product code | tasks/close.md, 4 |
| | `review-epic` | plan | r | 60 | rubric epic-plan, read where the plan stands. With `$MICOLD_FLOW_PROGRAM` set it reads by `epic read <n>` and ends its answer with `Read: <digest>` (a plan in a file: `epic read` names the file, which it reads) | rubrics/epic-plan.md |
| | `seal-epic` | plan | p | 30 | `epic seal <n> --reviewed <digest>` with the digest that the reviewer named (a plan in a file: `epic seal <n>`, without `--reviewed`). Refused because the text is another one: `failed`, then `git commit --allow-empty` and `next`, which gives `review-epic` again | new |
| open-pr | `open-flow-pr` | all but plan | p | 30 | title and text; asks `milestones` once more in `milestone` | tasks/pr.md |
| | `open-flow-pr` | plan, label `plan:file` | p | 30 | the same | |
| on-red | `triage-red` | all | p | 120 | class first, by the verdict of a project's step before it when there is one; then code, `rerun` or the coordinator | tasks/red-ci.md, ci.md |
| on-changes, on-conflict | of `light` | all | p | 120 | | |
| hand-off | `hand-off` | bug, bugfix, chore | p | 30 | | |
| | `hand-off-design` | design | p | 30 | leaves the issue open, reports every milestone and the one to queue | tasks/handoff.md |
| | `hand-off-milestone` | milestone | p | 30 | not the closing one: the next to queue; the closing one: `hand-off`'s way | tasks/handoff.md |
| | `create-epic-issues` | plan | p | 30 | `epic issues` | tasks/create-tasks.md |
| | `update-epic` | bug, bugfix, chore, milestone | p | 30 | `epic progress`, when the hand-off closed the issue; for the last one the acceptance lines, then `epic close` or `epic left` | issue.sh |

`of` is: spec `specs/*/spec.md`; plan `specs/*/plan.md`, `research.md`, `data-model.md`, `contracts/**`; tasks `specs/*/tasks.md`; record and spec `specs/*/bugs/**`, `specs/*/spec.md`. Only
files that the branch changed count.

### Labels

`choose-flow/instructions.md` holds the table and the contradictions of the spec's FR-003 and is their one place in the framework. The label is written with
`gh api`: the other `flow:*` labels go, one comes; `design` and `milestone` give `flow:feature`.

## Commands

- `micold-flow show [--flow <name>]`: for a preset with named flows, a heading `flow <name>` for each and below it its actions with the steps for it, numbered as `next` gives them. Conditions on
  labels and paths stay beside the step. Without a named flow: as before. `--json`: the bundle's actions as before, with `flows`.
- `micold-flow copy <step>`: for each step of the project's preset; the entry it proposes has the step's flows.
