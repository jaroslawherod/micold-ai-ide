# Cloud threads

A cloud thread (no `mise` or `gh`, or no `autopilot-*` agent types listed) is the orchestrator itself, with a large fixed context and no unit handover, so its
context is what costs. All other rules hold; these add to them.

- **Sonnet at low effort for mechanical threads.** A milestone, close-out or take-over (`resume`)
  thread is mostly dispatch, hold and merge: it runs on Sonnet at low effort, set at its first
  turn by the brief that starts it, or by the thread's first call (a later switch re-writes the
  whole cache). Close-out is the close unit's thread. Spec, plan, debugging and architecture threads
  stay on the session model. Units and reviewers get the model their flow and task files give, passed
  on every dispatch: planning on `"opus"`, implementation on `"sonnet"`, cloud threads included.
- **One issue per thread.** Never brief several issues ("issues 1120-1123") in one thread.
- **A fresh thread per milestone.** After each merged milestone, write `handover` in the ledger, commit, push,
  ask for a new thread that runs `/speckit-autopilot resume`, and stop.
- **Hand over at 180k** of context: do the same at once, whatever the step (the
  `context-hook.py` cap, applied to the orchestrator; it tells you).
- **Wait with `hold.sh`** ([waiting.md](waiting.md)), in the thread and in its subagents.
- **Pass `model`** on every `general-purpose` fallback ([../tasks/dispatch.md](../tasks/dispatch.md)).
- **Restart small before a long wait.** Before a question that may wait over an hour, a thread above
  ~150k writes its state (ledger `handover`, or a doc for a planning thread), commits and pushes,
  asks the question, and says the answer should start a fresh thread with
  `/speckit-autopilot resume`: each reply after an idle hour re-writes the whole cache
  (see `tasks/ask.md` *Restart small*).
- **Follow-up questions** for a finished thread go to the project chat: a reply after an hour idle
  re-writes the whole cache.
- **Log usage before resolving.** Call `get_session` on yourself and pipe the JSON to
  `scripts/autopilot/usage-log.py` (appends a row to `/mnt/project-files/token-usage/threads.csv`).

## Merge

A cloud session refuses `gh pr view`, `gh pr ready` and `gh pr merge` (no GraphQL), so neither `wait-merge.sh` nor `premerge-check.sh` works there. Do their steps over REST:

1. Mark the PR ready: `gh api -X POST repos/{owner}/{repo}/pulls/<n>/ccr/ready_for_review`.
2. Wait for the latest `ci complete` on the head (`gh api repos/{owner}/{repo}/pulls/<n> -q .head.sha`) to succeed: `gh api 'repos/{owner}/{repo}/commits/<sha>/check-runs?check_name=ci%20complete'`. A newer run still pending or red wins over an older success. Ignore runs started before the PR was marked ready (`ready_for_review` in `gh api --paginate repos/{owner}/{repo}/issues/<n>/timeline`); `draft checks` is never a result.
3. Check that the ledger's verdicts cover that head ([../tasks/merge.md](../tasks/merge.md), *A verdict belongs to one head*; `verdict-guard.sh` cannot run here). Stale or not approved: a fresh review first.
4. Does `main` require a merge queue? `gh api repos/{owner}/{repo}/rules/branches/main -q '.[].type'` lists `merge_queue`.
   - **No:** merge with a GitHub tool: squash, pinned to that head. `gate-hook.sh` denies a merge through `gh api`; no such tool: escalate *blocked*.
   - **Yes:** a direct merge is refused. Enable auto-merge, which queues the PR: the GitHub tool `enable_pr_auto_merge` if listed, else `gh api -X PUT repos/{owner}/{repo}/pulls/<n>/ccr/auto_merge -f merge_method=squash`. This does not pin the head: push nothing afterwards, and once `gh api repos/{owner}/{repo}/pulls/<n> -q .merged` is `true`, check that `.head.sha` is the head you reviewed. Wait with `hold.sh`. A failed `merge_group` run for the PR (`gh api 'repos/{owner}/{repo}/actions/runs?event=merge_group'`, `head_branch` contains `pr-<n>-`) means the queue dropped it: treat it as red CI. Not yet run against a real queue: refused, escalate *blocked*.
5. After the run's last merge set the ledger's `phase` to `done` and run `checkpoint.sh`: `handoff-check.sh --close`, which closes the run's measurement elsewhere ([../tasks/tokens.md](../tasks/tokens.md)), needs `gh pr view`.
