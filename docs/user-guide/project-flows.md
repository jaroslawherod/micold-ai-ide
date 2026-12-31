# Project flows

A worker takes a task from the issue to the pull request in fixed **actions**. Micold has default steps for
them (the *light preset*), so you need nothing here to start. A project can add its own steps, in files in its
**harness** repository (marked under **Settings › Projects**), or choose [the Spec Kit preset](#the-spec-kit-preset).

## The actions

| Board column | Actions, in order |
|---|---|
| To do | `ready`, `choose-flow`, `prepare` |
| Plan | `write-plan`, `review-plan` |
| Implement | `build`, `check`, `review`, `open-pr` |
| Implement, when the task comes back | `on-red`, `on-changes`, `on-conflict` |
| Handoff, after the merge | `hand-off` |

By default `ready` checks that the issue has a goal, a scope and acceptance lines; `write-plan`, `build`,
`review`, `open-pr` and `hand-off` do what their names say; the others do nothing until you say what.

For each action you can add steps **before** or **after** it, **replace** it or **skip** it with a reason.
`write-plan`, `build`, `open-pr`, `on-red`, `on-changes`, `on-conflict` and `hand-off` cannot be skipped.
Under a preset with named flows, `choose-flow` cannot be skipped either.
You cannot add actions or columns.

## The Spec Kit preset

For a project that uses [Spec Kit](https://github.com/github/spec-kit). Its steps depend on the kind of work, the
**flow** of the task. Choose it with a flow file of two lines, `.micold/flow/flow.toml`:

```toml
framework = 1
preset = "spec-kit"
```

### Install Spec Kit

The preset uses Spec Kit's skills and does not bring them. In a checkout of the harness repository, with
[uv](https://docs.astral.sh/uv/) installed, add Spec Kit and its two extensions, then commit the result to the default
branch:

```sh
uv tool install specify-cli --from git+https://github.com/github/spec-kit.git
specify init --here --integration claude
specify extension add bugfix --from https://github.com/Quratulain-bilal/spec-kit-bugfix/archive/refs/tags/v1.1.0.zip
tdd=https://github.com/d0whc3r/spec-kit-tdd/releases
specify extension add tdd --from "$tdd/download/v1.1.2/tdd-1.1.2.zip"
```

A start is refused, and `check` fails, when `.claude/skills` lacks a skill that a step uses:
`speckit-specify`, `speckit-clarify`, `speckit-plan`, `speckit-tasks`, `speckit-analyze`, `speckit-implement`,
`speckit-converge`, `speckit-bugfix-report`, `speckit-bugfix-patch`, `speckit-bugfix-verify`, `speckit-tdd-plan`,
`speckit-tdd-run` and `speckit-tdd-verify`.

### Flows and labels

| Flow | For | Before the pull request |
|---|---|---|
| `bug` | broken behaviour that no specification covers, or whose specification is right | a test that failed first, the fix, a review |
| `bugfix` | broken behaviour that its specification describes wrongly or misses | the specification is patched and reviewed, then as `bug` |
| `design` | a feature that has no merged design | specification, plan and task list with milestones, each read by a fresh reviewer; no product code |
| `milestone` | one milestone of a merged design | its code, tests and ticked tasks, a correctness and a conformance review |
| `chore` | CI, build, tools, tests, documentation: nothing a user sees | the change and its review |
| `plan` | an epic | the plan with its milestones, read by a fresh reviewer; no code, and a pull request only for a plan kept as a file |

The worker chooses the flow in `choose-flow`, by the first of these that decides: what the task's brief names, the
`flow:bug`, `flow:bugfix`, `flow:chore`, `flow:plan` or `flow:feature` label, the type label (`bug`, `enhancement`, `documentation`,
`chore`), the issue's text. A feature is `design` when its task list is not on the default branch, else `milestone`; both
give the issue the label `flow:feature`.
`effort:low` with `bug` means `bug`; `effort:high` with `bug` means `bugfix` when a specification owns the behaviour. A
contradiction, such as two `flow:*` labels, is asked to the coordinator once, before any plan. The issue then has
exactly one `flow:*` label, and the card names the flow.

`show` lists each flow's steps; `show --flow bug` lists one.

### A feature on the board

A feature is several tasks of one issue, one pull request each, one after the other. Also a small one has two: the
design, then one milestone.

1. **The design task** writes the specification, the plan and the task list, with its milestones under `## Milestones`.
   A doubt that the repository settles the worker answers itself, with its evidence; the rest it asks at once, and works
   on what does not depend on the answer. After the merge its hand-off leaves the issue open and tells the coordinator
   each milestone and which one to queue.
2. **A milestone task** builds its milestone only. When its hand-off ends, the coordinator is told the next one and
   queues it, also in a project whose tasks start by themselves. After a hand-off that was given up, the coordinator
   queues "the first milestone in the task list on the default branch that is not merged", and the worker reads which
   that is.
3. **The closing milestone**, the only one left, also looks for unbuilt work, audits the tests and closes the
   specification. Work that does not fit becomes a further milestone, which closes in its place. Its hand-off checks each
   acceptance line of the issue and closes it.

A milestone is merged when its tasks are ticked on the default branch. To see the list as the worker does, run
`micold-flow milestones <issue>`; it prints each milestone as `merged`, `open` or `part`, then `next` and `closing`.

The documents of a step that passed are not reviewed again while they stay the same: the worker records this in an empty
commit of its branch, so it also holds after a new session. Change a document and its review runs again.

### An epic on the board

Label an epic `flow:plan`. Its task writes a plan into the epic's text, between the lines `<!-- plan:start -->` and
`<!-- plan:end -->`: goal, scope, order, risks, decisions and at most 12 milestones, each with a goal, acceptance lines,
tests, a flow, an effort and the earlier milestones it depends on. Everything else in the epic stays as it was. With the
label `plan:file` as well, the plan is `specs/<issue>-<name>/plan.md` and comes by a pull request.

A fresh reviewer reads the plan. A fault is corrected and read again, and the plan is sealed as it was read: a text
changed afterwards is reviewed anew. Then, after the merge for a plan in a file, the task creates one issue for each
milestone, with labels, parent and what blocks it, lists them in the epic with the line `milestones: 0/<total>`, and
leaves the epic open. Nothing is created twice when it runs again. Queue the issues as tasks in their order.

Each task that closes one of those issues counts the closed ones on the epic. The last one checks the epic's acceptance
lines on the default branch: when all hold it closes the epic with a comment that lists the merged pull requests, else
the epic stays open, what is left becomes a further issue of it, and your coordinator is told.

An epic that turns out to be one deliverable gets no plan: its flow is chosen anew.

### Red checks

When a check of the pull request fails, the task comes back and the worker classes the failure before it changes
anything:

| Class | When | What happens |
|---|---|---|
| Code | it follows from the change, or nobody can tell | fixed, never just run again |
| Known flaky | an open issue or the project's record names this test with this failure | the job runs again once, then it is code |
| CI trouble | the log shows that a runner, network or service failed | the job runs again, at most twice; then you are asked |

A code failure that the default branch has too goes to the coordinator. Each repeat is written on the pull request with
its evidence.

To run a job again, the project's GitHub token needs the right **Actions: read and write** on the repository (a
classic token: the `repo` scope), and **Pull requests: read and write** for the comment. Without it the worker asks
its coordinator instead. Only GitHub Actions jobs can be run again.

### What a project usually adds

The preset does not know how your project is built, so `check` does nothing until you name a command:

```toml
[actions.check]
replace = { run = "make test" }
```

An entry can hold for one flow (`flow = "bug"`). You can also give your own verdict on a failed check with a step
`before` of `on-red`, or copy a default step with `copy` to change it, such as `copy open-flow-pr` for your own title rules.

When the task is done, the comment on the issue names the tokens by kind and the review rounds of the task.

## The files

```text
.micold/flow/flow.toml
.micold/flow/steps/<name>/step.toml
.micold/prompts/worker.md          (optional extra instructions for workers)
```

```toml
framework = 1
preset = "light"

[actions.check]
replace = { run = "make test" }

[actions.review]
after = [{ run = "make docs", labels = ["docs"] }]

[actions.review-plan]
skip = "plans are short here"
```

An entry names either `run` (one command line) or `step` (a folder of yours, or a default step such as
`micold-flow:review`). `paths`, `labels` and `flow` are conditions; a step runs when all given ones match.
A `replace` that runs takes the place of every default step of its action, so `copy` lists the others again in `before`
and `after`.

## When a task starts

Each start reads the files from the newest commit of the default branch of the harness repository. A project
without them uses the preset. The task keeps the flow it got; later commits affect later tasks. A start is
refused, and the task stays in **To do**, when the files have a mistake, or when GitHub could not be read
(try again later). The coordinator reads the reason. When only the check of the files does not finish in time,
a task that runs first or starts by itself stays marked and Micold tries it again.

## Required steps

The steps of `check` and `review` must pass for the pull request's commit, or not apply to it. Otherwise the report is
refused and the task stays in **Implement**. Nobody can waive a step for a running task: correct the flow, close the
worker and queue the work again. The results are what the worker reports, not proof; CI and your approval still
decide the merge.

## See the flow

**Settings › Projects** shows each project's **Flow**: the actions and steps the next task runs, or the mistakes in the
files. **Read again** asks GitHub again after you merged a change.

## Check your files

Each release ships `micold-flow.pyz` (Python 3.11 or later). Run it in a checkout of the harness
repository:

```sh
curl -fLO https://github.com/jaroslawherod/micold-ai-ide/releases/download/{{MICOLD_TAG}}/micold-flow.pyz
python3 micold-flow.pyz check        # lists every mistake with file and line
python3 micold-flow.pyz show         # prints the combined flow
python3 micold-flow.pyz copy review  # starts your own copy of a default step
```

`check` exits 0 when clean, 1 on mistakes, 2 when it could not run. The repository also holds a GitHub
Action, `flow/action.yml`, that runs `check` in your CI.

## Mistakes

| The message says | What to do |
|---|---|
| `not valid TOML` or `not valid JSON` | Fix the syntax at that line |
| `states no framework version` or `no preset` | Add `framework = 1` and `preset = "light"` |
| `unknown action`, `key`, `kind` or `placeholder` | Correct the name; the nearest known one is given |
| `an entry names exactly one of step and run` | Give one of the two |
| `states no kind` | Add `kind` to the step |
| `does not exist` | The step, file or skill is not in the repository |
| `the preset "spec-kit" needs the skill` | See [Install Spec Kit](#install-spec-kit) |
| `reaches outside the step's folder` | Copy the file into the folder |
| `cannot be skipped`, `skip needs a reason` | See [the actions](#the-actions) |
| `a review cannot have the editing tool` | Remove the tool; a reviewer changes nothing |
| `the project has not set up the MCP server` | Add it to `.mcp.json` of the harness repository |
| `a worker has no variable` | Set the variable for the project's workers |
| `minutes must be` | A whole number from 1 to 120 (30 for `hand-off`) |
