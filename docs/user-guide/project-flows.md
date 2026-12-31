# Project flows

A worker takes a task from the issue to the pull request in fixed **actions**. Micold has default steps for
them (the *light preset*), so you need nothing here to start. A project can add its own steps, in files in its
**harness** repository (marked under **Settings › Projects**).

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
You cannot add actions or columns.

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
| `reaches outside the step's folder` | Copy the file into the folder |
| `cannot be skipped`, `skip needs a reason` | See [the actions](#the-actions) |
| `a review cannot have the editing tool` | Remove the tool; a reviewer changes nothing |
| `the project has not set up the MCP server` | Add it to `.mcp.json` of the harness repository |
| `a worker has no variable` | Set the variable for the project's workers |
| `minutes must be` | A whole number from 1 to 120 (30 for `hand-off`) |
