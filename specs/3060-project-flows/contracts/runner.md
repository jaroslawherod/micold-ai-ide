# Contract: the runner in the worker

`micold-flow`, called by the worker through its shell with the full path that its instructions give. It finds the
frozen flow by `MICOLD_FLOW_DIR`, the task's facts by `MICOLD_FLOW_CONTEXT` ([bundle.md](bundle.md), *Task
context*) and its journal by `MICOLD_FLOW_JOURNAL`; the daemon sets all three, and `MICOLD_FLOW_REPOS` with label
and path of each worktree. It asks neither GitHub nor the orchestrator. Without a readable context every call
answers `stop`.

| Call | Answer |
|---|---|
| `next` | One step to do now: its id, kind, how to run it (`run`, "read `<file>` and do it", or the agent's name) and what to call afterwards. Or `action done`, `wait: <report to make>`, or `stop: ask your coordinator` with the reason |
| `run <id>` | Runs a command step with its environment and time limit, and stays until it ended; prints the end of its output; exit 0, 1, or 2 as FR-003. See *Long commands* |
| `begin <id>` / `verdict <id> clean\|changes` | Around a review. `verdict` compares commit and worktree with `begin`; a difference makes the attempt fail |
| `done <id>` | A prompt or skill step is done |
| `failed <id> <reason>` | It is not |
| `flow <name>` | `choose-flow` chose this flow |
| `returned red\|changes\|conflict` | The task came back to Implement: opens the matching action and starts new counts |
| `report` | What ran, what was skipped or did not apply and why, for the pull request and the reports |

Rules it applies:
- Steps in the order of FR-002; one whose conditions do not match is noted and passed over. A replacing step
  that does not match leaves the action as it was. `paths` are matched against the difference to the merge base
  plus uncommitted files, in each worktree. `labels` are matched against the context's, in any case; `flow`
  against the name of `flow`.
- With `fast_path` in the context no action of Plan is given.
- An attempt fails on: exit 1, verdict `changes`, a changed worktree after a review, `failed`. The third for one
  step in one visit gives `stop`. Exit 2, another code or the time limit gives `stop` at once.
- The time limit of a step that is no command counts from the `next` or `begin` that gave it out; a `done` or
  `verdict` after it gives `stop`. The runner cannot end an agent that hangs; the worker's instructions name the limit.
- `open-pr`, and the report after a return, are given only when each step of `check` and `review` that applies
  passed for the commit that is now the head with a clean worktree. Else `next` goes back to `check`, which
  counts as an attempt.
- A step whose files do not have the digest of the manifest is not run: `stop`.
- The journal is written after each call. A missing one starts over at the first action of the column.

## Long commands

Claude Code ends a shell call after 2 minutes, or after at most 10 when the call asks for more, and a command it
moved to the background after 10. A command step may take up to 120 minutes. So:

- The daemon sets `BASH_MAX_TIMEOUT_MS` to the largest `minutes` of the bundle's command steps plus one, at least
  10 minutes. It writes it into `env` of the settings file it already gives with `--settings`: a variable of the
  process loses to `.claude/settings.json` of the branch, the settings file wins (research.md R13). The default
  for a call without a limit stays 2 minutes, so a hanging command of the worker's own is still ended.
- `next` prints for a command step the whole call: the command line and the `timeout` to give it, in
  milliseconds, which is `minutes` plus 30 seconds. So the runner's own limit always comes first.
- `run` notes in the journal that the step began, starts the command in a process group of its own, and ends that
  group at the limit, or when it is itself ended. The journal names the group, and the next call ends one that was
  left over.
- When `run` was ended from outside (the call had no `timeout`, or the pod or session went), the journal has a
  beginning and no end. The next call answers `cut off: run it again` with the same call. That counts as an
  attempt when the session is the same, and not after a new launch, which the daemon tells by a new
  `MICOLD_FLOW_LAUNCH`.
