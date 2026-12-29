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

**More than the last result**: for `check` and `review` the last result of each of the latest 8 sets of commits is kept too. A worker that
has moved on locally, and reports the commit it had pushed and that passed, must be accepted (FR-006, SC-002).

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

A pull request that somebody merged on GitHub before its report is judged by the same rule, for its last commit; the steps can run for
it. Its refusal does not stand (FR-016), so it holds nothing.

## R7. How a refused report holds the task

**Decision**: a stored refusal for each pull request, and `observe` reads an item in Implement with one as not reported.

**Why**: `observe` moves a task to CI as soon as `reported_at` is set, which another pull request's report does, or did before (FR-007).
Reading it as not reported gives at one place all that follows: no wish for CI, so no place in the line and nobody blocked; no wait for
checks on the card; the worker keeps its session, and the notice at a turn's end comes as for any unfinished task.

**Rejected**:
- *Clearing `reported_at`*: FR-007 keeps the other reports; the task would not go on by itself when the refused one is closed.
- *A new `BlockCause`*: a blocked task is excused from the notice at a turn's end and tells its coordinator, and each cause is a
  thing that somebody else must do. Here the worker goes on.
- *A new column or wait cause*: the card has the refusal itself.

**The end is read, not told**: each look compares the row with the pull request's state, the accepted ones and the start, then deletes it.
So no place that closes, merges, restarts or cancels has to think of it, and a pull request that is opened again later does not bring
the refusal back.

## R8. What a refusal leaves of the pull request

**Decision**: `monitor_only` of #2900. It links a new one as only monitored and leaves an accepted link alone, and it refuses one of another
coordinator, which then gives today's `pr_watched_elsewhere`.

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
