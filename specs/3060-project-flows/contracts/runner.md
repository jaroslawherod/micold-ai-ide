# Contract: the runner in the worker

`bin/micold-flow` of the plugin, called by the worker through its shell with the full path that its instructions give. It finds the
frozen flow by `MICOLD_FLOW_DIR`, the task's facts by `MICOLD_FLOW_CONTEXT` ([bundle.md](bundle.md), *Task
context*) and its journal by `MICOLD_FLOW_JOURNAL`; the daemon sets all three, and `MICOLD_FLOW_REPOS`, a JSON list of `label`
and `path` of each worktree. `MICOLD_FLOW_PROGRAM` is the full path of this program. It asks neither GitHub nor the orchestrator. Without a readable context every call
answers `stop`.

The first line of an answer says what it is: `step <id> (<kind>): <name>`, `cut off: run it again`, `wait: …`, `action done: …`,
`stop: ask your coordinator`, `passed: <id>`, `failed: <id>`, or what was noted. An answer that says `stop` ends with 2, and so does a
call that makes no sense where the flow stands, which changes nothing, ends no command that runs, and says why on standard error. Every other answer
ends with 0, but `run` with 1 when the command did.

| Call | Answer |
|---|---|
| `next` | One step to do now: its id, kind, how to run it (`run`, "read `<file>` and do it", or the agent's name) and what to call afterwards. Or `action done` after `hand-off`, `wait: <report to make>`, or `stop: ask your coordinator` with the reason |
| `run <id>` | Runs a command step with its environment and time limit, and stays until it ended; prints the end of its output; exit 0, 1, or 2 as FR-003. See *Long commands* |
| `begin <id>` / `verdict <id> clean\|changes` | Around a review. `verdict` compares commit and worktree with `begin`; a difference makes the attempt fail |
| `done <id>` | A prompt or skill step is done |
| `failed <id> <reason>` | It is not |
| `flow <name>` | `choose-flow` chose this flow. Accepted while a step of `choose-flow` is in hand or was the last one, and in a journal that knows of no choice, because it was lost after it |
| `returned red\|changes\|conflict` | The task came back to Implement: opens the matching action and starts new counts |
| `returned merged` | A pull request of the task merged and more follow (#2814 FR-039): a new visit of Implement, from wherever the flow stands there; a flow that is planning goes on planning |
| `at todo\|plan\|implement\|done` | The task stands in this column: opens its first action and starts new counts. Where the flow is there already, nothing; but `at done` gives the step in hand its time again, also after a stop because it was late, and keeps what passed: the runtime asks for a hand-off a second time |
| `answered` | The coordinator answered a `stop`: the step is given again and its count starts anew |
| `report` | What ran, what was skipped or did not apply and why, for the pull request and the reports |

The runner cannot see the board, so the worker says when a column begins that does not follow by itself:

- After the last step of Plan, `next` answers `wait: hand in the plan`, until `at implement`. With `review-plan` the plan is
  handed in after its review. A plan that turned out wrong goes back with `at plan`.
- After `open-pr`, and after a return, it answers `wait: report the pull request` until `returned` or `at done`. The answer names the
  commit that passed in each worktree, and that each branch is pushed first: the runner does not see what `origin` has.
- `hand-off` begins with `at done`, or at once in a flow that has only this action.
- A step of `ready` that says no is no attempt, whatever its kind (`failed`, a command's exit 1, the verdict `changes`): the answer is
  `wait: report that the task is not ready`.

Rules it applies:
- Steps in the order of FR-002; one whose conditions do not match is noted and passed over. A replacing step
  that does not match leaves the action as it was. `paths` are matched against the difference to the merge base
  plus uncommitted files, in each worktree. In Done the merge base and the head are those from before the merge, which the journal
  keeps: afterwards the default branch holds the branch, and Git tells no difference. `labels` are matched against the context's, in any case; `flow`
  against the name of `flow`.
- With `fast_path` in the context no action of Plan is given, until the worker says `at plan`: what it does on the fast path does not
  hold, the board has the task in Plan, and it takes a plan as any other task does. That lasts until the flow leaves Plan.
- An attempt fails on: exit 1, verdict `changes`, a changed worktree after a review, `failed`. The third for one
  step in one visit gives `stop`, for a command with the end of its output. Exit 2, another code or the time limit gives `stop` at once.
- The time limit of a step that is no command counts from the `next` or `begin` that gave it out; a `done` or
  `verdict` after it gives `stop`, and so does a `failed`. It starts again with a new launch. The runner cannot end an agent that hangs; the worker's instructions name the limit.
- `open-pr`, and the report after a return, are given only when each step of `check` and `review` that applies
  passed for the commit that is now the head with a clean worktree, in each worktree. Else `next` goes back to `check` and gives
  each step again that did not pass for this commit. That counts as an attempt of each, unless a failure or a stop in `check` or
  `review` came before: then the new commit is its correction, and the failure was counted.
- A step whose files do not have the digest of the manifest is not run: `stop`.
- `paths` are patterns from the root of a worktree: `*` and `?` stop at `/`, `**` does not, `[…]` is one of these characters.
- The journal is written after each call. A missing one starts over at the first action; `next` says so, and the
  worker names the column with `at` when the task is past To do, and the chosen flow with `flow`.

## Long commands

Claude Code ends a shell call after 2 minutes, or after at most 10 when the call asks for more, and a command it
moved to the background after 10. A command step may take up to 120 minutes. So:

- The daemon sets `BASH_MAX_TIMEOUT_MS` to the largest `minutes` of the bundle's command steps plus one, at least
  10 minutes. It writes it into `env` of the settings file it already gives with `--settings`: a variable of the
  process loses to `.claude/settings.json` of the branch, the settings file wins (research.md R13). It is written for
  every flow, so the branch cannot lower it; a higher limit of the project does not hold for these workers either. The default
  for a call without a limit stays 2 minutes, so a hanging command of the worker's own is still ended.
- `next` prints for a command step the whole call: the command line and the `timeout` to give it, in
  milliseconds, which is `minutes` plus 30 seconds. So the runner's own limit always comes first.
- `run` notes in the journal that the step began, starts the command in a process group of its own, and ends that
  group at the limit, when it is itself ended, or when the command left something running. The journal holds the run's number, which the
  command has as `MICOLD_FLOW_RUN`; by it the next call finds and ends what was left over (`/proc`). `run` itself ends each process of
  the command's group, also one without that variable.
- The command has the worker's environment with the variables of flow-files.md, without `MICOLD_FLOW_DIR`, `…_CONTEXT`,
  `…_JOURNAL` and `…_LAUNCH`.
- When `run` was ended from outside (the call had no `timeout`, or the pod or session went), the journal has a
  beginning and no end. `next` answers `cut off: run it again` with the same call, and `run` of the step runs it. That counts as an
  attempt when the session is the same, and not after a new launch, which the daemon tells by a new
  `MICOLD_FLOW_LAUNCH`.

## Journal

Format 1, a JSON object. A reader of a later version goes on from it (bundle.md, *Formats*).

| Key | Meaning |
|---|---|
| `format` | 1 |
| `column`, `returned` | the column the flow stands in; the action of a return, or null |
| `flow` | the name `choose-flow` chose, `default` before |
| `current` | the step given out: `id`, `launch`, `since` (seconds of the clock), `begun` (null, or the hash of commit and worktree at `begin`), `cut`; or null |
| `running` | the command that began: `id`, `launch`, `run`; or null |
| `marks` | by step: `result` (`passed` or `passed over`); in `check` and `review` also `heads` (commit by label) and `clean` |
| `attempts` | by step: the attempts that failed in this visit |
| `corrected` | whether a step of `check` or `review` failed or stopped since the last one that passed |
| `branches` | by label: `base` and `head`, the merge base and the head as they were in Implement; absent before |
| `planning` | whether `at plan` was called and the flow is in Plan since; absent in a journal from before |
| `stop` | `id` and `reason` of the stop that waits for `answered`, or null |
| `visit`, `log` | the number of the visit, and what `report` tells: `visit`, `action`, `id`, `name`, `kind`, `result`, `reason`, `commit` |
| `began`, `changes`, `planned`, `results` | for the runtime: [#3061's steps.md](../../3061-visible-steps/contracts/steps.md), *Journal* |
