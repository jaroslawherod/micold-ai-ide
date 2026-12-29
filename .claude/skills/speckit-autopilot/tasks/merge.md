# Task: wait for CI and merge (orchestrator)

When: a unit returned `DONE` with a PR. Every PR merges on green before the next unit starts, and
the orchestrator never asks the user whether to merge. A parent session never merges: the unit
owns the merge. Only red, pending or conflicting PRs and the `wait-merge.sh` checks stop a
merge; never bypass or force. A draft does not: `wait-merge.sh` marks it ready first ([pr.md](pr.md), *Draft, then ready*), so arm it only when the PR may merge. **CI is the gate**: a push needs no local gate record. Branches take `main` by `git merge origin/main` and fast-forward pushes, never a rebase or force push.

**Before arming the wait**, run the loop of [premerge.md](premerge.md). Then run `scripts/autopilot/wait-merge.sh <n>` detached (it runs as long as CI does), wait on its last line:

```bash
mkdir -p .autopilot/logs; log=.autopilot/logs/pr-<n>.log   # wait-merge.sh logs beside it
# The wrapper writes its own pid: `setsid` may fork, so `$!` is not the process to watch.
setsid nohup \
  bash -c 'echo $$ >"$0.pid"; scripts/autopilot/wait-merge.sh <n>; echo "WAIT_EXIT=$?"' "$log" \
  >"$log" 2>&1 &
# then, with run_in_background (stops too if the script was killed without a result):
until grep -q '^WAIT_EXIT=' "$log" || ! kill -0 "$(cat "$log.pid")" 2>/dev/null; do scripts/autopilot/unit-state.sh beat; sleep 30; done
tail -6 "$log"
```

A daemon restart kills this wait and wakes nobody: on any wake, `gh pr view <n> --json state` before waiting again (`resume.sh` prints `MERGED-WHILE-AWAY`). It keeps `.autopilot/watcher-<n>.json` (pid, beat) and logs under `.autopilot/logs/` ([formats](../schemas/formats.md)).
It waits for `ci complete`, runs the verdict guard and squash-merges pinned to the head (where `main` requires a merge queue it prints `QUEUED` and waits for the queue's merge); never merge
by hand (`gate-hook.sh` denies it; the one exception is a cloud thread, [../rules/cloud.md](../rules/cloud.md), *Merge*), `--delete-branch` or `--admin`. Tooling-only diffs: [ci.md](ci.md). A docs-only chore (no tests, only the completeness check): [docs-only.md](docs-only.md). The e2e jobs run on a PR only on demand: [e2e.md](e2e.md), before merging a change they cover.

## A verdict belongs to one head

A review verdict counts for the commit it covered. Every round is recorded with
`scripts/autopilot/record-verdict.sh <ledger> <review> <round> <scope> <snapshot> <head> <verdict> [--files <f1,f2>]`
(`--files`: [review-rounds.md](review-rounds.md), *After it returns*):
`scope` is a PR number, a milestone ID or `design`, `head` is `git rev-parse HEAD` with the review's
fixes committed (before the ledger commit), `verdict` starts with `CLEAN`, `MINOR-ONLY`, `CHANGES`
or `pending`. A `reviews` row has the fields `review`, `round`, `scope`, `head`, `snapshot`, `verdict`.

Before merging, `scripts/autopilot/verdict-guard.sh <n>` (run by `wait-merge.sh`) reads the PR's
head fresh and finds the ledger of its head branch. It allows the merge only when the latest round of
every review whose scope names the PR is `CLEAN` or `MINOR-ONLY` for that head, or for a head that
differs only in ledger files (`specs/*/autopilot*.yml`, bugs and quick ledgers). A PR whose branch
no ledger names is not guarded (`UNGUARDED`). Anything else is refused: a head changed since the
review, no row, `CHANGES` or `pending`, an unreadable PR head or ledger. `gh` failing is a refusal.

### Carrying a verdict over a replay or a merge of main

A conflict-free `git merge origin/main`, like a replay (rebase, amended message; units no longer make
them), leaves the PR's work unchanged, so an **approved** verdict carries from `H` to the new head `P`
when, ledger files excluded, the net diff `merge-base(X,base)..X` of both is the same (patch-id, paths,
modes, binary blobs), or `P` equals the conflict-free `git merge-tree` of `H` and the base it holds.
Anything else (a conflict resolution or another edit of the work: re-review its fix diff) does not
carry; `CHANGES` and `pending` never do. The guard comments `verdict carried <H> -> <P>` once per pair
and prints `CARRIED <n> <H> <P>`; `H` stays the ledger's original SHA, so chains do not drift.

| Last line | Do |
|---|---|
| `MERGED <n> <sha>` | Run `AUTOPILOT_CONTEXT_CAP=80000 scripts/autopilot/context.py`; on `OVER`, tell the user in one line that `/clear` then `/speckit-autopilot resume` would restart you small, and carry on. Dispatch the next unit with the PR and SHA; it records them in the ledger. Never edit the ledger yourself between units: `branch-start.sh` refuses a dirty tree. The unit owns the task to the end: merge its own PR, confirm `gh issue view <n> --json state` is `CLOSED` (else `gh issue close <n> --comment` naming the PR and SHA; a milestone PR of an epic leaves the epic open), `scripts/autopilot/issue.sh done` where it applies, then under a parent session send the `done` message with the PR and SHA ([handoff.md](handoff.md)), then remove its own worktree with `delete_worktree` (`stop_sessions: true`) when the tree is clean, else leave it and say so in the `done` message ([../rules/supervised.md](../rules/supervised.md)). |
| `SKIPPED-CI <n> <head> <checks>` | Printed above `MERGED`: record the skipped checks in the ledger and the epic checklist. |
| `RED <n> <run> <log>` | In this flow's code: continue the unit that opened the PR ([dispatch.md](dispatch.md), *Continuing a unit*) with the log path and `tasks/red-ci.md` to read, at most 3 attempts. Outside it: [ci.md](ci.md). |
| `CHECKLESS <n> <reason>` | [ci.md](ci.md), *A PR with no checks*, then run the script again. |
| `VERDICT-REFUSED <n> reviewed <H\|none> current <P> re-review: <why>` | Do not merge. The head moved after the check, or the check was skipped: continue the unit that opened the PR ([dispatch.md](dispatch.md), *Continuing a unit*) with [premerge.md](premerge.md), then run the script again. |
| `MERGE-FAILED <n> <message>` | [ci.md](ci.md), *Merge problems*, then run the script again. `removed from the merge queue`: read the failed `merge_group` run and treat it as `RED`. |
| `DRAFT <n> <message>` | `gh pr ready` refused: mark the PR ready another way (a GitHub tool, or the PR page), then run the script again; no way to: escalate *blocked*. A cloud thread does not rerun it: [../rules/cloud.md](../rules/cloud.md), *Merge*. |
| `CLOSED <n>` | Someone closed the PR. Escalate (category 1); never reopen it unasked. |
| `TIMEOUT <n> <what>` or no result line | Check `gh auth status` and the PR by hand, then run the script again. A timeout means 6 h passed: CI is stuck or queued, so say so in one line and re-arm once; do not re-arm a third time without asking. |
