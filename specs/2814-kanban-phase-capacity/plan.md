# Implementation Plan: Workers manage work as a kanban with phase capacity

**Branch**: `claude/project-thread-yfjizu` | **Date**: 2026-12-21 | **Spec**: [spec.md](spec.md)

**Input**: `specs/2814-kanban-phase-capacity/spec.md`, issue #2814. Research: [research.md](research.md). Data:
[data-model.md](data-model.md). Contracts: [contracts/client-api.md](contracts/client-api.md),
[contracts/mcp-tools.md](contracts/mcp-tools.md). Run and verify: [quickstart.md](quickstart.md).

## Summary

The queue of #2778 becomes a board per project. Each task is an item in one phase, each phase has a limit, and the
runtime moves items when an event and the capacity allow it. Three milestones, one large PR each:

1. **M1 Phases, limits and the board**: phases, refusal by name, plan with its issue comment, fast path, project limits.
2. **M2 The CI loop**: parking, returns, bounces, BLOCKED, the exchange of waiting items.
3. **M3 The approval gate**: approve, request changes, reject; the runtime merges exactly the
   approved commits; a project can switch the approval off.

Technical approach: one pure board engine in `micold-core` decides every move (R1). One board service in the
orchestrator runs it inside one transaction that holds a per-tenant lock (R2). Session, GitHub and message effects are
reconciled from the stored state, not fired once, so a crash between a move and its effect heals itself (R3). It reuses
the task queue, the start flow, the PR poller, durable messages, the feed and the coordinator page. No new dependency.

### Decisions this plan builds on

jaro accepted Q1 to Q7 of the spec and approved the design with six changes (A to F) on 2026-12-21 (ledger, D10 to D14; spec,
*Changes at approval*). What each means for the code:

| Decision | Where it is built |
|---|---|
| Q1 per project plus a global cap | `Occupancy` in `board.rs` and the cap row; M1 |
| Q2 the plan is a comment, no approval | `plan_comment.rs`; M1 |
| Q3 the runtime applies moves | the board service; M1 |
| Q4 fast path by label | the label read in `start_task`; M1 |
| Q5 approval by the owner in Micold, on by default, per project | `merge_gate.rs`, `project_registry.require_approval`; M3 |
| Q6 a BLOCKED item keeps its slot | `Occupancy`; M1, M2 |
| Q7 operator defaults, project overrides | `[kanban]` and the settings card; M1 |
| A no item passes a full phase; paused dependents give up their slot | `ready` and `holds_slot` in `board.rs`; M1 |
| B kind tests over the API, web client against a fake backend | R9, R12, *Test strategy*; every milestone |

## Technical Context

**Language/Version**: Rust (stable, via mise): `micold-core` (pure), `micold-daemon` (orchestrator and daemon);
TypeScript with React Native Web in `apps/client`; generated types in `packages/protocol`.

**Primary Dependencies**: existing only: serde, schemars, sqlx (`Any`: SQLite, PostgreSQL), tokio, ureq, tracing; React
Native Paper, zustand, jest, Playwright. None added: the board generator of SC-008 is a seeded loop, not `proptest` (R10).

**Storage**: the orchestrator's SQL store. New migrations in `crates/micold-daemon/migrations/{sqlite,postgres}/`:
`0026_kanban.sql` (M1), `0027_kanban_returns.sql` (M2), `0028_kanban_decisions.sql` (M3). PR #2812 may take a number
first; the next free one is used then. A shipped migration is never edited.

**Testing**: table tests in `micold-core`; store and service tests in `crates/micold-daemon/tests/orchestrator`; jest in
`apps/client/tests`; Playwright against the fake backend in three engines; Rust tests over the client API and the agent
tools on the kind stack (R9); one set of contract scenarios that the orchestrator and the fake backend both pass (R12).

**Target Platform**: orchestrator and daemons in Linux pods; client in Chromium, Firefox and WebKit.

**Project Type**: web application plus Rust services (existing workspace).

**Performance Goals**: a move shows in every window within 5 s (SC-006); a failed check returns its item within 60 s
(SC-003); a finished worker is parked within 60 s (SC-005).

**Constraints**: GitHub reads grow with the number of PRs only; the client has no polling timer (FR-052); no answer
names a daemon; plans are at most 16 KiB (FR-021); no GitHub or daemon call runs inside a board transaction.

**Scale/Scope**: tens of coordinators, at most 200 unfinished tasks each, a handful of repositories per project.

## Constitution Check

*Checked before Phase 0 and again after Phase 1.*

- [x] **I. Test-First**: each milestone starts with its failing kind test and its failing engine tables. *M3 deviates*: the
  red run of its kind test K3 was never observed, its green one only in the CI of PR #2847. Of its service tests, most of
  T044 to T046 were written with or after the code; the fixes of its review were test-first but for two that were not seen
  red (tdd/cycle-log.md). On kind a fake stands
  in for GitHub only; orchestrator, store, link, daemon and CLI process are real. The principle names the web client as part
  of the end-to-end path; by jaro's decision it is tested against a fake backend instead (see *Complexity Tracking*).
- [x] **II. Multi-Session**: state is keyed by task and lives in the orchestrator store. Coordinators share only the
  counts of a project. A parked session keeps its record, conversation and workspace (FR-031).
- [x] **III. Worktree**: an item uses the workspace that `start_flow.rs` makes. A return reuses it. A second start of a
  rejected item gets its own branch and worktree (`attempt`, R8). Nothing touches git outside that flow.
- [x] **IV. Kubernetes, user-owned data**: nothing new runs; tables are in the cluster's SQLite or PostgreSQL. The plan
  comment, merge and close go only to the git host the user configured, with the project's token. The kind stack uses the
  fake GitHub inside the cluster.
- [x] **V. TypeScript + RN, Rust core**: every answer is a Rust type generated to TypeScript; phase, ending, cause and
  refusal are enums; an ended item cannot hold a pending move (`ItemState`, data-model.md).
- [x] **VI. Browsers**: the board specs run in three engines against the fake backend (job `client-e2e`).
- [x] **VII. Documentation**: each milestone updates `docs/user-guide/coordinators.md`, `docs/user-guide/agent-tools.md`
  and `docs/user-guide/web-client.md`; M1 also `docs/user-guide/projects.md` and
  `docs/user-guide/daemon-configuration.md`. No new page, so no `docs/SUMMARY.md` entry.
- [x] **VIII. Reusable UI**: the board column is a new shared component with typed props,
  `apps/client/src/components/BoardColumn.tsx`; dialogs, pills, relative times and settings cards are the shared ones.

Two deviations, the size of the milestones and the end-to-end path without the web client, are in [Complexity
Tracking](#complexity-tracking).

## Project Structure

### Documentation (this feature)

```text
specs/2814-kanban-phase-capacity/
├── spec.md  plan.md  research.md  data-model.md  quickstart.md
├── contracts/{client-api.md,mcp-tools.md}
├── checklists/requirements.md
└── tasks.md            # the tasks unit
```

### Source code (new files marked NEW)

```text
crates/micold-core/src/
├── orchestrator/
│   ├── board.rs        NEW  # Phase, Ending, Item, Limits, Occupancy, ready, start_check, observe, settle
│   ├── kanban.rs       NEW  # KanbanDefaults, KanbanOverride, resolve and range checks (FR-011, FR-012)
│   ├── queue.rs             # order, edges, enqueue rules stay; TaskState and its start_check go to board.rs
│   ├── child_state.rs       # reads the phase (FR-025 of #2778 as changed)
│   └── pr_monitor.rs        # check links and key, reviews, mergeability, merge methods in read_query (R6)
├── daemon_config/{mod.rs,validate.rs}        # `[kanban]` table (M1)
├── client_api/{messages.rs,classify.rs,diff.rs}
└── mcp/{tools.rs,errors.rs}                  # new tools, arguments and refusal rows

crates/micold-daemon/
├── migrations/{sqlite,postgres}/{0026_kanban,0027_kanban_returns,0028_kanban_decisions}.sql  NEW
├── src/orchestrator/
│   ├── board.rs         NEW  # the board service: transaction, moves, reconcile loop
│   ├── board_sessions.rs NEW # park and resume workers (M2)
│   ├── plan_comment.rs  NEW  # the plan's issue comment (M1)
│   ├── merge_gate.rs    NEW  # decisions, merge and close (M3)
│   ├── github_writes.rs NEW  # typed writes over GhRunner: comment (M1); merge, close (M3)
│   ├── db/board.rs      NEW  # board lock, item rows, moves, plans, blocks, decisions
│   ├── github_api.rs         # GhRequest gains a method and a JSON body
│   ├── directory.rs          # stop_session beside restart_session (M2)
│   ├── queue.rs, pr_watch.rs, messages.rs, coordinator_calls.rs, start_flow.rs
│   └── config.rs, ws.rs, feed.rs, authz.rs, db/{queue,projects,pr_monitors,units,messages}.rs
└── tests/orchestrator/{board,board_sessions,merge_gate,ws_board_contract}.rs  NEW; store_migrations.rs, queue.rs, pr_monitors.rs

apps/client/
├── src/components/BoardColumn.tsx                     NEW  # header with n/limit and full mark, list, empty state
├── src/features/coordinators/{BoardPane,BoardItem}.tsx NEW; board.ts NEW (boardOf, marks, cause keys)
├── src/features/coordinators/DecisionDialog.tsx       NEW (M3); QueuePane.tsx removed (M1)
├── src/features/settings/ProjectKanbanGroup.tsx       NEW (M1)
├── src/i18n/{en,pl}.json
├── e2e/{coordinator-board,coordinator-ci-loop,coordinator-approval}.spec.ts  NEW  # fake backend, three engines
├── e2e/helpers.ts                                     # seeds the fake backend from the scenarios
└── e2e/stack/{coordinator-queue,coordinator-journey}.spec.ts   # existing; only moved to the new ids and phases

packages/protocol/
├── tests/vectors/board-scenarios.json                 NEW  # the contract of both backends (R12)
├── tests/mockBoardContract.test.ts                    NEW
└── src/{generated/client-api.ts,types.ts,wire.ts,api.ts,mock/,real/}

crates/micold-e2e/tests/coordinator/board.rs NEW          # K1 to K3 over the client API and the agent tools
crates/micold-e2e/src/fake_github.rs        # labels, comments, merge, close, reviews, mergeability, check links
deploy/helm/micold/{values.yaml,values.schema.json,README.md}   # orchestrator.kanban, rendered as `[kanban]`
.claude/skills/coordinator/SKILL.md; docs/user-guide/*.md
```

**Structure Decision**: the existing split. Decisions are pure in core, I/O is in the orchestrator, the UI is in the
coordinator feature with one new shared component.

## Design

### The engine (`micold-core::orchestrator::board`, R1)

`Board` holds the unended items of the tenant and the resolved limits of each project. Three pure functions:

- `start_check(board, task, selection, target) -> Result<Phase, StartRefusal>`: today's refusals plus
  `NoCapacity { full: Full }`, where `Full` is `Phase { phase, count, limit }` or `GlobalCap { count, limit }`.
- `observe(item, facts, rules, now) -> Observation`: from the facts of an item (plan, open question, reported PRs with
  their checks, reviews and mergeability, unit state, dependency, decision) it derives the wanted move with its cause,
  the BLOCKED causes, and an ending. It reads levels, not edges, so running it twice gives nothing new.
- `settle(board) -> Vec<Change>`: applies wanted moves until none is admissible:
  0. take the slot from every item that FR-019 pauses: green in CI, or in REVIEW/SHIP, with a dependency that is not
     `ready`. Give one back, below the limit, to an item in REVIEW/SHIP whose dependency is ready again, or to a slotless item in CI
     whose dependency is ready, only when CI count < limit (else it stays slotless, shown in CI, counted nowhere);
  1. order the waiting items by FR-008: returns first, then each coordinator's best queue position, the longest waiting
     of these first. A BLOCKED item is passed over unless its move is a return; so is a slotless item whose dependency is not ready;
  2. apply the first one its target admits: below the limit for a forward move, below the bound for a return. Start
     again at 0;
  3. when none is admitted, look for a closed chain of slot holders over the phases of the project and apply all its moves
     at once (FR-009). Start again at 0;
  4. stop when there is no chain. Each round removes at least one wanted move or gives one slot back, so it ends.

`ready(board, item)` is true for a dependency that is DONE or holds a slot in REVIEW/SHIP. Because a paused item holds none,
the rule passes along a chain of dependents, also across projects. Counts come from one type, `Occupancy`, which counts
`holds_slot`, so refusal, admission, the board and the tests cannot disagree.

**Why this cannot lock up** (F1 of the first spec review, without an item that passes a limit). Take any full phase. Its slot
holders either wait for something outside the board (a worker, a check, a decision, an answer) or want to go to another
phase.

- *REVIEW/SHIP*: a holder's dependency is DONE or itself holds a slot there. `after` has no cycles, so at least one holder
  in that chain waits only for a decision, a check or GitHub, or wants to go back.
- *CI*: a green holder has a ready dependency, so it waits only for a slot in REVIEW/SHIP. A dependent that waits for its
  dependency holds nothing.
- *PLAN and IMPLEMENT*: entering CI does not depend on `after`, so a finished holder waits only for a slot in CI.

So a holder that is stuck waits only for a slot in another full phase. Following these waits ends at something pending
outside, or in a circle, which step 3 resolves. SC-008 checks this over generated boards.

### The board service (R2, R3)

`board::advance(tokens)` is the only writer of phases:

1. **Read outside the transaction** only what is not in the store: the directory's snapshot, and a fresh GitHub read
   where a step below asks for one.
2. **One transaction** (`db/board.rs`): take the tenant's board lock (R2), then read the items, units, messages with
   their open questions, PR records, decisions and resolved limits from the store, `observe`, `settle`, write changed
   items with their `board_moves` rows, bump the capacity version when a slot opened, commit. A question stored before
   the lock was taken therefore always holds its item in PLAN (FR-023).
3. **Effects after the commit**, each reconciled from stored state: tell or resume a worker, park one, post a plan
   comment, merge, close PRs, close the unit, store events, wake the feed.

It runs after each report, each poller cycle that changed a record, a settings or selection change, an answer, a unit's
end, at boot, and on the existing 2 s tick of `watch_worker_exits`, which also covers reminders and retries.

**Claims.** `advance` has many triggers, so two runs can overlap and see the same effect due. In one process the effects
of one item run one at a time, under a lock per task. Across processes and crashes each effect that is not safe to
repeat is claimed first, by an update that changes the row only when nobody holds the claim; the run that changed no row
does nothing. A claim is stale after 60 s, and a GitHub request times out after 30 s and is not sent once its claim is
older than 20 s, so a taker-over never meets the first request.

| Effect | Claim | After a stale claim |
|---|---|---|
| plan comment (M1) | `task_plans.posting_at` | search the marker, then post or edit |
| resume or replace a session (M2) | `units.resume_started_at` | count a failure, try again |
| merge one PR (M3) | `task_decisions.merging_at`, `merging_pr` | read the PR, see *The approval gate* |

Parking (`SessionStop`), closing a PR and events with a key are safe to repeat and need no claim.

`start_task` keeps its three steps. The label is read from GitHub first (FR-024). The claim runs in the board
transaction with `start_check`. `start_worktree` follows, and a failed start puts the item back in TODO.

### Plan and fast path (M1)

`record_plan {plan}` stores the text and raises `plan_version`. `plan_comment.rs` posts or edits one comment when
`posted_version < plan_version` and it got the claim `posting_at`. Afterwards it stores the version it sent, not the
latest, so a plan recorded meanwhile is sent by the next run. The body carries a hidden marker with the task's id, so a
post whose answer was lost is found and not repeated (R7). A failure stores its class (`CiReason` words) and the next try:
1, 5, then 15 minutes. The item never waits for it.

### Checks, reviews and "nothing new" (M2, R6)

The poller's one GraphQL read gains, per PR: links and start times of checks, the number and overall state of all
checks, the latest review per reviewer, `mergeable`, `mergeStateStatus`, `isDraft`, and the repository's merge methods.
The number of requests does not change. The overall state decides when a PR has more checks than one page of 100, so a
failure on the second page is never read as green.

**Evidence of returns.** A return adds what caused it to `return_evidence`, kept per PR and per kind: the newest check
time per head, the review ids, the conflicting heads, and the approvals whose merge was refused. An entry of one kind
never replaces another, and all stay until the item ends or goes back to TODO. `observe` returns an item only for
evidence that is not in it, so review r1, then red checks, then green checks do not bring r1 back (FR-018). A refused
merge is evidence per approval, so a conflict that was not resolved returns the item again after a new approval (FR-044).

**A report is judged on fresh facts.** The stored record is up to one poll old. `pr_monitors.facts_at` is the time at
which the last successful read of the PR *started*, and `reported_at` the time the report arrived. A stored result moves
an item on only when `facts_at >= reported_at`; this holds from M1. When an item that has returned reports its PRs
(`report_pr`, `report_done` or `watch_pr`), the service first reads them from GitHub, outside the transaction:

- the read shows a head or a newest check time that the failed evidence does not have, or the cause was not failed
  checks: the report is accepted and this read is stored with it;
- the read shows the failed evidence again: refused `checks_still_failed`, naming the checks and saying to report again
  after a push that GitHub does not show yet;
- GitHub cannot be read: accepted, and the item waits in IMPLEMENT, showing the reason, until the first read that started
  after the report. That read is judged in the same way: with something new the item goes on to CI; with the failed
  evidence again it does not move and counts no bounce, and its worker is resumed with the failing checks.

### Parking and resuming (M2, R4, R5)

`wants_session(item)` is pure: true in PLAN and IMPLEMENT unless the item waits for its next phase or is BLOCKED by the
bounce limit. `board_sessions.rs` compares it with the snapshot:

- **Park**: the session is live and in no turn on two looks. `units.parked_at` is written first, in a board transaction
  that checks again that no session is wanted and no resume is claimed; then the existing `ClientMsg::SessionStop` stops
  the process and keeps session, conversation and worktree. `settle_exited`, `gone_sessions` and the stuck rule of #2812
  skip a parked unit; `apply_room` does not count it. The worker of an item that is over is stopped in the same order:
  an item that is DONE, or that ended in another way and whose unit is closed. A stop that fails takes `parked_at` back,
  so a later look makes it again; one that is done stays noted, and a session a user starts again runs on.
- **Resume**: `parked_at` is set, a session is wanted and the snapshot shows the old process stopped. The machine must
  have room; otherwise the item shows that it waits for the machine. The run that sets `units.resume_started_at` calls
  `restart_session`, which resumes the conversation; every other run leaves it alone, so none stops a session that is
  just starting. A session that starts, or starts again after it died, is not live: the snapshot tells it apart from an
  idle one. Once two looks show the session live, the pending pointer is typed, and when that succeeded one update clears
  `parked_at`, `resume_started_at` and `resume_failures`; a send that fails is made again. Not live after 60 s: `resume_failures` + 1 and the claim is free.
- **Replace**: at `resume_failures` = 3 a new session starts in the same workspace under the same claim. It is created
  without a prompt. The sessions that are in the workspace before it are stored first: one that a crash or a lost answer
  left behind is the agent session that is not among them, and is taken instead of a second one. Then one transaction points `units.session_id` at the new session, moves the unit's
  unacknowledged messages (`to_session`) and the asker of its open questions (`from_session`) from the old session to
  the new one and sets their pointers pending. The unit stays parked until the new session is live and the brief, plan
  and cause were sent as its first prompt. An answer stored at that moment for the old session is moved by the next run, which repeats
  the same update for every unit with a message to a session it no longer has.
- The cause is one durable `event` for the worker, keyed `return:<task>:v<item version>`, so a retry stores it once and
  a replaced worker reads that same event.

BUG-3155: a merged part (FR-039) returns the item with a cause of its own, as the same durable `returned` event; in
IMPLEMENT or PLAN there is no move and only the event. The merged pull requests are kept with the item's evidence, so one
merge does this once, also across a restart. The cause is `part_merged`; a flow-led worker answers it with
`micold-flow returned merged`, which the runner of #3060 gets for this.

A bounce that reaches `max_ci_bounces` stores one question of the item, already escalated, that only a user can answer.
The answer resets the count, clears the mark and is what the worker reads.

BUG-2936: green checks of a report, read since it, do the same in IMPLEMENT, and the item goes on to CI; the question is
dismissed in the same transaction. The question is marked `user_only` in the coordinator's inbox and in the client's
`QuestionRow`; the client shows it on the Chat tab as well as under "Needs you". `report_pr` answers from the board after
the move. Design and files: [bugs/BUG-2936.md](bugs/BUG-2936.md).

BUG-2995 (FR-037): a restart is no return, so nothing above resumes a worker that it cut off in a turn. The daemon stores that
a turn is open and, when the session's next process starts, `interrupted_at`; the next turn clears it. The orchestrator reads
it from the session summary, stores one `worker_interrupted` event for the coordinator, keyed by unit and time, and parks its
pointer in the outbox. `list_queue` answers `worker` from the board, the snapshot of the daemons and the rows of the worker
pods; the briefing of a new coordinator session names the interrupted units. FR-038 uses the same path: `observe`, which reads every
live unit's summary every 5 seconds, also stores `worker_idle` and `worker_waiting`; the exit watch stores `worker_unreachable` and
`worker_back` for shared daemons; and every pointer to a coordinator that is made is typed or parked, without expiry, and parked again when
the coordinator's own restart may have swallowed it. An idle or waiting spell is told by when it began (`state_since` of the summary). Design and files:
[bugs/BUG-2995.md](bugs/BUG-2995.md).

### The approval gate (M3, R7)

- `DecideTask` carries the decision, a note, and the head of each PR the user saw. In the board transaction it is
  refused `heads_changed` for other heads and `already_decided`, naming who decided what, after a first decision.
  `authz::may_approve` (role owner) guards `approve`; the other decisions are for owner and operator (FR-041).
- **One table** (FR-049): setting on or off x GitHub rule present or absent. The rule is read from the fresh read's
  `reviewDecision` and `mergeStateStatus` (below); the setting only decides whether a decision of the owner is also needed. Setting
  off and a rule present: no `auto` claim until the fresh read clears the rule, the item shows what GitHub waits for.
- **Ready for review** (FR-056). The first `approve` decision of an item, in the `DecideTask` transaction, sets
  `task_decisions.ready` entry for each PR whose stored `draft` is 1. `merge_gate.rs` then calls GitHub's ready-for-review
  mutation (`markPullRequestReadyForReview`, GraphQL) once per PR, in the same cycle, outside the transaction, and stores the
  result per PR (done, already ready, failed with reason). A PR already ready is skipped without a call. A failure never
  touches the decision: it is shown on the item and repeated on the next cycle, and the claim needs `draft` = 0. For an `auto`
  decision the mutation runs in the claim step, just before the merge request, only when the rules allow the merge.
  `github_writes.rs` gets `mark_ready` with an audit entry (FR-048).
- **Without approval** (FR-049). `project_registry.require_approval` is on by default and changed by the owner only. While it
  is off, `merge_gate.rs` makes the decision itself: when an item meets the conditions below, the claim transaction reads the
  setting again and inserts a decision of kind `auto` with the heads of the fresh read. From there claim, hold, outcome and
  restart are the same code as for an approval. An `auto` decision without an open claim gives way to a decision of a user,
  and is voided in the transaction that switches the setting on.
- `merge_gate.rs` merges one PR at a time, in repository label order. The conditions are: the approval is valid (or the
  project needs none), the item is not BLOCKED and holds its slot, its dependency is DONE, and a **fresh read** shows
  every unmerged PR green at its approved head. Without checks it waits, unless the project counts that as green, and the
  10 minute event of FR-018 goes to the coordinator (FR-043).
- **Claim.** A board transaction stores the fresh read, checks all conditions again and sets `merging_at` and
  `merging_pr`. Then `PUT .../pulls/{n}/merge` goes out with `sha` set to the approved head, so GitHub itself refuses any
  other commit. The merge method is read before the claim, so a slow GitHub does not use up its 20 s.
- **Hold.** While `merging_at` is set, `observe` gives the item no move, no ending and no void: a failed check, a
  requested change, a closed unit or a removed coordinator that arrives now is stored, and takes effect after the hold.
  So no merge can land on an approval that was voided under it (FR-042).
- **Outcome.** After the request the PR is read again. One board transaction writes the result into the decision's entry
  for that PR (merged with its head, or refused with its class) and clears the claim; the same run then applies what was
  held. Only such a read ends the hold, never time alone: while GitHub cannot be read the item shows that. The next PR
  needs its own claim with all conditions.
- **Restart.** A stale claim is taken over by reading the PR. Merged at the approved head: the result is written.
  Otherwise the claim is cleared, the read is stored and applied, and a merge needs a new claim with all conditions
  before anything is sent again. GitHub merges a PR once, so a repeat cannot merge twice.
- **GitHub's own rules** (FR-044). The fresh read carries `reviewDecision` and `mergeStateStatus`. While GitHub reports a
  missing review or a blocked merge, no request is sent: GitHub lets a token with administrator rights merge past such a
  rule over the API, so a refusal alone is not a safe signal. The item keeps its slot and its approval and shows what GitHub
  waits for. The poller already reads both facts, so the item merges on the first cycle that shows them clear.
- A refused merge is classified from the read after it: conflict or behind returns the item and voids the approval;
  anything else keeps both and shows the reason with `RetryMerge`. It is sent again only on `RetryMerge` or when the facts
  of the PR differ from those stored with the refusal, never on a timer.
- Every move out of REVIEW/SHIP voids the approval in the same transaction; the results already in it stay. A merged PR
  counts as approved when any decision of the item, void or not, holds a merged result for that PR and head. If none does,
  no claim for it is open and the project requires an approval, the item is marked "merged without approval" and the user and
  the coordinator are told once. So when PR 1 merges and PR 2 conflicts, PR 1 stays an approved merge after the return (FR-047).
- No tool or link message reaches `DecideTask` or `require_approval`; the enumeration test of #2778 FR-039 is extended to it.

### Limits (M1)

`[kanban]` in the orchestrator's `daemon.toml` holds the install's defaults (`limits`, `rules`, `global_cap`), rendered
by the chart from `orchestrator.kanban`. A bad value stops the start with its key, as `[limits]` does. A project's
overrides are a JSON column of `project_registry`, changed through `UpdateProject`; a missing field means the default.
The feed row `ProjectBoard` carries the effective values, so a change shows in open windows and `advance` runs at once.

### The board (M1)

BUG-3155: the ending "every pull request merged" reads only those of the current part and holds while the part says that more
follows (`pr_monitor_units`, a new column). The client has no change: it shows the phase it is sent.

`boardOf(snapshot, project)` builds the columns from the `Task` rows of the feed and the `ProjectBoard` row. It is the
only place in the client that counts, by `holds_slot`; items paused for a dependency are a second number in the header. On
a desktop the columns scroll sideways inside the pane; on a phone one column shows at a time behind a phase selector with
counts. A full column has an icon and the word "full" or "over limit". Moving in TODO keeps the up, down and cancel
buttons of `QueuePane`; nothing depends on dragging.

## Milestones

Each is one PR, merged before the next starts. The kind end-to-end test is in the same PR and is written first.

| M | Delivers | Requirements | Kind end-to-end test (client API, agent tools, orchestrator, daemon; no browser) |
|---|---|---|---|
| **M1 Phases, limits and the board** | the contract scenarios and the fake backend; migration 0026 with FR-003 placement; engine with pulls, forward moves, `ready`, slots and global cap; board service; `start_task` refusals by name; `enqueue_task` with `issue`; `record_plan`; plan comment; fast path; `[kanban]`, project settings card; board in place of the queue region; `capacity_free` with phases; DONE on merge or on a succeeded `done` without PRs | FR-001 to FR-008, 010 to 013, 015, 016, 017 (start, REVIEW/SHIP), 018 (green, no checks), 019, 020 to 024, 050 to 055, 062; US1, US2, US5, US6 (1 to 5); SC-002, 006, 010, 011 | **K1**: with PLAN 1 and IMPLEMENT 1 set through the client API, the coordinator starts two items; the second is refused naming PLAN `1/1`. The first worker records a plan: it is a comment in the fake GitHub, the item moves to IMPLEMENT and the feed counts `1/1`. A `fast-path` item is refused for IMPLEMENT while PLAN is free. Raising IMPLEMENT to 2 reaches a second client connection within 5 s as `1/2`, and the start succeeds. The PR goes green and the item reaches REVIEW/SHIP. |
| **M2 The CI loop** | migration 0027; returns, overflow and chain in the engine; PR read additions; parking and resuming; claims, and moving a unit to a replacement session; bounce count and question; all BLOCKED causes; `report_plan_invalid`; `set_task_after` on started items and `RemoveTaskDependency`; REVIEW/SHIP to CI on a new head | FR-009, 014, 017 (started), 018 (rest), 030 to 036; FR-006 return rows; US3, US4 scenarios 13 to 16 but for their merges; SC-001, 003, 005, 008 | **K2**: a worker reports its PR; its process ends in the daemon pod and its worktree stays. The checks fail: the item is in IMPLEMENT with bounce `1/3`, and the inbox of the resumed worker's new process names the failing check. A dependent that turned green meanwhile is paused in CI without a slot. Twice more: the item is BLOCKED, no worker runs, and one question with three summaries is open. The user answers through the client API; the worker reads the answer. |
| **M3 The approval gate** | migration 0028; `DecideTask`, `RetryMerge`; merge, close, merge without approval; `require_approval` with its setting; waiting for GitHub's rules; reject to TODO with a new attempt; review reminder; audit entries; coordinator skill without self-merge | FR-040 to 049, 017 (merge); FR-006 decision rows; US4, US6 scenario 6; SC-004, 007 | **K3**: green items in REVIEW/SHIP. One is approved by the owner and merges: the fake GitHub shows one merge at the approved head, no session starts. One gets requested changes and its worker reads the note. One is rejected and its PR closes. One is approved while its dependency is open, gets a new commit, and goes back to CI unmerged. One is approved while the fake GitHub requires a review: no merge request is sent until the review is there, then one. In a second project with the approval switched off a green item merges by itself. The orchestrator pod is restarted between an approval and its merge: one merge. |

FR-060 is the last column, with the client specs of *Test strategy*; FR-061 is the docs and skill task of each milestone;
SC-009 is checked in every milestone.

**Order.** M1 needs nothing in flight. M2 starts after PR #2812 is merged, because both change what a stopped worker
means. M3 needs the returns of M2.

### What main does between the milestones

| Situation | After M1 | After M2 |
|---|---|---|
| Red checks | the item stays in CI with a "checks failed" mark; its live worker gets `ci_failed` as today and fixes it | returns, with bounce count |
| Planned item waits for IMPLEMENT | its session stays live | parked |
| Worker's session ended | the item ends failed, as today | BLOCKED, keeps its phase |
| New commit in REVIEW/SHIP | the item stays there | goes back to CI |
| Merge | by the coordinator's own means, as today; the item becomes DONE | the same, until M3 |

In M1 every move goes forward and every session stays live, so no two items can wait for each other; the chain of FR-009
is needed only with returns and ships with them. The slot rule of FR-019 is whole in M1, because a REVIEW/SHIP full of
dependents can already keep their dependency out.

### Per-milestone notes

- **M1.** First tasks: the contract scenarios (R12) and failing K1, then the engine tables. The wire types and the fake
  backend come before both the orchestrator and the client code, so those two go on side by side. `TaskRow.state` is
  replaced by `phase` in one PR with its only readers (`QueuePane.tsx`, `child.ts`, the fake backend). Migration tests
  load the v0025 fixtures with a task in every state on both dialects (SC-010).
- **M2.** First tasks: the generated boards of SC-008 against `settle`, before any service code. If they find a lock-up
  that FR-009 and FR-019 do not cover, the spec is wrong and the unit escalates (category 6). The unit checks what
  #2812 merged: at `5452050d` it holds only the pure ladder of `unit_ladder.rs`. If it merges with its wiring
  still open, M2 adds the parked check to that rule and records it in the ledger; until it is merged, M2 does not start.
- **M3.** First tasks: `DecideTask` against a changed head, the restart between approval and merge, and a merge that GitHub's
  rules do not allow yet.

## Requirement coverage

| Requirement | Where | Milestone |
|---|---|---|
| FR-001, 002, 005 | `Phase`, `Ending`, migration 0026, `board_moves` | M1 |
| FR-003 | the `UPDATE` steps of 0026; `store_migrations.rs` | M1 |
| FR-004, 013 | `start_check`, `Full`, the claim in `db/board.rs` | M1 |
| FR-006 | `observe`: forward rows and endings; return rows; decision rows | M1; M2; M3 |
| FR-007 | tools without a phase argument, refusal `wrong_phase` | M1, M2 |
| FR-008 | the order in `settle` | M1 |
| FR-009, 014 | chain and bound in `settle` | M2 |
| FR-010, 015, 019 | `Occupancy`, `ready`, `holds_slot` | M1 |
| FR-011, 012 | `kanban.rs`, `[kanban]`, `ProjectPatch.kanban`, `ProjectKanbanGroup` | M1 |
| FR-016 | `capacity_free_for` over `start_check` | M1 |
| FR-017 | `start_check`; `set_task_after`, `RemoveTaskDependency`; the merge condition | M1; M2; M3 |
| FR-018 | `observe` green, `facts_at` against `reported_at`, the no-checks event; `return_evidence`, the fresh read of a report, `checks_still_failed` | M1; M2 |
| FR-020 | `issue` of `enqueue_task`, `unknown_repository` | M1 |
| FR-021, 022, 023 | `record_plan`, `task_plans`, `plan_comment.rs`, `GetTaskPlan` | M1 |
| FR-024 | the label read before the claim | M1 |
| FR-030, 031, 032 | `wants_session`, `units.parked_at`, `board_sessions.rs` | M2 |
| FR-033 | the event body from `failing_checks` with links | M2 |
| FR-034 | the poller of `pr_watch.rs` | built |
| FR-035 | `bounces`, `failure_log`, the user-only question | M2 |
| FR-036 | `task_blocks`: question, dependency, project; every other cause | M1; M2 |
| FR-038, SC-013 (BUG-2995) | `worker_idle`, `worker_waiting` from `observe`; `state_since`; `deliver_or_park` for every pointer, the outbox without expiry and `board_tick` for a coordinator that is back; the exit watch for shared daemons | M6 |
| FR-037, SC-012 (BUG-2995) | `in_turn`, `interrupted_at` of the stored session, `worker_interrupted` from `observe`, `worker` of `list_queue` | M6 |
| FR-040 to 043 | `DecideTask`, `authz::may_approve`, `task_decisions`, claim, hold and outcome in `merge_gate.rs` | M3 |
| FR-044, 045 | merge refusal classes, GitHub's rules, `RetryMerge`; close and `attempt` | M3 |
| FR-046, 047 | `review_reminded_at`; `merged_without_approval` against the results on the decisions; "Needs you" | M3 |
| FR-048 | `NewAuditEntry` for decisions, merges and the setting | M3 |
| FR-056 | the `ready` field of `heads`, `mark_ready` in `github_writes.rs`, `merge_gate.rs` | M3 |
| FR-049 | `project_registry.require_approval`, decision kind `auto`, `ProjectKanbanGroup` | M3 |
| FR-050, 051, 053 | `BoardPane`, `BoardItem`, `BoardColumn`; marks and actions grow with their milestone | M1 to M3 |
| FR-052, 054, 055 | feed rows, `classify.rs`, i18n keys | M1 to M3 |
| FR-060, 061 | K1 to K3 and the client specs; docs and skill | M1 to M3 |
| FR-062, SC-011 | `board-scenarios.json` and its three readers (R12) | M1 to M3 |
| SC-001, 008 | generated runs over `settle`; with decisions and items sent back to TODO | M2; M3 |
| SC-002, 006, 010 | store tests, K1 with a second client, migration tests | M1 |
| SC-003, 005 | K2 with timestamps | M2 |
| SC-004 | `merge_gate.rs` tests and K3 | M3 |
| SC-007 | a table test: every `BlockCause` and `WaitCause` has a key in `en` and `pl` and shows on `BoardItem` | M1 to M3 |
| SC-009 | the accessibility, `pseudo`, `rtl` and `screenshots` specs with a seeded board | M1 to M3 |
| FR-039, SC-014 (BUG-3155) | rule tables, `worker_pods/merged.rs`, a kind journey of two pull requests in a row | M7 |

## Test strategy

| Layer | Covers | Where |
|---|---|---|
| Core unit | `start_check` (each refusal, count and limit), `observe` (each row of FR-006; review, then red, then green gives no second return; an old `facts_at` gives no move; no move while `merging_at` is set), `settle` (order, bound, slots given up and taken back, chain), generated boards (SC-001, SC-008), limits and ranges, PR read parsing with over 100 checks | `micold-core` |
| Store and service | 0026 to 0028 on both dialects; two starts for the last slot at once on PostgreSQL; restart at every step between move and effect; replayed events; plan comment after a lost answer; two overlapping `advance` runs give one comment, one resume, one merge; push and report before the next poll; a question stored just before the transaction; park and resume with a fake directory; a replaced session reads an unread `returned` event and an unread answer; decide with changed heads, two users at once; an operator's approval refused; the setting off, and switched on between claim and request; a review GitHub requires, with no request sent before it; a check that fails between `merging_at` and the merge request, and after a restart there; two repositories, one merged and one in conflict; viewer `forbidden`; no user-only request in link or tools | `crates/micold-daemon/tests/orchestrator` |
| Contract | every request, answer, refusal, row and change of the board: the scenarios parse and print back unchanged as Rust types; the orchestrator gives these answers; the fake backend gives the same | `crates/micold-core/tests/client_api_vectors.rs`, `crates/micold-daemon/tests/orchestrator/ws_board_contract.rs`, `packages/protocol/tests/mockBoardContract.test.ts` |
| Client unit | `boardOf`, marks, cause keys, no timers, settings card, decision dialog | `apps/client/tests` |
| Client e2e, three engines, fake backend | board, returns, approval, settings, viewer and operator, phone width, keyboard, second window | `apps/client/e2e/coordinator-*.spec.ts`, job `client-e2e` |
| Kind e2e, no browser | K1 to K3 over the client API and the agent tools; `queue.rs` and `prs.rs`, changed to phases in M1 | `crates/micold-e2e/tests/coordinator`, job `kube-e2e` |
| Existing stack specs | `coordinator-queue` and `coordinator-journey` keep their paths with new ids; no spec is added there | `apps/client/e2e/stack` |
| Matrix | axe in both themes, pseudo-locale, right-to-left, screenshots | `apps/client/e2e` |
| Quickstart B | a person's visual pass | [quickstart.md](quickstart.md) |

## Risks

- **PR #2812 changes the meaning of a stopped worker** while M2 needs parking. M2 waits for its merge and reads the
  merged code before its first task.
- **The fake backend can differ from the real one**, and no new test drives the board against the orchestrator through a
  browser. The contract scenarios (R12) hold both to the same frames; the two existing stack specs still pass one real path
  through the queue. What stays uncovered is timing and order of frames beyond the scenarios.
- **The kind suite gets longer.** K1 to K3 run in the `coordinator` suite of the shard `tokens`, which has 25 minutes. When the
  shard passes 20, the suite moves to another existing shard; no shard is added.
- **The race for the last slot is real on PostgreSQL**: `begin_write` serializes writers on SQLite only (R2). A test with
  two connections proves the board lock.
- **A resumed CLI may not take the typed pointer at once.** The cause is durable, and the pointer is typed again until
  the worker acknowledges it.
- **The project's token may lack rights to merge or comment.** The item shows the reason (FR-022, FR-044); the docs name
  the rights a token needs.
- **A project without approval merges what CI lets through.** The setting is off only by the owner's confirmed choice, shown on
  the board, and every condition but the approval still holds.

## Complexity Tracking

| Violation | Why Needed | Simpler Alternative Rejected Because |
|---|---|---|
| Three milestones, each more than one day of work (Task-size gate) | The user asked for few, large PRs, and each milestone is a usable step with its own kind test. Every task in `tasks.md` stays within one day and ends in a commit, and state passes through the ledger, so no session has to carry a milestone | Eight or more small milestones: main would hold phases without a board, or returns without a bounce limit, and each would pay for a kind run |
| Kind end-to-end tests without the web client (Principle I names it as part of the path) | jaro, 2026-12-21: no UI tests in the end-to-end run, because they take long; the UI is tested in parallel against a fake backend | The browser on kind, planned before: a new shard with a browser for each milestone. Without the contract check: the fake could differ from the real API unseen, so FR-062 makes the check part of every milestone |
| A tenant-wide board lock | The global cap and `after` edges cross projects, so a lock per project cannot hold them | A lock per project (the cap could be passed); a serializable transaction with retries (SQLite and PostgreSQL behave differently) |
| `queue_tasks.state` stays, written from the phase and read by nothing | The column is `NOT NULL` and an index uses it; removing it in SQLite rebuilds the table in the same release that changes its meaning | Dropping it in 0026 |

**Bugfix**: 2026-12-24 — BUG-2936 Updated from bugfix patch (*Parking and resuming*).
**Bugfix**: 2026-12-25 — BUG-2995 Updated from bugfix patch (*Parking and resuming*).
**Bugfix**: 2026-12-29 — BUG-3155 Updated from bugfix patch (*Parking and resuming*, *The board*): a pull request link stores
that more follow (FR-039). A merged part is a return to IMPLEMENT with its own cause, or with no move when the item is there
already; what was handed back is kept with the item, so one merge does it once, and no longer counts for the end.
