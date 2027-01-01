# Feature Specification: Workers manage work as a kanban with phase capacity

**Feature Branch**: `claude/project-thread-yfjizu`

**Created**: 2026-12-21

**Status**: Closed 2026-12-23 — shipped in PRs #2818 (design), #2821 (M1), #2832 (M2), #2847 (M3), #2858 (M4) and the close PR. tdd-verify says `FAIL` for a surviving mutant, whose test exists now, and for tests that were not written first (tdd/verification.md). Approved by jaro on 2026-12-21 with six changes (A to F), all applied here; see [Changes at approval](#changes-at-approval)

**Input**: issue #2814, verbatim in [Input](#input-issue-2814-verbatim) at the end.

**Builds on**: #2286 (coordinator epic, `specs/2286-coordinator/plan.md`) and #2778
(`specs/2778-coordinator-web/spec.md`: task queue, PR monitors, coordinator page), both on main.
**Depends on**: PR #2812 (worker recovery, M9 and M10), in flight; see [Dependencies](#dependencies).

## Terms

- **Item**: one unit of work on the board: a queue task, plus its worker and workspace once started,
  plus its pull requests once opened (one per repository of the project).
- **Phase**: the column an item is in: TODO, PLAN, IMPLEMENT, CI, REVIEW/SHIP, or the end, DONE.
- **Limit**: the most items a phase holds (work in progress, WIP).
- **Runtime**: the orchestrator. **Coordinator**: the session that owns the queue. **Worker**: the
  session that does one item.
- **Return**: a backward move, to IMPLEMENT or PLAN. **Pull**: a start from TODO.
- **Bounce**: a return from CI or REVIEW/SHIP to IMPLEMENT because checks failed.
- **Slot**: one place in a phase. An item in a phase holds one of its slots, except as FR-019 says. `n` in `n/limit` counts
  the slots held.
- **Paused**: the item is ready to go on and waits, for a free slot or for its `after` dependency. Its worker is parked and it
  goes on by itself. An item paused for a slot keeps the slot it has; one paused for its dependency gives it up (FR-019).
- **Bound**: the count up to which a phase admits returns: for IMPLEMENT the limit plus
  `return_overflow`, for every other phase its limit.
- **Parked**: the worker's session is stopped by the runtime because its item needs none now. The
  workspace, the conversation and the item stay. Parked is neither `stopped` nor `failed`.

## Decisions on the issue's open questions

jaro accepted Q1 to Q7 on 2026-12-21 and approved the design the same day. Q5 carries his later note on approval. These are
decisions, not assumptions.

**The issue's four open questions, answered:**

| # | Question in the issue | Answer | Why | Requirements |
|---|---|---|---|---|
| Q1 | Are limits per project or global? | **Per project, plus one global cap.** A project's limits count the items of all coordinators in it. The global cap bounds the items in PLAN and IMPLEMENT over all projects (default 8) and stops new pulls only. | Review and CI pressure belong to a project; tokens and memory are shared by the install. Counting per coordinator would let two coordinators double a project's limit. | FR-010 to FR-015 |
| Q2 | Must the PLAN output be a reviewable artifact on the issue? | **Yes: one comment on the item's GitHub issue**, also shown on the board. It needs no approval: the item advances once the plan is recorded and no question is open. | The user can read and object early at no cost to flow. A second approval gate would double the reviewer's queue. | FR-020 to FR-023 |
| Q3 | Who moves items? | **Workers report events; the coordinator side applies the transitions.** Moves that follow from an event and the limits are applied by the runtime on the coordinator's behalf. The coordinator session decides what is pulled from TODO and handles blocked items. | A worker cannot see the limits. A mechanical move should cost no tokens and still happen while the coordinator is busy. It keeps the #2778 decision that only `start_task` starts a task. | FR-004 to FR-007 |
| Q4 | Is there a fast path TODO to IMPLEMENT for small tasks? | **Yes, by label.** An item whose GitHub issue has the fast-path label (default `fast-path`, configurable) skips PLAN. It still needs a free IMPLEMENT slot. | A label is visible, set by people or triage before work starts, and leaves no judgement to the worker that profits from it. | FR-024 |

**Three more, where the issue conflicts with what is built:**

| # | Question | Answer | Why | Requirements |
|---|---|---|---|---|
| Q5 | May an item merge without an approval of its own? Today the coordinator skill lets a worker merge its own green PR. | **Not by default: one explicit approval per item, given in Micold by an owner. A project can switch that off;** then the item follows GitHub's rules (FR-049): it waits for a review GitHub requires, and merges once its checks are green when GitHub requires none. A second person's approval, where a project needs one, is a rule of GitHub (required reviews); Micold waits for it and shows it. The owner's first approval also makes the item's draft PRs ready for review (FR-056). | The issue says nothing merges without explicit human approval, so that is the default. A GitHub approval cannot replace the owner's, because GitHub does not let a PR's author approve it and workers open PRs with the user's token. | FR-040 to FR-049, FR-056 |
| Q6 | Does a BLOCKED item keep its slot? The coordinator skill says blocked units hold none. | **Yes, it counts** in its phase. | BLOCKED is a flag, so the item stays in its column; freeing the slot would let blocked work pile up unseen. The cost: two blocked items stop IMPLEMENT until answered. *Amended by #2904:* except when its worker has been dead for 15 minutes (2904 FR-001). | FR-036 |
| Q7 | Where is the configuration? The issue sketches `coordinator.toml`. | **Install-wide defaults in the operator's configuration (the issue's `[kanban]` table), overridden per project in the project settings.** Not in `coordinator.toml`. | `coordinator.toml` is written by the runtime in one coordinator's state area and never read back, and limits belong to a project that several coordinators share. | FR-011, FR-012 |

### Changes at approval

| | Change by jaro | Where |
|---|---|---|
| A | No item passes a full phase because others depend on it. Items without a free slot are paused and wait. Only the issue's own `return_overflow` goes over a limit. | FR-019 (new text), FR-009, FR-010, FR-013 to FR-017; US4 scenarios 13, 15 and 16 |
| B | The kind end-to-end tests drive the backend API, without a browser. The web client is tested beside them against a fake backend, and a contract check keeps the two the same. | FR-060, FR-062 |
| C | A project decides whether a merge needs an explicit approval (default: it does). The owner approves in Micold; GitHub enforces a second person. | Q5, FR-040, FR-043, FR-044, FR-047, FR-049; US4 scenarios 17 to 20 |
| D | The four open questions of the issue are answered in one place. | the table above |
| E | The owner's first approval in Micold moves the item's draft PRs from draft to ready for review (jaro, 2026-12-21 20:29). | FR-056; US4 scenario 21 |
| F | When the approval setting is off, the item follows GitHub's rules: it waits for a review GitHub requires, and merges once CI is green when GitHub requires none (jaro, 2026-12-21 20:30). | FR-040, FR-043, FR-044, FR-047, FR-049; US4 scenarios 17, 18, 22 |

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Phases with limits decide what may start (Priority: P1)

A coordinator pulls work into phases that each hold a limited number of items. When a phase is full the
runtime refuses the start and says which phase is full, so expensive work never piles up.

**Why this priority**: limiting the expensive phase is the point of the feature; everything else moves
items between the phases this story creates.

**Independent Test**: with limits PLAN 1 and IMPLEMENT 1 and three tasks, start two; the second is
refused naming PLAN and `1/1`. Record the first's plan; it moves to IMPLEMENT and the second can start.

**Acceptance Scenarios**:

1. **Given** a project with default limits and 3 items in PLAN, **When** the coordinator starts a fourth,
   **Then** the start is refused `no_capacity` naming PLAN and `3/3`, and the item stays in TODO.
2. **Given** a full PLAN and a startable item in TODO, **When** an item leaves PLAN, **Then** the
   coordinator gets one `capacity_free` event naming the project, the phase and the items it can start,
   and the runtime starts nothing by itself.
3. **Given** an item in PLAN, **When** its worker records a plan, no question is open and IMPLEMENT has room,
   **Then** the item moves to IMPLEMENT and the same worker is told to go on.
4. **Given** an item in PLAN with a recorded plan and IMPLEMENT full, **Then** it is paused: it stays in PLAN, keeps
   its slot and shows that it waits for IMPLEMENT; **When** a slot frees, **Then** it moves without a call by
   the coordinator.
5. **Given** two coordinators with items in one project, **Then** the project's limits count the items of
   both, and two starts for the last slot give one start and one refusal.
6. **Given** a global cap of 8 reached over several projects, **When** a coordinator starts an item in a
   project with free slots, **Then** it is refused `no_capacity` naming the global cap and `8/8`.
7. **Given** item B is `after` item A, **When** A is in IMPLEMENT, **Then** a start of B is refused
   `task_waiting` naming A; **When** A reaches CI, **Then** B can be started.
8. **Given** an orchestrator restart, **Then** every item is in the phase it was in and no item is started
   or counted twice.

---

### User Story 2 - See the board (Priority: P1)

The user opens a coordinator and sees a board for each of its projects: a column per phase with `n/limit`,
the items in it, what each waits for, and which are blocked.

**Why this priority**: the shared view of flow is the other half of the problem; without it a refused start
is a mystery to the user.

**Independent Test**: seed items in every phase and one blocked item; check each column's count and limit,
the item's marks, and that a move in one window shows in a second one.

**Acceptance Scenarios**:

1. **Given** 2 items in IMPLEMENT with limit 2, **Then** that column shows `2/2` and is marked full in a way
   that does not rely on colour alone; TODO shows its count without a limit.
2. **Given** an item moves, **Then** every open window shows it in the new column within 5 seconds without
   a reload.
3. **Given** a project used by two coordinators, **Then** the board lists the items of both, and an item of
   the other coordinator names that coordinator.
4. **Given** the TODO column, **When** the user reorders or cancels an item, **Then** it works as in the
   queue today and the coordinator reads the new order.
5. **Given** a viewer, **Then** the board is readable and no action is offered.
6. **Given** a phone-wide window, a keyboard only, or a right-to-left locale, **Then** every column, item and
   action is reachable and readable.
7. **Given** no items, **Then** an empty state says that the coordinator has queued nothing in this project.
8. (BUG-2995) **Given** a started item whose worker's pod or daemon restarts in the middle of a turn, **When** its session is
   back, **Then** the coordinator reads in `list_queue` that the worker is interrupted and gets one message that names the
   item and says to send it on; once it does, the mark is gone. A worker that was in no turn, and had no agent run running, is neither marked nor told as interrupted.
9. (BUG-2995) **Given** an idle coordinator with a worker on an open item, **When** that worker fails, is stopped, stops at a
   prompt, ends its turn with the item unfinished and no question open, cannot be reached, is back or is lost, **Then** the
   coordinator is woken by one message that names the item, says what happened and what to do, without a person's input or another
   message. A worker that is parked or on hold, or whose item waits for checks, a review, an approval or room,
   is not told as idle.

---

### User Story 3 - A failing check brings the item back (Priority: P1)

When a pull request is opened the item goes to CI and its worker is parked. If the checks fail, the item
returns to IMPLEMENT with a summary of the failure and its worker goes on. After three such returns the item
is blocked and the user is asked.

**Why this priority**: a red CI has no path back today, and it is the most frequent backward move.

**Independent Test**: with a fake GitHub, report a PR, turn its checks red three times; check the phase, the
summary the worker reads, the bounce count, and that the third return blocks the item and escalates.

**Acceptance Scenarios**:

1. **Given** an item in IMPLEMENT and room in CI, **When** its worker reports the PR, **Then** the item moves to
   CI, the worker is parked once its current turn ends, and the item's workspace stays.
2. **Given** an item in CI, **When** its checks fail, **Then** it returns to IMPLEMENT, its worker goes on in the
   same workspace and conversation and reads one message with the PR, the head commit and the names of the
   failing checks with links, and the board shows bounce `1/3`.
3. **Given** IMPLEMENT at `2/2`, **When** an item returns, **Then** it is admitted and the column shows `3/2`; a
   second return waits in its column marked as returning, and a new pull or a planned item is not admitted
   until the count is below the limit.
4. **Given** an item that bounced twice, **When** its checks fail again, **Then** it returns to IMPLEMENT marked
   BLOCKED, its worker is not resumed, and the user gets one question with the three failure summaries.
5. **Given** the user answers that question with "go on", **Then** the mark clears, the bounce count starts at 0
   and the worker goes on with the answer.
6. **Given** the worker pushes a fix and reports the PR again, **Then** the item goes to CI and the checks of the
   new commit move it, never the failed result that caused the return.
   (BUG-2936) This also holds for an item BLOCKED at the bounce limit: once the checks of the reported commit are
   green, read since the report, the mark and the open question go and the item moves to CI without the user's answer.
   While they are not green it stays, and the answer to the report says that it did not move and why.
7. **Given** an item in IMPLEMENT whose plan proves wrong, **When** its worker reports that, **Then** the item
   returns to PLAN with the reason and needs a new plan.
8. **Given** CI lowered to 3 while it holds 5 items that all wait to return, and IMPLEMENT at `3/2` with 3 items that
   all wait for CI, **Then** items change places one for one, the counts stay 5 and 3, and no item waits for ever.
9. **Given** an item that returned for failed checks, **When** its worker reports the PR again with no new commit and no
   new check run, **Then** the report is refused, naming the failed checks, and the item stays in IMPLEMENT.

---

### User Story 4 - Nothing merges without the owner's approval unless the project says so (Priority: P1)

An item whose checks are green waits in REVIEW/SHIP. The owner approves it, or a user asks for changes or rejects it, on the
board. Only an approval leads to a merge, and only of the commits the owner saw, unless the project is set to merge
without one; then GitHub's rules decide. The first approval also makes draft PRs ready for review.

**Why this priority**: it is the safety gate of the whole flow and what lets the user trust the other columns
to run unattended.

**Independent Test**: with a fake GitHub, bring four items to REVIEW/SHIP; approve one, ask changes on one,
reject one, push a commit to the approved fourth before its merge; check the outcome of each and that
exactly one merge was requested.

**Acceptance Scenarios**:

1. **Given** an item in CI with green checks and room in REVIEW/SHIP, **Then** it moves there, has no live
   session, and shows its PRs and how long it waits.
2. **Given** REVIEW/SHIP full, **When** checks turn green, **Then** the item is paused in CI, marked as waiting
   for review, and moves when a slot frees.
3. **Given** an item in REVIEW/SHIP, **When** the owner approves it, **Then** the runtime merges the approved
   commits, the item is DONE and its unit is closed, with no session started.
4. **Given** the user asks for changes with a note, or a GitHub reviewer requests changes, **Then** the item
   returns to IMPLEMENT and its worker reads the note or the review.
5. **Given** the user rejects an item with a note, **Then** the user chooses: close it (the PR is closed
   unmerged, the item ends as rejected) or send it back to TODO (the PR is closed unmerged, the item keeps the
   note and can be started again).
6. **Given** a commit is pushed after the approval and before the merge, **Then** the approval is void, nothing
   merges, and the item goes back to CI and must be approved again.
7. **Given** the merge meets a conflict, **Then** the item returns to IMPLEMENT with that reason and the approval
   is void.
8. **Given** an item that waits in REVIEW/SHIP longer than the configured time (default 24 hours), **Then**
   the user sees it under "Needs you" and the coordinator gets one event, once per stay in the phase.
9. **Given** any agent session, **Then** it has no tool to approve an item.
10. **Given** an item in REVIEW/SHIP, approved or not, **When** a check of its unchanged head commit fails, **Then** the
    item returns to IMPLEMENT with the failure summary, the approval is void and nothing merges.
11. **Given** an approved item whose checks run again, **Then** it stays in REVIEW/SHIP showing that it waits for checks,
    and merges only when they are green.
12. **Given** requested changes that need no commit, **When** the worker reports the PR again with the same green head
    commit, **Then** the item goes through CI to REVIEW/SHIP on the existing checks and needs a new approval.
13. **Given** REVIEW/SHIP and CI with limit 1, and item B `after` item A, **When** A returned from CI to IMPLEMENT and B turns
    green in CI, **Then** B does not enter REVIEW/SHIP: it is paused for A and gives up its slot, and CI shows `0/1` and one
    paused item. A enters CI, then REVIEW/SHIP; **When** A is approved and merged, **Then** B enters REVIEW/SHIP. No column
    ever shows more than `1/1`.
14. **Given** a started item B `after` item A, **When** A is rejected and closed, **Then** B is marked BLOCKED with that
    cause; **When** the coordinator or the user removes the dependency, **Then** the mark clears and B goes on.
15. **Given** REVIEW/SHIP with limit 2 holding A and approved item B, which is `after` A, **When** A returns to IMPLEMENT,
    **Then** B stays in the column, paused for A, keeps its approval and gives up its slot; other items may take both slots.
    **When** A is DONE and a slot is free, **Then** B takes it and merges.
16. **Given** B and C, both started, B `after` A and C `after` B, **When** A leaves REVIEW/SHIP backwards, **Then** B and C are
    both paused, although B is still in REVIEW/SHIP.
17. **Given** a project that does not require an approval, **When** an item in REVIEW/SHIP is green and its dependency is DONE,
    **Then** the runtime merges it without a decision, once, and the board and the audit log say that it was merged under the
    project's setting.
18. **Given** a repository whose GitHub rules require a review by a second person, **When** the owner has approved the item in
    Micold, **Then** nothing merges, the item keeps its approval and its slot and shows that GitHub waits for a review; **When**
    that review is given on GitHub, **Then** the runtime merges without a further action in Micold. The same holds when the
    project requires no approval in Micold.
19. **Given** an operator, **Then** they can ask for changes, reject and try a merge again, but approving an item and
    switching the approval off or on are refused; a viewer is refused all of them.
20. **Given** an item merged on GitHub past Micold, **Then** it is marked "merged without approval" when the project requires
    one, and is DONE without a mark when it does not. (BUG-3155) Not while the part says that more follows (FR-039).
21. **Given** an item in REVIEW/SHIP whose PRs are drafts, **When** the owner gives the first approval in Micold, **Then** the
    approval is recorded and the runtime marks each draft PR ready for review through GitHub; a PR that is already ready is
    left alone; **When** GitHub refuses or cannot be reached, **Then** the approval stays recorded, the item shows the failure
    and the runtime tries again on the next cycle, and no merge is sent for a PR that is still a draft.
22. **Given** a project whose approval setting is off, **Then** the item follows GitHub's rules: **When** GitHub requires an
    approval (required reviews or branch protection) and it is missing, **Then** the item waits in REVIEW/SHIP and shows what
    GitHub waits for; **When** GitHub requires none and CI is green, **Then** the runtime merges it. A PR that is still a
    draft is marked ready for review first (FR-056).

---

### User Story 5 - The plan is readable on the issue, and small tasks skip it (Priority: P2)

The plan a worker writes in PLAN is posted on the item's GitHub issue, so the user can read it and object
before code is written. An issue labelled for the fast path goes straight to IMPLEMENT.

**Why this priority**: it makes PLAN useful to the reviewer and keeps small work cheap, but the limits, the
return path and the gate work without it.

**Independent Test**: start an item with an issue and record a plan; the issue has one comment with it. Record a
second version; the same comment changes. Start a labelled item with PLAN full; it starts in IMPLEMENT.

**Acceptance Scenarios**:

1. **Given** an item with a GitHub issue, **When** its worker records a plan, **Then** the plan is shown on the
   board and posted as one comment on the issue; a later version updates that comment.
2. **Given** an item without an issue, **Then** the plan is shown on the board only and the item advances.
3. **Given** the comment cannot be posted, **Then** the item advances, shows that the plan is not on the issue
   and why, and the runtime tries again.
4. **Given** an issue with the fast-path label, PLAN full and room in IMPLEMENT, **When** the item is started,
   **Then** it starts in IMPLEMENT and shows that it skipped PLAN.
5. **Given** the same issue and IMPLEMENT full, **Then** the start is refused naming IMPLEMENT, and the item is
   not put in PLAN instead.

---

### User Story 6 - Set the limits of a project (Priority: P2)

The user changes a project's limits and rules in the project settings; projects without their own use the
install's defaults.

**Why this priority**: the defaults suffice to start; tuning comes with use.

**Independent Test**: raise IMPLEMENT from 2 to 3 for one project; its board shows `n/3` and a waiting item
advances, while another project still shows `n/2`.

**Acceptance Scenarios**:

1. **Given** no configuration, **Then** the limits are PLAN 3, IMPLEMENT 2, CI 6 and REVIEW/SHIP 10, with 3
   bounces and a return overflow of 1.
2. **Given** the user raises a limit, **Then** the board shows it, waiting items advance and the coordinator is
   told of the free slot, without a restart.
3. **Given** the user lowers a limit below the current count, **Then** no item is moved or stopped, the
   column shows for example `3/2`, and no pull or forward move is admitted until the count is below the limit. Only the
   exchange of FR-009 and a return within the bound (FR-014) are.
4. **Given** a value that is not a whole number in range, **Then** it is refused with a message naming the
   field and nothing changes.
5. **Given** a coordinator or worker session, **Then** it can read the limits and cannot change them.
6. **Given** a new project, **Then** "require approval before merge" is on. **When** the owner switches it off, **Then** the
   settings say how many items now in REVIEW/SHIP this would merge, and ask to confirm.

---

### Edge Cases

**Empty and failure**

- (BUG-3155) A task delivered in two pull requests, the first reported with `more_follows`: its merge brings the item back to
  IMPLEMENT, and the merge of the second, reported without it, ends it (FR-039).
- A worker finishes without a pull request (research): a `done` with outcome `succeeded` and no linked PR moves
  the item from PLAN or IMPLEMENT to DONE. There is nothing to merge, so no approval is asked.
- A worker reports `done` with outcome `failed`, its unit ends `failed` or `stopped`, or recovery (#2812) gives up on
  it: the item keeps its phase and is marked BLOCKED with that cause, and the coordinator is told. The mark clears when
  the worker runs again; the item ends failed only when the coordinator closes its unit.
- An item waits in IMPLEMENT because CI is full and its checks fail meanwhile: its worker is resumed with the failure.
  The item did not leave IMPLEMENT, so this is not a bounce.
- A PR with no checks: the item stays in CI, shows "no checks", and after 10 minutes the coordinator gets
  one event. A project can set that no checks count as green, for repositories without CI.
- GitHub cannot be read: the item stays in its phase with the reason; the bounce count does not change.
- The merge is refused for another reason (permission, draft): the item stays in REVIEW/SHIP, keeps its approval and
  shows the reason; the user can try again. For a rule of GitHub (a required review) it goes on by itself (FR-044).
- A returning item finds IMPLEMENT open but no memory for a session: it is in IMPLEMENT, shows that it waits for
  a machine slot, and its worker goes on when one frees.
- The workspace of a returning item is gone (its daemon was lost): the item is marked BLOCKED with that
  cause. Nothing is started elsewhere (restart on another daemon is M19).

**Concurrency (Principle II)**

- Two items finish at once and one slot is free: one moves, the other waits.
- Moves that wait only for each other (an item ready for CI while CI is full of items returning to a full
  IMPLEMENT) are applied together, so the board never locks up (FR-009).
- Two users decide on one item at once: the first decision wins and the second user sees who decided what.
- The user approves in the moment a commit arrives: an approval names the commits that were shown, and one
  for other commits is refused.
- The orchestrator restarts between an approval and the merge: the merge happens once.
- A person merges the PR on GitHub, past the board: the item becomes DONE and, when the project requires an approval, is
  marked "merged without approval" and the user is told. Micold does not prevent this (see Out of scope). (BUG-3155) With
  more pull requests to follow it goes back to IMPLEMENT instead of DONE (FR-039).
- A person closes the PR on GitHub: the item is marked BLOCKED with that cause; a replacement PR for the
  repository clears it.
- A dependency returns from CI to IMPLEMENT: a dependent already started goes on; one still in TODO waits
  again. If the dependency ends failed, cancelled or rejected, every dependent is marked BLOCKED, in TODO as today and
  also when started, and the coordinator is told (FR-017).
- An approved item whose `after` dependency is not DONE: the approval is kept and the merge waits. The dependency is
  never held up by items that wait for it, because they hold no slot once their work is done (FR-019), also when it was
  sent back to TODO.
- A paused item's checks fail or a reviewer asks for changes: it returns like any other item and takes a slot in IMPLEMENT.
- The approval requirement is switched on while items wait: whatever is not yet merged needs an approval. A merge
  request that is already on its way to GitHub is not called back.
- A project counts "no checks" as green and requires no approval: its items merge with neither. The settings say so
  before either is saved.

**Several repositories**

- An item is green when the latest PR of every repository that has one is green; one red PR returns the item.
- One approval covers the head commits of all its PRs. If one merges and the next meets a conflict, the item
  returns to IMPLEMENT for the unmerged ones and shows which are merged.

**Coordinator and project life cycle**

- The coordinator is stopped: event-driven moves go on, no item leaves TODO.
- The coordinator is removed: items in TODO are cancelled and started items end by the #2778 rule (last rows of FR-006),
  approved ones too; their open PRs stay open. The count drops for other coordinators in the project.
- A project leaves the selection: its items in TODO are blocked as today; started items go on.

**Browsers (Principle VI)**: the board works the same in Chromium, Firefox and WebKit, at phone width, by
keyboard and with a screen reader; no action depends on dragging.

## Requirements *(mandatory)*

### Functional Requirements

**Phases and moves**

- **FR-001**: Every task of a coordinator's queue MUST be an item in exactly one phase of its project's board:
  TODO, PLAN, IMPLEMENT, CI or REVIEW/SHIP, or ended as DONE, failed, cancelled or rejected. BLOCKED is a mark on
  an item, never a phase.
- **FR-002**: Phases, marks, bounce counts, plans, approvals and the time an item entered its phase MUST survive an
  orchestrator restart, on both supported databases.
- **FR-003**: Existing tasks MUST be placed on upgrade: a queued or blocked task in TODO, a running one whose unit
  has an unmerged open PR in CI, any other running one in IMPLEMENT, a finished one as it ended. The upgrade stops no
  session and evicts no item, also when a phase is then over its limit; parking applies to an item from its next move.
- **FR-004**: An item MUST leave TODO only by the coordinator's `start_task`. The runtime never pulls from TODO.
- **FR-005**: The runtime MUST apply every other move when its event and the target's capacity allow it, without
  waiting for the coordinator's session, and MUST record for each move the item, the two phases, the cause and the
  time. The coordinator reads the phase of its items in `list_queue`.
- **FR-006**: The moves MUST be exactly these:

  | From | To | Event |
  |---|---|---|
  | TODO | PLAN | `start_task` |
  | TODO | IMPLEMENT | `start_task` on a fast-path item (FR-024) |
  | PLAN | IMPLEMENT | plan recorded and no open question |
  | IMPLEMENT | CI | the worker reports its PRs (`report_pr` or a `done` that lists them), or the coordinator names the PR for the item (`watch_pr`) |
  | CI | REVIEW/SHIP | the latest PR of every repository is green |
  | CI | IMPLEMENT | checks failed (a bounce), changes requested, or a merge conflict |
  | REVIEW/SHIP | IMPLEMENT | checks failed on the same head commit (a bounce), changes requested, or a merge conflict |
  | REVIEW/SHIP | CI | a new head commit on a PR of the item |
  | REVIEW/SHIP | TODO | rejected with "back to TODO" |
  | REVIEW/SHIP | rejected | rejected with "close" |
  | TODO | cancelled | the user or the coordinator cancels it, or the coordinator is removed |
  | IMPLEMENT | PLAN | the worker or the coordinator reports the plan as invalid, with a reason |
  | REVIEW/SHIP | DONE | merged by the runtime: approved, or in a project that requires no approval (FR-049), and the part does not say that more follows (FR-039) |
  | CI, REVIEW/SHIP | IMPLEMENT | the PRs of a part are merged and the part says that more follows (FR-039) |
  | PLAN, IMPLEMENT | DONE | `done` with outcome `succeeded` and no linked PR |
  | any started phase | DONE | every PR of the current part, which has one, was merged on GitHub and the part does not say that more follows (FR-039) |
  | any started phase | DONE | `done` with outcome `succeeded` and every PR of the item merged, also with none reported since the last part (FR-039) |
  | any started phase | failed | the coordinator closes the unit while a PR is unmerged, or without a succeeded `done` |
  | any started phase | DONE or failed | the coordinator is removed: DONE when the latest `done` has outcome `succeeded` and still counts (FR-039), also with an open PR; otherwise failed |

- **FR-007**: A worker MUST be able to report only events about its own item (plan, invalid plan, PRs, done,
  question) and MUST NOT name a phase to move to. A report that does not fit the item's phase, such as a PR while in
  PLAN, is refused with a code that names the phase and what to do first.
- **FR-008**: When several items wait for one slot, returning items MUST go first; then items already in the phase that gave
  up their slot (FR-019); then the item with the best
  queue position of each coordinator, the longest waiting of these first. A BLOCKED item is passed over, and so is an item
  that gave up its slot while its dependency is not ready.
- **FR-009**: When waiting moves of items that hold slots form a closed chain, each entering the phase that the next one
  leaves and the last entering the phase that the first leaves, the runtime MUST apply them together, so that items never
  wait for each other for ever. Every phase then keeps its count, so the chain is applied also when a phase is over its
  bound (a lowered limit, the upgrade) and never raises one further.

- **FR-039** (BUG-3155): A worker MUST be able to say with `report_pr` (`more_follows`) that more pull requests of its task
  follow the one it reports. A task whose worker never says so behaves as before.
  - **The flag** says whether more follows the current part. It is kept with the task's pull requests, also across a
    restart, and the latest word of the part decides: `more_follows` given, true or false, says so; the first report of a
    pull request with it left out says that nothing follows, also when another one of the part had the flag; a repeated
    report with it left out says nothing. `watch_pr`, and naming a pull request in `done`, say nothing. A `done` with
    outcome `succeeded` says that nothing follows: it withdraws the flag, for the pull requests it names too. A later report
    with the flag sets it again, and that earlier `done` then no longer counts for this task's end. A `done` with outcome
    `failed` withdraws nothing.
  - **A part** is the pull requests of the task that no earlier part held. It is over when the latest of every repository
    in it is merged, as in FR-006 (an older one still open holds it as before). When the part then says that more follows,
    the task does not end. This happens once for each merged pull request, also across restarts.
  - **An earlier part's pull request** reported again with `report_pr`, or watched again with a coordinator's `watch_pr`,
    changes nothing: no phase, no report, no flag. The `next` of `report_pr` says that it was merged and that the next
    one is the one to report.
  - **The task goes on.** An item in CI or REVIEW/SHIP returns to IMPLEMENT: a return of FR-014, so it waits, marked as
    returning, when IMPLEMENT is full; no bounce. An item in IMPLEMENT or PLAN stays where it is. Its report is cleared, so it
    goes to CI again only when a pull request is reported.
  - **Its worker** is told by one durable message that names the merged pull requests and says that the task goes on: bring the
    workspace up to the base branch and open the next pull request. It is resumed as in FR-032, with a new pod when it gave
    its one up. The coordinator is told of the merge as of any other; a runtime merge's decision counts as carried out, not void.
  - **A worker led by a flow** (#3060): the message's cause is `part_merged`, and the worker tells its flow with
    `micold-flow returned merged`. That starts a new visit of Implement, with its checks, reviews and pull request, from
    wherever the flow stands in Implement, a return or its report included; a flow that is planning goes on planning.
  - **The end.** The task is DONE when the pull requests of a later part are merged and the part does not say that more follows, or when
    its worker reports `done` with outcome `succeeded` and every pull request of it is merged (also with none reported since
    the last part). A `done` while a later one is open leaves the end to its merge. Until then it is not DONE: a task `after`
    it follows FR-019 as for any unfinished one, and no list reports its unit ready to close.
  - **Merge and approval.** A part merged outside the runtime goes on in the same way; in a project that requires approval it
    is marked and told as in FR-047. An approval covers only the commits it was given for, so each part needs its own; with
    approval off each part merges by FR-049.
  - **Hold** (#2956): a held task whose part merged stays on hold and does not end; nobody is told and no worker starts until it
    is resumed; then it goes to IMPLEMENT and its worker reads the message.
  - **Worker gone**: a failed or stopped worker leaves the item going on, marked BLOCKED as in FR-036. A coordinator that closes
    the unit without a `done` that still counts ends it failed, and a coordinator's removal ends it as in the last row of
    FR-006, which reads only a `done` that still counts: after a `done` and then a flagged report, the item ends failed.

**Limits**

- **FR-010**: Each project MUST have a limit for PLAN, IMPLEMENT, CI and REVIEW/SHIP that counts every item in that
  phase, of every coordinator, including waiting and BLOCKED ones, except those paused for their dependency (FR-019). TODO
  has no limit beyond the queue's size. *Amended by #2904:* an item that gave up its slot because its worker is dead is not
  counted either (2904 FR-004).
- **FR-011**: The defaults MUST be PLAN 3, IMPLEMENT 2, CI 6, REVIEW/SHIP 10, `max_ci_bounces` 3 and
  `return_overflow` 1, as in the issue; the global cap 8, the review reminder 24 hours, the fast-path label
  `fast-path`, and "no checks count as green" off. An operator can change the defaults of the install.
- **FR-012**: The user (owner or operator) MUST be able to override each value but the global cap per project in the
  project settings, and to return to the default. Limits are whole numbers from 1 to 100, the overflow from 0 to 10,
  the bounces from 1 to 20 and the reminder from 1 to 720 hours. A change takes effect without a restart. Agent
  sessions can read the values and cannot change them.
- **FR-013**: `start_task` MUST refuse an item whose target phase is at or over its limit with `no_capacity`, naming
  the phase, the count and the limit, and leave it in TODO. A refusal by the global cap names the cap; one by
  the machine capacity of today says so and names no phase. No refusal names a daemon. There is no exception.
- **FR-014**: A return MUST be admitted while the target's count is below its bound; otherwise the item waits in its
  phase, paused and marked as returning. Only IMPLEMENT has an overflow; a return to PLAN or CI has none. Pulls and forward
  moves are admitted only below the limit. The one exception is the exchange of FR-009, which leaves every count as it is.
  *Amended by #2904:* no return is admitted for an item that gave up its slot while its worker is dead (2904 FR-005).
- **FR-015**: The global cap MUST bound the items in PLAN and IMPLEMENT over all projects for new pulls only; it never
  stops a return or a planned item.
- **FR-016**: When a slot opens for a pull, the runtime MUST send `capacity_free` as today (once per transition, only
  to a running coordinator that can start something), naming for each startable item its project and target phase.
- **FR-017**: An item with `after` MUST NOT be started before that item is in CI, REVIEW/SHIP or DONE, and MUST NOT
  enter REVIEW/SHIP before that item is ready (FR-019) or be merged before it is DONE. When that item ends without DONE,
  the dependent is BLOCKED in whatever phase it is. The coordinator (`set_task_after`) MUST be able to clear or change the
  edge of a started item, with the checks of
  #2778 FR-061, and the user (owner or operator) to remove the edge of a BLOCKED one on the board.
- **FR-018**: An item in CI MUST count as green when the latest PR of every repository that has one reports all its checks
  as passed for its head commit, and as failed when any reports a failed check. No checks at all counts as green only when
  the project's setting says so; otherwise the coordinator gets one event after 10 minutes. The check result or review
  that caused a return MUST NOT cause another. Everything else counts once the worker reports the PRs again: after
  requested changes, a conflict or a new plan, existing green checks of the current head commits move the item on. After
  failed checks, a report without a new commit or a newer check run is refused, naming the failed checks.
- **FR-019**: A dependency is *ready* when it is DONE, or when it holds a slot in REVIEW/SHIP. An item whose `after` dependency
  is not ready MUST NOT enter REVIEW/SHIP. When such an item is green in CI, or is in REVIEW/SHIP because its dependency was
  ready and then went back, it is *paused for its dependency*: it stays in its column, is shown there apart from the count,
  and holds no slot, so that it never keeps out the item it waits for. It holds a slot again only by entering a phase that
  has room; in REVIEW/SHIP once its dependency is ready and a slot is free there; in CI, once its dependency is ready, only
  when CI count is below its limit, otherwise it stays without a slot, shown in the CI column and counted in no capacity
  decision, so CI never holds more slots than its limit (SC-001, SC-008). Until then it does not merge; an
  approval it has is kept. No item ever passes a full phase because others wait for it.

**Plan and fast path**

- **FR-020**: A task MUST be able to name one GitHub issue of a repository of its project. An issue of another
  repository is refused.
- **FR-021**: A worker in PLAN MUST be able to record a plan of at most 16 KiB; an empty or larger one is refused.
  Recording again replaces it. The board shows the latest plan.
- **FR-022**: The runtime MUST post the plan as one comment on the item's issue and update that comment when the plan
  changes. A failure is shown on the item with its reason class and tried again; it does not hold the item.
- **FR-023**: No approval of the plan MUST be needed. An item with an open question does not leave PLAN.
- **FR-024**: `start_task` MUST start an item in IMPLEMENT when its issue has the project's fast-path label at that
  moment, and show that it skipped PLAN. An item without an issue, or whose labels cannot be read, starts in PLAN.

**Sessions**

- **FR-030**: A live worker session MUST exist only in PLAN and IMPLEMENT. When a worker has reported its
  PRs the runtime parks it once its current turn ends, also when the item still waits in IMPLEMENT for room in CI. It
  parks the worker of a planned item that waits for room in IMPLEMENT in the same way, so that waiting items never hold
  the machine slots that returning ones need. The merge step uses no session (FR-043).
  *Clarified (BUG-2886)*: the stop of a finished item's session stays due across a restart of the orchestrator until it
  is made.
  *Clarified (BUG-3011)*: the same holds for a stop made while the item was not finished, when the item finishes before
  it is repeated.
  *Exception (BUG-2899)*: an unread answer that comes after the worker of an item in CI or REVIEW/SHIP was parked
  resumes that session for one turn, which takes a machine slot and no phase slot; it is parked again once idle. A
  task on hold, one that waits for room, and an item whose mark says that no worker is resumed stay stopped.
- **FR-031**: Parking MUST keep the workspace with any uncommitted work, free the machine slot, not count as an exit,
  failure or stuck worker for recovery (#2812), and not end the unit or the task.
- **FR-032**: On a return to IMPLEMENT or PLAN the runtime MUST resume the same conversation in the same workspace, or,
  when that cannot be resumed, start a new session there with the brief, the plan and the return's cause. Either way
  the worker reads the cause as one durable message.
- **FR-033**: The message of a CI return MUST name each failing PR, its head commit and its failing checks with their
  links; the message of requested changes holds the user's note or a link to the review.
- **FR-034**: While an item is in CI, no agent session MUST poll; the existing PR monitor supplies the result.
- **FR-035**: The runtime MUST count bounces per item. The return that brings the count to `max_ci_bounces` marks the
  item BLOCKED, resumes no worker and raises one question to the user with the failure summaries. The user's answer, or
  green checks, sets the count to 0. Failed checks in REVIEW/SHIP are a bounce; requested changes and conflicts are not.
  *Clarified (BUG-2936)*: "green checks" are those of reported pull requests, read since the report, in any phase, so they
  also lift the mark of an item in IMPLEMENT. There each open pull request needs a check that passed: a missing one does
  not count, not even where the project counts it as green, because GitHub may not have made it yet. The question closes
  when the mark goes without an answer, and the coordinator is told. Only the user
  answers it, in the web client: on the coordinator page's Chat tab and under "Needs you". An agent MUST NOT answer it or
  claim the user's answer; the refusal and the coordinator's instructions MUST name both places. `report_pr` MUST
  answer the item's phase and, when the item did not move, why.
- **FR-036**: An item MUST be marked BLOCKED, with its cause, while: a question of its worker is unanswered; its
  dependency ended without DONE (any phase); its project is not selected (TODO); the bounce limit was reached; its worker
  failed or stopped; its workspace is lost; or its PR was closed unmerged. The mark clears when the cause is gone. A
  BLOCKED item keeps its slot, unless FR-019 took it, and does not move forward or merge; an approval it has is kept.
  *Amended by #2904:* an item whose worker has been dead for 15 minutes gives up its slot (2904 FR-001, FR-003); and *its worker
  cannot be reached* (#2915 FR-034) is also set for a worker on a shared daemon (2904 FR-018).
- **FR-037** (BUG-2995): `list_queue` MUST show, for every open item with a worker, what the worker does now: `working`,
  `waiting` (for an answer), `idle`, `starting`, `unreachable`, `stopped` or `lost`. A worker whose turn was cut off because its
  session's process was replaced (its pod, its daemon or the whole stack restarted, or its CLI crashed) MUST be marked
  interrupted there until its next turn begins or its process ends cleanly, and its coordinator MUST get one durable message that names
  the item and says to resume it, also when the coordinator or the orchestrator restarted meanwhile. A stop on request in the middle of
  a turn, by a user or by the runtime's rule for silent workers, counts once the session is started again. An agent run that was
  still running counts as an open turn. A worker with neither MUST NOT be marked; a turn that the CLI began by itself, with
  no prompt and no agent run, is not known and not marked. The mark is no cause of BLOCKED (FR-036) and holds no move back, and the runtime sends the
  worker no prompt because of it.
- **FR-038** (BUG-2995): A coordinator MUST be told of each change of a worker that it has to react to, by one durable message for each
  change, and an idle coordinator MUST be woken by it. The changes are: its turn was cut off (FR-037); it failed or was stopped
  (`item_blocked`; `escalated` for a worker without an open item); it was silent in its turn (`stuck`); its context is nearly full (`context_full`); it asks (`ask_coordinator`) or
  stands at a permission prompt or a question for the user; it ended its turn while its item is in PLAN or IMPLEMENT and needs it, with
  no question of it open; it cannot be reached for longer than a restart takes, is back after that, or is lost. That it cannot be reached and is
  back holds for a daemon with several workers too, except the coordinator's own; there one that stays away counts as stopped, unless the
  install keeps such daemons. A worker that is cut off, idle or at a prompt is told only when it stays so
  for 30 seconds and nothing was sent to it in that time. A worker that is parked or on hold, or whose item waits for checks, a review,
  an approval or room, MUST NOT be told as idle. A message that asks for no reaction (`compacted`) wakes nobody. No message may keep a
  later one from waking its reader: a wake-up that could not be typed is typed again,
  however long the coordinator was away, and so is one that a restart of the coordinator cut off before its messages were handled;
  one whose turn ended before the coordinator handled its messages is typed once more for each message. One spell of a worker being
  idle or at a prompt is told once, whatever is typed into the session or a shell tab of it meanwhile.

**Human approval**

- **FR-040**: In a project that requires approval (the default, FR-049), the runtime MUST merge an item's PRs only after an
  explicit approval of that item by a user with the owner role, given in Micold. No agent tool and no GitHub approval
  replaces it. In a project that does not, GitHub's rules decide (FR-049, table).
- **FR-041**: An item in REVIEW/SHIP MUST offer, to the owner: approve; to the owner and operators: request changes with a
  required note; reject with a required note and the choice between close and back to TODO. The first decision wins; a
  later one is refused, naming who decided what.
- **FR-042**: An approval MUST be bound to the head commit of every PR shown to the user. An approval for other commits
  is refused. A new head commit, and every move out of REVIEW/SHIP, makes a given one void.
- **FR-057**: (#3158) The owner MUST be able to withdraw their approval while no merge of the item was sent to GitHub.
  The approval becomes void, nothing is merged and the item stays in REVIEW/SHIP waiting for approval. A withdrawal MUST
  be refused, changing nothing, when a merge request is under way, when a PR of the item is merged, when there is no
  approval, and when the project requires no approval (the merge would go on without one). No agent tool and no link
  message offers it. A draft that the approval made ready for review stays ready. It is in the audit log (FR-048).
- **FR-043**: After an approval, or at once when the project requires none, the runtime MUST merge exactly the approved commits
  (without an approval: the commits it just read as green), once, also across a restart, with a
  merge method the repository allows (squash when allowed). It MUST merge only while every unmerged PR of the item is green
  (FR-018), read at the merge, the item is neither BLOCKED nor paused, and its dependency is DONE: with checks pending or
  unreadable, or with no checks while the project's setting does not count that as green, the merge waits and the item
  shows why (for no checks the coordinator gets one event after 10 minutes, as in FR-018); with a failed check the item
  returns (FR-006). On success the item is DONE and its unit is closed without a further call, unless FR-039 keeps the task going.
- **FR-044**: (This holds whether the project's approval setting is on or off.) A conflict, or a branch the repository requires to be up to date and is not, MUST void the approval and
  return the item to IMPLEMENT with that cause. When a rule of GitHub does not allow the merge yet, for example a review by a
  second person is required, the item MUST stay in REVIEW/SHIP with its approval, show what GitHub waits for, and merge by
  itself once GitHub allows it. Micold MUST NOT use an administrator's right to pass such a rule. Any other refusal keeps the
  item in REVIEW/SHIP with its reason and offers to try again.
- **FR-045**: A rejection MUST close the item's open PRs unmerged and keep their branches. An item sent back to TODO keeps
  its position, brief, plan and note, and its next start is a new worker that gets all of them.
- **FR-046**: The board MUST show how long an item is in REVIEW/SHIP. When it exceeds the reminder time the item appears
  under "Needs you" with what it waits for (a decision, or a review on GitHub) and the coordinator gets one event, once per
  stay. Time in which the item is paused for its dependency does not count.
  *Amended by #2904:* time in which the item has given up its slot because its worker was dead does not count, until it has a
  slot again (2904, *What changes from earlier specifications*).
- **FR-047**: In a project that requires approval, an item merged by anything but the runtime MUST be marked "merged without
  approval" and the user and coordinator told once. A merge by the runtime under FR-049 is no such case: the item shows
  "merged automatically" (setting off, GitHub requires no approval). In a project that requires none, a merge on GitHub ends the item as DONE without a mark, unless FR-039 keeps the task going.
- **FR-048**: Every approval, request for changes, rejection and merge MUST be in the audit log with the user, the item,
  the commits and the time. A merge under FR-049 is recorded as Micold's, naming the setting; a change of the setting is
  recorded with the user.
- **FR-049**: Each project MUST have the setting "require approval before merge", on by default; "off" and "auto-approve" mean
  the same. It has no install-wide default to change. Only the owner can switch it, and switching it off asks for a
  confirmation that names the items now in REVIEW/SHIP. The item always passes through CI and REVIEW/SHIP and takes a slot
  there, and a user can still decide on it before it merges. The runtime MUST act by this one table, with the other
  conditions of FR-043 holding in every row:

  | Micold setting | GitHub requires an approval (required reviews, branch protection) | What happens |
  |---|---|---|
  | on | no | waits for the owner's approval in Micold, then merges |
  | on | yes | waits for the owner's approval in Micold **and** for GitHub's; merges when both are there (FR-044) |
  | off or auto-approve | yes | no decision is asked; the item waits in REVIEW/SHIP and shows what GitHub waits for; merges once GitHub allows it (FR-044) |
  | off or auto-approve | no | the runtime merges once CI is green, under a decision of kind `auto` (FR-043) |

  "GitHub requires an approval" is read from the PR's `reviewDecision` and `mergeStateStatus` at the moment of the merge, never
  from a stored copy. The board MUST show which row applies to an item, and that the project merges without approval. Agent
  sessions can read the setting and cannot change it.

- **FR-056**: The first approval of an item by the owner in Micold MUST make each of the item's PRs that is a draft ready for
  review, through GitHub (the call the coordinator skill names `ready_for_review`), once per PR. A PR already ready is left
  alone. A failure or an unreadable GitHub MUST be shown on the item and tried again on the next cycle; it MUST NOT void or
  delay the approval record, and no merge request is sent for a PR still a draft. In a project without approval there is no
  owner's approval: the runtime marks a draft PR ready only just before a merge that GitHub's rules allow (FR-049, last row).
  Both actions are in the audit log (FR-048).

**Board**

- **FR-050**: The coordinator page MUST show, in place of the queue region, one board per project the coordinator has
  selected, with the columns TODO, PLAN, IMPLEMENT, CI, REVIEW/SHIP and a collapsed DONE column that also holds the other
  endings. Each limited column shows `n/limit`, the number of items paused for a dependency when there are any, and a
  full or over-full mark that is not colour alone.
- **FR-051**: An item MUST show its title, issue, PRs with their state, time in phase, bounce count when above 0, its
  marks (BLOCKED with the cause, returning, paused with what it waits for, waiting for the machine or for GitHub, fast
  path), a link to its worker's transcript, and the coordinator when it is another one.
- **FR-052**: The board MUST change by the live feed in every open window, with no timer that reads the server.
- **FR-053**: The TODO column MUST keep the queue's reorder and cancel. The user cannot move an item between columns by
  hand; the only decisions are those of FR-041 and removing a dead dependency (FR-017).
- **FR-054**: A viewer MUST see the board and be refused every change by the server, not only by a hidden control.
- **FR-055**: Every string MUST be a key in the client's `en` and `pl` catalogues, with plural forms for counts and
  localized durations. This includes phase names, marks, causes and refusals. No string or answer names a daemon.

**Delivery**

- **FR-060**: Every milestone MUST ship an end-to-end test on the kind stack that drives its behaviour through the backend API:
  the client API as a user and the agent tools as a coordinator and a worker, with the real orchestrator, store and daemons
  and a fake GitHub for PRs and issues. It uses no browser. The web client MUST be tested in the same pull request against a
  fake backend, in Chromium, Firefox and WebKit, in jobs that run beside the kind tests.
- **FR-061**: Each milestone MUST update the user guide and the coordinator skill for what it changes; the skill no longer
  tells a worker to merge its own PR once the approval gate ships.
- **FR-062**: The fake backend and the orchestrator MUST be held to one contract: one checked-in set of scenarios
  (request, answer or refusal, feed changes) that covers every request, phase, mark, cause and refusal of this feature.
  The orchestrator and the fake backend MUST both pass it, and a change to either side alone MUST fail a check that runs
  on every pull request.

### What changes from #2778

| #2778 rule | Now |
|---|---|
| FR-025: child state | For the worker of an item: `ready_for_review` while the item is in REVIEW/SHIP, `working` in CI, also when parked; parked is never `stopped`. `waiting_on_user`, `failed` and `stopped` keep their precedence and `done` its meaning. The six values stay. |
| FR-060: task states `queued`, `running`, `done`, `failed`, `cancelled`, `blocked` | The phases and endings of FR-001: `queued` is TODO, `running` is any started phase, `rejected` is new, and `blocked` is a mark in any phase. A task can name one issue (FR-020). |
| FR-061, SC-010: `after` waits for `done` | It waits for CI; REVIEW/SHIP waits until it is ready and the merge until it is DONE (FR-017, FR-019). A dependency that ends without DONE also blocks a started dependent. |
| FR-062: `no_capacity` when no machine slot | Also for a full phase or the global cap, named (FR-013). |
| FR-026, FR-063, FR-076: a unit is done only on `close_unit` | A merge that ends the item (not one of FR-039), or a succeeded `done` without PRs, closes the unit of an item. `close_unit` stays for the coordinator; with an unmerged PR the item ends failed. |
| FR-063: a task is `failed` when its unit ends `failed` or `stopped` without `close_unit` | The item keeps its phase and is BLOCKED (FR-036); it ends failed only on `close_unit`. Its dependents wait and are blocked only when it ends. |
| FR-064: `set_task_after` is refused `task_running` on a running task | Allowed on a started item (FR-017); still refused on a finished one. |
| FR-068: coordinator removal | Unchanged; it is the last row of FR-006. |
| FR-069: the start gate alone bounds running tasks | The phase limits and the global cap bound them too (FR-010, FR-015). There is still no limit per coordinator. |
| FR-070: `report_pr` at any time; `watch_pr` names no unit | `report_pr` is refused in PLAN (FR-007) and after failed checks with nothing new (FR-018). `watch_pr` can name the item. |
| FR-062: a task starts at most once | At most once per stay in TODO (a rejected item can come back). |
| FR-073, FR-074: PR events go to the live worker; `asker gone` when it ended | A parked worker's item returns and the worker reads the event on resume. |
| FR-066: the queue region | Replaced by the board. |
| FR-079: PRs are read-only in the client; the coordinator merges by its own means | The user decides on the board, or the project's setting does, and the runtime merges. |

### Key Entities

- **Item**: a queue task with a phase, the time it entered it, whether it holds a slot, marks with causes, a bounce count,
  an optional issue, an optional plan, and once started its unit and PRs.
- **Phase limits**: per project, each value its own or the install's default; one global cap for the install.
- **Approval requirement**: per project, on or off; on by default.
- **Move**: a record of one transition: item, from, to, cause, time.
- **Plan**: the latest text a worker recorded, and the state of its comment on the issue.
- **Decision**: a user's approve, request for changes or reject on one item, or an `auto` decision when the project needs no approval: who, when, which commits, note, and whether
  it is still valid.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In a run of 12 items, some with `after`, through a project with default limits, no phase ever has more slots held
  than its limit, IMPLEMENT never more than 3 and that only through returns, and all 12 items end.
- **SC-002**: 100% of the starts refused by a phase limit or the global cap name what is full with its count and limit.
- **SC-003**: A failed check shows its item in IMPLEMENT within 60 seconds of GitHub reporting it, and the resumed
  worker is told the name of the failing check without having asked GitHub.
- **SC-004**: In a project that requires approval, 0 merges without a valid approval by the owner for exactly the merged
  commits, over all approval tests including a late commit, a restart between approval and merge and two users deciding at
  once, except the one request already sent when the setting was switched on, which is recorded as `auto`. In any project, 0 merges of a commit that was not green, twice, or past a rule of GitHub.
- **SC-005**: An item in CI or REVIEW/SHIP has 0 live sessions from 60 seconds after its worker's last turn, and uses 0
  tokens while it waits.
- **SC-006**: A move shows in every open window within 5 seconds.
- **SC-007**: From the board alone a user can tell for every item that is not moving what it waits for (every such item
  shows a mark with a cause; checked for each cause in this spec).
- **SC-008**: Every reachable full board where at least one check result, decision or answer is pending moves again when that
  arrives, and moves that wait only for each other are resolved without one (checked over generated boards that include
  `after` edges within and across projects, limits of 1, phases over their bound and items sent back to TODO; a start the
  coordinator can make counts as pending). Apart from `return_overflow`, no move on any of them raises a phase above its
  limit.
- **SC-009**: The board passes the existing accessibility, pseudo-locale, right-to-left and screenshot checks in both themes
  on the three browser engines, against the fake backend.
- **SC-010**: An install upgraded with tasks in every state shows each once, in the phase FR-003 names, and stops none.
- **SC-011**: Renaming or dropping a field, or changing a refusal, in the orchestrator or in the fake backend alone turns a
  required check red.
- **SC-012** (BUG-2995): Within 60 seconds of an interrupted worker's session being back, its coordinator has exactly one message about it.
- **SC-013** (BUG-2995): Within 60 seconds of each change of FR-038, counted from its end of turn, prompt, exit or bound, an idle
  coordinator that can be reached has begun a turn about it, with one message for the change.
- **SC-014** (BUG-3155): In an end-to-end run of a task with two pull requests in a row, the board and `list_queue` show it
  unfinished after the first merge and DONE after the second, also with the orchestrator restarted between them.

## Dependencies

- **PR #2812 (M9 restart ladder, M10 cleanup)**, in flight. It owns restart, backoff, stuck detection, reset and cleanup of
  workers. This feature uses its resume for returns (FR-032) and adds two things to agree with it: a parked worker is neither
  exited nor stuck (FR-031), nor is one that waits in PLAN for a slot; and a merge through the approval gate satisfies
  the precondition of cleanup that a `done` with outcome `succeeded` was received, because an item can reach DONE from
  `report_pr` alone. This feature builds no second recovery or cleanup. Work on parking and returns starts after #2812 is
  merged; phases, limits and the board do not depend on it.
- **#2286 M11 (approvals and runtime merge)**: this feature delivers its per-PR approval and runtime merge, and, as the
  setting of FR-049, its standing merge permission per project. Approval of worker permission prompts stays in M11.
- **#2778**: queue, PR monitors, messages, "Needs you" and the coordinator page, on main.

## Delivery outline

The plan decides; three milestones are intended, each with its kind end-to-end test through the API (FR-060) and its web
client tests against the fake backend:

| Milestone | Stories | End-to-end proof | Needs #2812 |
|---|---|---|---|
| 1. Phases, limits, plan, fast path and the board | US1, US2, US5, US6 | full phase refused by name, plan comment, fast path, `n/limit` for a second client | no |
| 2. CI loop: parking, returns, bounces, BLOCKED | US3 | red checks three times, summary read by the worker, then blocked; a paused dependent | yes |
| 3. Approval gate and merge | US4 | approve, request changes, reject, void approval, one merge; a project without approval; a review required by GitHub | through 2 |

Until milestone 2 ships, a planned worker that waits for IMPLEMENT keeps its session. Until milestone 3 ships, an item in
REVIEW/SHIP is merged as today and becomes DONE on the merge.

## Assumptions

- "Checks" are all checks of the head commit, as the existing PR monitor reads them. It does not tell required from
  optional ones; the plan checks whether that is cheap to add.
- The PR monitor reads neither merge conflicts nor links to checks today (verified in
  `crates/micold-core/src/orchestrator/pr_monitor.rs`), and it reports requested changes as a state, not per review. FR-006,
  FR-018 and FR-033 need these added; the number of GitHub reads still depends on the number of PRs only.
- "After 3 bounces" in the issue is read as: the third return itself blocks the item, so a worker gets two attempts at a
  fix before the user is asked.
- The token mapped to a project may comment on issues, merge and close PRs in its repositories. Where it may not, the item
  shows the reason (FR-022, FR-044).
- The issue allows a worker session in the merge step. None is needed: the runtime merges (FR-043), and a conflict returns
  the item to IMPLEMENT, where its worker resolves it.
- The issue lets only returning items exceed a limit, and only by 1; so does this spec (jaro, 2026-12-21). An item that is
  paused for its dependency gives up its slot instead (FR-019). It costs no tokens and no reviewer time while it waits, only
  its workspace.
- Items over a limit that was lowered, or that the upgrade placed, are not stopped in the middle of their work; they keep
  their place, and nothing enters until the count is below the limit (US6 scenario 3).
- "The owner approves" is read as the role owner. Operators run the board but do not approve.
- The existing roles suffice: owner and operator act, only the owner approves, viewer reads.
- The machine capacity of today (start gate) stays in force under the phase limits.
- The issue and the plan comment are on GitHub only. An item whose project uses another tracker has no issue link and
  no fast path.
- "Coordinator notifies the user" means in the app ("Needs you"), not e-mail or push.

## Out of scope

- Approval of worker permission prompts (rest of M11), and an approval gate on plans.
- Rules on who may approve as a second person. GitHub's branch protection sets and enforces them (FR-044).
- Preventing a merge done on GitHub past the board by a person or by a session that holds the token; branch protection does
  that. Micold detects and reports it (FR-047).
- Workers a coordinator creates directly, without a queued task: they are not on the board and not counted; machine
  capacity still bounds them. The coordinator skill tells it to use the queue.
- Mirroring phases to a GitHub board or `phase:*` labels.
- User-defined columns, limits per coordinator or person, moving items by hand, creating items in the client, and flow
  statistics (cycle time, throughput).
- Restart on another daemon (M19), a second recovery ladder or cleanup (#2812), and changes to Antigravity sessions.
- Telling flaky or infrastructure failures from real ones: each counts as a bounce.

## Input (issue #2814, verbatim)

````markdown
## Problem
Workers and coordinators run units with no shared view of flow. Nothing limits how many items are in the expensive phase (implementation: worktree, tokens) while the cheap, waiting phases (CI, review) are unbounded. A red CI has no defined path back. The queue (`enqueue_task` / `start_task`) is a flat priority list.

## Idea
A kanban board per project. Each item is one unit of work: issue -> branch/worktree -> PR. Columns are phases, each with a WIP limit. Items are pulled, not pushed: an item advances only when the next column has free capacity.

## Phases
| Phase | Meaning | Default limit | Exit condition |
|---|---|---|---|
| TODO | Triaged backlog, ordered by priority | unlimited | pulled when PLAN has capacity |
| PLAN | Read the issue, explore the code, write the plan | 3 | plan recorded, no open question |
| IMPLEMENT | Code and local tests on a ticket-named branch | 2 | branch pushed, PR opened |
| CI | Remote CI and quality checks (mostly no worker needed) | 6 | required checks green |
| REVIEW/SHIP | Waits for human approval, then merge | 10 | human approves -> merge -> DONE |

BLOCKED is a flag, not a column. It means the item needs a user answer or a dependency. REVIEW is different: the work is finished and awaits a decision.

## Human approval gate
- An item enters REVIEW/SHIP only when CI is green. Its worker session stops, and nothing merges without explicit human approval.
- The review limit protects the reviewer. When it is full, no item leaves CI.
- The board shows time-in-review, and the coordinator notifies the user when an item waits too long.
- Outcomes: approved -> merge -> DONE. Changes requested -> back to IMPLEMENT as rework. Rejected -> closed or back to TODO with a note.
- New commits make an earlier approval stale. The item goes back through CI and re-enters review.

## Flow rules
1. Pull the highest-priority item when the next column has capacity.
2. Backward moves: red CI, requested changes or a merge conflict -> IMPLEMENT. An invalidated plan -> PLAN.
3. Returning items may exceed the IMPLEMENT limit by 1. New pulls may not.
4. After 3 CI -> IMPLEMENT bounces, mark the item BLOCKED and escalate.
5. `after` dependencies: an item cannot leave TODO until its dependency is at least in CI.
6. Worker sessions exist only in PLAN, IMPLEMENT and the merge step. In CI a PR watcher wakes the coordinator on the result.

## Mapping to Micold
- Item = queue task + unit/worktree + PR. Add a `phase` field to queue entries.
- `start_task` already returns `no_capacity`, and `capacity_free` signals a free slot. Extend capacity from one global number to per-phase numbers.
- `report_pr` / `watch_pr` move an item into CI. The check result moves it to REVIEW (green) or IMPLEMENT (red).
- `report_done` or a merge -> DONE.
- `ask_coordinator` / `escalate_question` -> BLOCKED.
- `reorder_task` sets priority within TODO.
- Coordinator state is the source of truth. A GitHub board or `phase:*` labels would only mirror it.

## Config sketch (coordinator.toml)
```toml
[kanban.limits]
plan = 3
implement = 2
ci = 6
review_ship = 10
[kanban.rules]
max_ci_bounces = 3
return_overflow = 1
```

## Open questions
- Are limits per project or global? Proposal: per project, plus a global cap.
- Must the PLAN output be a reviewable artifact on the issue?
- Who moves items? Proposal: workers report events and the coordinator applies the transitions.
- Is there a fast path TODO -> IMPLEMENT for small tasks?

## Acceptance criteria
- Phases and per-phase limits are configurable, with the defaults above.
- `start_task` respects per-phase capacity and reports which phase is full.
- A CI failure returns the item to IMPLEMENT with the failure summary, with a bounce limit and escalation.
- A board view shows items per phase with n/limit.


---
_Generated by [Claude Code](https://claude.ai/code)_
````

**Bugfix**: 2026-12-24 — [BUG-2936](bugs/BUG-2936.md) Green checks lift the bounce limit in IMPLEMENT; where the user answers; what `report_pr` answers (US3 scenario 6, FR-035).
**Bugfix**: 2026-12-25 — [BUG-2886](bugs/BUG-2886.md) The stop of a finished item's session survives a restart (FR-030).

**Bugfix**: 2027-01-01 — [BUG-3011](bugs/BUG-3011.md) A lost stop of a parked worker is made once its item finishes (FR-030).

**Bugfix**: 2026-12-25 — [BUG-2995](bugs/BUG-2995.md) `list_queue` shows each worker's state; a worker that a restart cut off is marked and told once; every change of a worker that needs a reaction wakes the coordinator (US2 scenarios 8 and 9, FR-037, FR-038, SC-012, SC-013).

**Bugfix**: 2026-12-28 — [BUG-2899](../2286-coordinator/bugs/BUG-2899.md) An answer resumes a worker parked in CI or REVIEW/SHIP (FR-030).
**Bugfix**: 2026-12-29 — [BUG-3155](bugs/BUG-3155.md) A worker can say that more pull requests follow; such a merge brings the task back instead of ending it (FR-006, FR-039, FR-043, SC-014).
