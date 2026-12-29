# Task: hand off, the last message (orchestrator)

When: the run's last PR has merged (the close PR, the bugfix's fix PR, or the bug or chore PR).

In a session that is a Micold task's worker, this is the task's HANDOFF phase (#3159): these steps run
there, and they end with `report_done` and its `handoff` answers, filled from the fields of step 5.

1. `scripts/autopilot/handoff-check.sh <ledger> --close [--done <done.yml>]` (the ledger is Markdown or
   YAML; `--done` is the unit's `done` message, whose `prs` and `sha` fields it reads instead of
   matching text: each PR must read `MERGED` and each sha be on `origin/main`). It checks the tree is clean, every commit is on
   `origin/main` (by patch, since a squash-merge makes new SHAs), every PR reads `MERGED`, and the
   ledger's `tasks` are all `done` with each gate run (result) or excluded (reason). If it prints
   `NOT DONE`, report exactly what remains, and stop here. After `OK` it prints the run's `Tokens:` and
   `Wall:` lines, and with `--close` it first records the last phase of an uncommitted ledger (without it the check changes
   nothing). Put the lines in the `tokens` and `wall` fields of the `done` or `plan-done` message: with
   `--done` it refuses a `done` without them.
2. Post the tokens. Every flow: post the `Tokens:` line of the units' `DONE` messages (their sum
   for a multi-unit run) as an issue comment, so a run whose ledger is not committed (bug, chore,
   plan) keeps its numbers: `gh issue comment <issue> --body "Tokens: …"`. Feature and bugfix runs
   also post the full report on the last PR, without reading it:

   ```bash
   mise run autopilot-tokens > "$SCRATCHPAD/tokens.md" && gh pr comment <last-pr> --body-file "$SCRATCHPAD/tokens.md"
   ```
   Without `gh` or `mise` (a cloud thread): build the report from the harness's usage totals for
   the thread (input, cache read, cache write and output tokens, and cost if shown), one line per
   unit description, and put it in the final message (and in an issue comment when you have a GitHub tool).
   Sums across runs: `scripts/autopilot/token-report.sh`.
3. Close the issue: [issue.md](issue.md), *Done*. **A plan run skips this**: the epic stays open
   (`issue.sh plan` already set `plan: done`); the last milestone task's unit closes it.
   `handoff-check.sh` of a plan ledger passes only with the epic open and a task for every milestone
   (no PR or SHA in `issue` mode), and the unit's `done` is the `plan-done` message
   (`--done <file>`).
4. Remove the run's own worktree once `scripts/autopilot/safe-to-remove.sh` says `SAFE` and the
   worktree-removal rule of #2480 allows it ([../rules/ownership.md](../rules/ownership.md)); until
   that lands the message below asks the user to.
5. Fill the `handoff` template (`scripts/autopilot/schema.sh new handoff`, [formats](../schemas/formats.md)):
   `delivered` (one `pr`, `sha`, `what` per PR), `decisions_user`, `decisions_agent`, `followups`,
   `ledger`, `tasks_done` and `gates_ok` true only when the checks above passed; validate it. Then
   send this from those fields, with a `PushNotification`; it states every task in the ledger is
   done and every gate was run or excluded with a reason:

A plan run sends the `plan-done` message instead of the block below, and its worktree is removed once `safe-to-remove.sh`
says `SAFE`.

```
✅ WORK COMPLETE — #<issue> <feature or task> (<flow>)
Delivered (all merged to main):
  M1 #<pr> — <deliverable>        (bugfix: BUG-<issue> #<pr> — <what now works>)
  M2 #<pr> — <deliverable>        (bug, chore: #<pr> — <what changed>)
Decisions: <n> made by you, <m> resolved by me from repo evidence — see <ledger path>
Follow-ups not done: <none | list>
Tasks: all done; gates: all run or excluded with a reason.
This worktree has no uncommitted work, no unpushed commits and no open PRs.
👉 You can remove this worktree in micold IDE now — that also cleans up its branch.
```
