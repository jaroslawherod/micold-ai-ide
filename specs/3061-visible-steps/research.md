# Research: The owner sees each step

Everything here was read in the code at `b530b3617`.

## R1. Where step results come from

**Decision**: the journal of the flow program (`flow/micold_flow/runner.py`), which the daemon reads from its own volume. The daemon
sends a change by itself.

**Why**: the program is called for each step anyway and knows result, attempt and commit (FR-005). Worker and daemon share the pod
and the volume (`MICOLD_FLOW_JOURNAL`).

**Rejected**:
- *A tool `report_step` that the worker calls*: a step would count as missing because a call was forgotten. FR-005 rules it out.
- *The flow program calls the orchestrator*: it makes no network call and has no credential (#3060, runner.md), and it would fail
  while the link is down.
- *The journal goes up as it is*: `stop.reason` has the end of a command's output, `log` grows without a limit (FR-004).

## R2. `marks` or new `results`

**Decision**: new keys. `marks` stay what they are, the program's own state.

**Why**: a mark is dropped with a new commit (`_drop_other_commits`) and with a new visit (`_visit`), and there is none for a failure. So
"passed for another commit" (FR-006), "did not apply for the older commit" (scenario 10) and the last failure cannot be read from
them.

**Rejected**: *reading `log`*: it has no commit for a failure, one of only the harness repository for a pass, no time, no
uncommitted files, and it leaves out a condition that was found again.

**More than the last result**: for `check` and `review` the last clean result of each of the latest 8 sets of commits is kept too (`found`). A
worker that has moved on locally, or ran the step again beside an uncommitted file, and reports the commit it had pushed and that passed,
must be accepted (FR-006, SC-002). The rule reads `found` alone; the last result only gives the words for what is missing.

## R3. How the orchestrator gets them: push and pull

**Decision**: both. A push for the card, a question at the report.

**Why**: FR-010 needs a result from before the report whichever is first. `CoordinatorCall` and other frames of one link are each handled in
a task of their own (`fleet/link.rs`), so the order on the link is not the order of the work. And a coordinator's `watch_pr` comes over
another daemon's link than the worker's results.

**Rejected**:
- *Push alone, with a wait at the report*: a wait has no right length, and a right report would be refused now and then.
- *The steps as part of the `report_pr` frame*: does not help `watch_pr`, and gives every call a field for three tools.
- *Pull alone, on a timer*: every task of an install would be asked every few seconds for SC-003.
- *A field of `SessionSummary`*: it is sent with each change of a session and has a schema of its own to keep small.

**Order**: `(began, changes)`: when the journal was made, and how often it was written. A journal that was lost begins with a later
`began`, so its results replace the old ones, as the spec asks; a frame that was overtaken has a smaller `changes`.

## R4. Which daemon and start may tell

**Decision**: the daemon on which the task's running unit has its session, and the digest of the stored flow. The digest has
`context.start` in it, so it differs for each start (#3060, bundle.md).

**Rejected**: *a token for each task*: the daemon is authenticated already, and proof against a worker is out of scope.

## R5. One view, made when it is stored

**Decision**: `view(flow, context, report)` is made when a report is stored; the board reads only its short form, the dialog and the rule read
the view.

**Why**: the flow of a task is up to 1 MiB, and every read of the board covers every task. Flow and facts do not change after the
start, so the view changes only with the report.

**Rejected**: *columns on `task_flows`*: SQLite would write the whole row with its bundle for each step. *Deriving in the client*:
the rule and the card could then differ, and the client would need the flow.

## R6. The commit of the pull request

**Decision**: one read of the pull request at the report with the query of the poller (`pr_watch::read_batch`), and no read when no step is
required.

**Why**: the poller's stored head is up to a minute old, and a pull request that was never reported has none. The commit that a worker
names itself could be one it did not push.

**Rejected**: *the head of the branch in the worktree*: it is not always pushed, and FR-006 asks for the pull request's.

Commit and steps are asked for at the same time: neither needs the other, and `report_done` with several pull requests has to end within the
daemon's 20 s. All of one call are read in one request for each token.

**When the worker's daemon is not linked** (only `watch_pr` meets it): the stored steps may be older than the worker's own, so they may accept a report
but never refuse one. *Accept without a row* was rejected: a report before the first push would pass unread. *Refuse by the stored steps* too: it
could name a step that passed (FR-010).

A pull request that somebody merged on GitHub before its report is judged by the same rule, for its last commit; the steps can run for
it. Its refusal does not stand (FR-016), so it holds nothing.

## R7. How a refused report holds the task

**Decision**: a stored refusal for each pull request. While one stands, `observe` does all it does today, and at its end drops the wish for CI
and the endings `Merged` and `DoneWithoutPr`.

**Why**: `observe` moves a task to CI as soon as `reported_at` is set, which another pull request's report does, or did before (FR-007), and ends
it once every accepted pull request is merged. Two results dropped at one place give all that follows: no place in the line and nobody
blocked; the worker keeps its session; the notice at a turn's end comes as for any unfinished task. Today's judgement of a
report after a return (`checks_still_failed`, `conflict_not_resolved`) stays, since it is made before.

**Rejected**:
- *Reading the item as not reported*: `Loaded::report` judges through `observe`, so a report of another pull request would be accepted unjudged,
  and an item whose accepted ones are merged would still end.
- *Clearing `reported_at`*: FR-007 keeps the other reports; the task would not go on by itself when the refused one is closed.
- *A new `BlockCause`*: a blocked task is excused from the notice at a turn's end and tells its coordinator, and each cause is a
  thing that somebody else must do. Here the worker goes on.
- *A new column or wait cause*: the card has the refusal itself.

**The end is read, not told**: each look compares the row with the pull request's state and the start, then deletes it. So no place that
closes, merges, restarts or cancels has to think of it, and a pull request that is opened again later does not bring the refusal back. A newer
accepted pull request is such a fact too, so it does not matter which of the two was reported first. Only its own acceptance deletes a refusal at once.

*Newer accepted* is read from `step_reports` and not from the links: a report links the pull request before today's rule can still refuse it.

## R8. What a refusal leaves of the pull request, and whose it may be

**Decision**: a refusal is stored only for an open pull request whose head branch is the task's, the rule by which #2900 finds a task's pull requests, or
which was accepted for the task before. Only one of these is linked as only monitored too. One that another coordinator watches is not judged: it
gets today's answer.

**Why**: a mistyped number would else hold the task until a stranger's pull request is closed. The read that gives the commit gives the branch and
the state, so it costs nothing to know this before anything is linked.

**Rejected**: *`monitor_only` first, for its answer about the other coordinator*: a stranger's pull request would be watched, its events would go to
this worker, and its own coordinator could not watch it any more. *a way to withdraw a report*: a new tool or argument, which a worker must know of. *The next report of the repository replaces the
refusal*: a wrong repository would still hold the task, and FR-016 names newer pull requests only.

## R9. The settings use the start's code

**Decision**: split `fixed_flow`; both callers get the same files, variables, limits and refusals.

**Rejected**: *a second reading for the settings*: FR-021 asks for the same mistakes. *Keeping the last result*: FR-023 wants the state now,
and a kept one needs an end. *Reading at each change on GitHub*: nobody looks at most of them.

The labels of an issue are not read for the settings, since they belong to a task. The default branch of every repository is, because a
start is refused without it.

## R10. Reasons in two languages

**Decision**: a `code` and a `value` for the reasons that the flow program gives, translated in the client; the text stays beside it for
the agents and as a fallback.

**Rejected**: *English text alone*: the card would be half English in Polish. *Codes alone*: a newer program's reason would be
unreadable in an older client.

## R11. Where the list opens

**Decision**: a line on the card and **Steps** in the card's menu, a small dialog (rules R-CARD-1, R-DIALOG-1).

**Rejected**: *the whole list on the card*: the light flow has twelve steps or more, and a column is 200 px wide at the least. *A link
in the line*: R-CARD-1 puts every action of a card in its one menu. *A fold on the card*: the same, and it moves the cards below it.

## R12. How many pull requests

**Decision**: two (plan.md, *Milestones and pull requests*).

**Rejected**: *one*: the settings share one component with the rest and would hold up the two P1 stories. *Three, with the results
alone first*: they show nothing, and each pull request is a full CI run with images.
