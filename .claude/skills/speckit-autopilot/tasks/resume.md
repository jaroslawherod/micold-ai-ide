# Task: resume a run (orchestrator)

When: the argument is `resume`. **Never** rebuild progress from `gh pr list` or from memory.

Run `scripts/autopilot/resume.sh`. It finds this worktree's ledger (working tree first, where an
unpushed ledger is newest; then `origin/main`) and prints its phase, next step, open escalation,
and GitHub's state for each recorded PR.

| Exit | Meaning | Do |
|---|---|---|
| 0 | `LEDGER …` | Read the flow file of the ledger's `flow`, and resume at the first unfinished step. `HANDOVER` lines: dispatch a unit of that kind to continue from the ledger's `handover`. |
| 0 | `LEDGER-ON-MAIN …` | Run `scripts/autopilot/branch-start.sh`, then `resume.sh` again. |
| 2 | `NONE` | Say there is no run to resume here, and stop. |
| 3 | several ledgers | Ask with one `AskUserQuestion`: each option names a ledger's feature, phase and next step. Recommend the most recently committed one. |
| 4 | `FINAL-PR-PENDING <ledger> <pr\|none>` | The ledger reads `done` but the run's last PR never merged. Wait on and merge `<pr>`, then run the handoff. On `none`, dispatch the flow's last unit (close, or the bugfix's milestone) to open it. |

- **`MERGED-WHILE-AWAY #<n> <sha>`**: the latest PR merged while no wait ran (a daemon restart kills a
  background `wait-merge.sh` and nothing wakes the unit). Do not run `wait-merge.sh` again: record the
  SHA in the ledger and go on to the next step.
- **For every PR the ledger records as open**, run `scripts/autopilot/pr-state.sh <pr>`: it says the
  state and how long the PR has sat in it. `STUCK` runs the action in
  [waiting.md](../rules/waiting.md), *PR states and dwell limits*, before anything else.
- **When GitHub and the ledger disagree, GitHub is right.** Have the next unit fix the ledger. A
  milestone marked merged whose PR is open, or whose changes are missing from `origin/main`, goes
  back to a milestone unit. If a commit on `main` reverted it, escalate (category 6).
- A non-empty `escalation` means the question was never answered: ask it again, then dispatch
  a fresh unit of that kind with the answer.
- **`resume <answer>`** (a supervised run): run `scripts/autopilot/answer.sh <ledger> "<answer>"` (By `user`).
  **`resume --by supervisor <answer>`** (the supervisor resolved it from repo evidence): run
  `scripts/autopilot/answer.sh --by supervisor <ledger> "<answer>"`, so the `decisions` `by` field says `supervisor`.
  Exit 0: dispatch the unit to apply the answer to its source artifact and continue from `next_step`. Exit 2 (a batch answer misses or repeats a question number): send the message it printed,
  end the turn. Exit 3: say `ignored: no open escalation`, change nothing.
- **`resume` alone**, supervised, with a non-empty `escalation`: send its banner again and end
  the turn (the user asked what is pending). `scripts/autopilot/run-status.sh --json` reports a run
  as `asking` with the question.
- **A ledger whose `issue` is `none`** (a run from before every run had one): open one now
  ([issue.md](issue.md)) and pass it to the next unit, which records it.
- **An older ledger:** a `quick` flow is the chore flow; a `bug` flow with a ledger under
  `bugs/` is the bugfix flow; a `phase` like `4-milestones` names the unit by its old number.

Next: [dispatch.md](dispatch.md) or [merge.md](merge.md), as the first unfinished step says.
