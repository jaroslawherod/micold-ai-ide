# Contract: the runner in the worker

`micold-flow`, called by the worker through its shell with the full path that its instructions give. It finds the
frozen flow by `MICOLD_FLOW_DIR` and its journal by `MICOLD_FLOW_JOURNAL`; the daemon sets both, and
`MICOLD_FLOW_REPOS` with the worktrees of the task.

| Call | Answer |
|---|---|
| `next` | One step to do now: its id, kind, how to run it (`run`, "read `<file>` and do it", or the agent's name) and what to call afterwards. Or `action done`, `wait: <report to make>`, or `stop: ask your coordinator` with the reason |
| `run <id>` | Runs a command step with its environment and time limit; prints the end of its output; exit 0, 1, or 2 as FR-003 |
| `begin <id>` / `verdict <id> clean\|changes` | Around a review. `verdict` compares commit and worktree with `begin`; a difference makes the attempt fail |
| `done <id>` | A prompt or skill step is done |
| `failed <id> <reason>` | It is not |
| `flow <name>` | `choose-flow` chose this flow |
| `returned red\|changes\|conflict` | The task came back to Implement: opens the matching action and starts new counts |
| `skip-plan` | The task takes the fast path |
| `report` | What ran, what was skipped or did not apply and why, for the pull request and the reports |

Rules it applies:
- Steps in the order of FR-002; one whose conditions do not match is noted and passed over. A replacing step
  that does not match leaves the action as it was. `paths` are matched against the difference to the merge base
  plus uncommitted files, in each worktree.
- An attempt fails on: exit 1, verdict `changes`, a changed worktree after a review, `failed`. The third for one
  step in one visit gives `stop`. Exit 2, another code or the time limit gives `stop` at once.
- The time limit of a step that is no command counts from the `next` or `begin` that gave it out; a `done` or
  `verdict` after it gives `stop`. The runner cannot end an agent that hangs; the worker's instructions name the limit.
- `open-pr`, and the report after a return, are given only when each step of `check` and `review` that applies
  passed for the commit that is now the head with a clean worktree. Else `next` goes back to `check`, which
  counts as an attempt.
- A step whose files do not have the digest of the manifest is not run: `stop`.
- The journal is written after each call. A missing one starts over at the first action of the column.
