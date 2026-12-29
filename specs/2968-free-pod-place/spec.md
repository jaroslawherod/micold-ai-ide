# Feature Specification: Free the pod place of a held or finished worker

**Feature Branch**: `claude/project-thread-cngpjj` (spec number = issue number)

**Created**: 2026-12-27

**Status**: Closed 2026-12-29 — shipped in PRs #3082 (design), #3108, #3153 and the close PR (most tests came after their code, and no one test
has a hold during which the certificate expires, see tdd/verification.md)

**Input**: Issue #2968 "Free the pod place of a held or finished worker, and bring it back on its files", verbatim in
[Input](#input-issue-2968-verbatim). jaro, 2026-12-27: "when the worker is on hold/paused then his slot should become free" and
"currently when worker reaches done phase the pod is left and slot is still occupied"; then "Hold, done and Paused" and
"also the CI -> when pr waits for CI build it should give the slot to other task. When CI build fails then it should go back to implement
phase and get slot", "when CI will be successfull then worker should get a slot at SHIP phase".

**Builds on**: #2915 (a pod per worker), #2956 (hold, resume, run first), #2996 (a worker's pod changes its size), #3064 (a daemon
that was off past its certificate's life links again). All are on main.

This spec takes over FR-028, FR-029, FR-030 and SC-008 of `specs/2956-hold-and-run-first/spec.md`, which #2956 did not ship. They hold as
written there; this spec does not repeat their details and says what it adds or changes.

## Terms

*Slot*, *phase*, *return*, *parked* (#2814 FR-030), *on hold*, *resume* and *first task* mean what they mean in #2814 and #2956; *kept*, *unit*, *over* and
*unsaved work* what they mean in #2915.

- **Place**: one of the pods that the installation's template allows (10 by default), for coordinators and workers together.
- **No work now**: the worker's task is on hold, or the worker is parked (its task is *Paused*, or waits for a slot, for its checks, for a
  review, for an approval or for its merge), or its unit is over.
- **Given back**: the worker's pod is gone and takes no place, and its files stay on their volume.
- **Come back**: a pod is made again on those files, for the same worker.

## Clarifications

### Session 2026-12-27

- Q: Which workers give up their pod place? → A: Held, finished (kept) and *Paused* ones: "Hold, done and Paused". _(decided by user)_
- Q: Does a worker whose pull request waits for CI give up its slot? → A: Yes; failed checks take the task back to IMPLEMENT with a slot, green checks give it a slot in SHIP (REVIEW/SHIP). The phase slots already work so (#2814); the pod place is now freed too. _(decided by user)_
- Q: Does a worker whose task waits for a review or its merge give up its pod place too? → A: Yes. It has no work, like the others; our reading of the two answers above. _(agent-resolved: specs/2814-kanban-phase-capacity/spec.md#FR-030)_
- Q: Does a worker with an unanswered question to the user (BLOCKED) keep its pod? → A: Yes, unless its task is on hold: it is not parked, its turn goes on with the answer. _(agent-resolved: specs/2814-kanban-phase-capacity/spec.md#FR-030)_
- Q: What is a failed attempt of a come-back, and when is the come-back over? → A: The attempts and bound of #2915 FR-008 and FR-009; over once the daemon is linked and the session runs (FR-009). _(agent-resolved: specs/2915-worker-pods/spec.md#FR-008)_
- Q: Which repositories is a finished worker checked for? → A: Those its daemon holds and those it received; a received one that cannot be read means unknown (FR-003). _(agent-resolved: crates/micold-orchestrator/src/fleet/directory.rs#check_unsaved_work_of)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A finished worker takes no place (Priority: P1)

A task is done. Its worker left a draft file behind, so the work is not thrown away. Today its pod stays for that, and with a few such
workers no new task starts. The user wants the place free at once and the draft still there.

**Why this priority**: it blocks the board without anybody having asked for anything, and it happens on every board with workers in pods.

**Independent Test**: with room for one worker's pod, let a task end with an uncommitted file; a second task starts and runs while **Workers** still
lists the file of the first.

**Acceptance Scenarios**:

1. **Given** a done task whose worker has unsaved work, **When** the check has read it, **Then** within 60 seconds its pod is gone, another start can
   use the place, and **Workers** lists the unsaved files, commits and stashes and offers **Start session** and **Discard**.
2. **Given** a done task whose worker has nothing unsaved, **When** the check has read that, **Then** the pod and its volume are removed, as today.
3. **Given** a done worker whose unsaved work cannot be read, **When** a minute of further tries has passed, **Then** its pod is given back, its files are
   kept, and **Workers** says that what is unsaved is unknown and why.
4. **Given** a done worker with nothing unsaved in a project to which a repository was added after the worker started, **When** it is checked,
   **Then** its pod and volume are removed: a repository that it never had is no unsaved work.
5. **Given** workers that were kept with their pods before the upgrade to this version, **When** the new version runs, **Then** their
   pods are given back like those of scenario 1 and 3.

---

### User Story 2 - A held or waiting worker takes no place (Priority: P1)

The user puts a task on hold to make room, the board pauses one, or a pull request waits for its checks or its review. Its worker has nothing
to do, so its pod's place is free for another task, and the worker goes on where it stopped when there is work for it again.

**Why this priority**: where places are scarce, workers that only wait hold up the whole board.

**Independent Test**: that of #2956 US5: hold with an uncommitted file, an unpushed commit and a stash; run another task to its end in the one
place; resume. Then, still with one place: let a task report its pull request, start a second one, and fail the first one's checks.

**Acceptance Scenarios**: those of #2956 US5 (1 to 3 and 5 to 7), and:

1. **Given** a task that was on hold for longer than its daemon's certificate lasts, **When** it is resumed, **Then** the same conversation goes on
   in the same workspace, with its uncommitted files, unpushed commits and stashes.
2. **Given** a held task whose worker cannot be reached, **When** it has been away longer than the bound of #2915 FR-034, **Then** its pod is given
   back as well, and what is unsaved in it shows as unknown.
3. **Given** a task that the board pauses, **When** its worker has been parked, **Then** within 60 seconds its pod is gone and another start can use
   the place; when the task needs its worker again and there is a place, the same conversation goes on with the same files.
4. **Given** a task whose worker reported its pull request, **When** it waits in CI, **Then** within 60 seconds after the worker was parked its
   pod is gone and another start can use the place.
5. **Given** such a task, **When** its checks fail, **Then** it returns to IMPLEMENT as in #2814, its pod comes back before any new start that is
   not a first task (#2956 FR-013, FR-018) gets a place, and the same conversation reads the failure.
6. **Given** such a task, **When** its checks are green, **Then** it takes a REVIEW/SHIP slot also with no free pod place, and no pod is made
   for it; **When** changes are then asked for or its merge meets a conflict, **Then** it returns to IMPLEMENT and its pod comes back.
7. **Given** a worker with an unanswered question to the user, **When** nothing else happens, **Then** its pod stays.

---

### User Story 3 - Saving or discarding what a finished worker left (Priority: P2)

Days later the user looks at **Workers** and wants to push the draft, or to throw it away.

**Why this priority**: the way out for US1; without it the files stay for ever.

**Independent Test**: from US1's end state, start the session, let it commit and push, and see pod and volume go; in a second run discard, and
see that no pod was made.

**Acceptance Scenarios**:

1. **Given** the kept files of a finished worker, **When** an owner or operator starts its session and there is a place, **Then** the pod comes back
   on the files, also after its certificate expired, and the same conversation goes on.
2. **Given** the same without a free place or node, **When** they start its session, **Then** the row says that it waits for room, the files stay,
   and it starts when there is room, with no further click.
3. **Given** such a session saved everything and its turn ended, **When** the next check reads that, **Then** pod and volume are gone within 60 seconds.
4. **Given** such a session leaves work unsaved, **When** no turn ran in it for 10 minutes, **Then** its pod is given back again and the list shows
   what is unsaved now.
5. **Given** kept files without a pod, also while they wait for room, **When** an owner or operator discards them and confirms the list,
   **Then** the volume is removed and no pod is made for it.

---

### Edge Cases

**Empty input**

- A held or parked worker with nothing unsaved: its pod is given back and its files stay, since its task is not over (its conversation is there).
- A held or paused task that has no worker yet: nothing to give back. One whose worker still starts: #2956 FR-031, as today.

**Failure**

- The pod does not come back (no link within the enrol bound, a failed pod, a pod not placed for another reason than room): each is a failed
  attempt (FR-009). No outcome of a come-back removes the files.
- A worker's daemon no longer lists, or cannot read, a repository that the worker did receive, or lists none at all: what is unsaved is
  unknown, never "nothing unsaved", and the files are kept.
- The volume is gone when the pod comes back: the worker is lost, as in #2915 FR-024. No empty workspace takes its place.
- The daemon was revoked meanwhile: it is not let in; this is a failed come-back with that cause. Discard still works.
- The cluster cannot stop the pod: it keeps its place, and is stopped when the cluster answers. A place is never counted free while its
  pod may still run.
- The orchestrator or the listener restarts at any point: what was begun is finished; no place is lost or given twice.
- It cannot be told whether the session of a done worker still runs: after the 10 minutes of #2915 FR-017 it is ended and
  checked like any other, instead of staying in *looking for unsaved work* with its place.

**Concurrency (Principle II)**

- Hold and resume in quick succession, a hold during the come-back, or failed checks or asked changes while the parked worker's pod is being
  given back: the last order counts, and never do two pods use the same files.
- Two users start the session of the same files, or one starts and one discards: one come-back, or the discard wins; the other is told.
- More come-backs and starts than places: the order of #2956 FR-013 decides, a waiting coordinator goes before all, and the number of
  pods never passes the limit.
- A task is closed, its worktree deleted or its coordinator removed while its pod is given back: #2956 FR-030.
- A worker is held, parked or done, while its pod changes its size (#2996): its next pod, if any, has the size in force then.

**Browser differences (Principle VI)**

- The new states of a row read and work the same in the three browser engines, on a narrow window and right to left.

## Requirements *(mandatory)*

### Functional Requirements

**Giving the place back**

- **FR-001**: The pod of a worker that is over and has unsaved work MUST be given back within 60 seconds after the check that found it,
  whatever ended the unit (done, closed, rejected, worktree deleted) and with or without a queued task. The place MUST then be free for any
  start. The unit is done and the coordinator is told once, as in #2915 FR-018.
- **FR-002**: A check that cannot read the work MUST be repeated for 60 seconds. If it still cannot, FR-001 holds, with the work
  shown as unknown and the reason. For an offline daemon too.
- **FR-003**: A finished worker MUST NOT keep a pod or files for a reason that is not unsaved work:
  - a repository that the worker never received (added to the project after it started) is not asked of it, and a project that left the
    registry does not stop the check. Every repository that the worker's daemon holds is checked. One that it did receive and that is not
    listed or cannot be read, a daemon that lists none, or no knowledge of what it received, means unknown (FR-002), never nothing unsaved;
  - a session whose state cannot be told is ended and checked once 10 minutes have passed since the unit was over (#2915 FR-017).
- **FR-004**: A worker that has no work now MUST give its pod back, after what is unsaved in it is read, for at most 20 seconds:
  - **held**: as #2956 FR-028 and FR-030 say, within 60 seconds after the session stopped, or after the bound of #2915 FR-034 when its daemon is away;
  - **parked**, whatever its task waits for (a slot, a task it depends on, room on its machine, its checks, a review, an approval, its merge, or
    the user's answer about failed checks): within 60 seconds after it was parked and no turn runs in it, or after that same bound when its
    daemon is away;
  - **over** with unsaved work: FR-001.

  A pod given back while its daemon is away marks no task as unreachable and clears such a mark that is already set. The coordinator is
  told nothing, unless it was told before that the worker cannot be reached: then it is told once that the mark cleared.
  A worker with an unanswered question to the user keeps its pod unless its task is on hold. The pod comes back only when the worker has work:
  a resume, a return (failed checks, asked changes, a conflict), the admission of a task that waited for a slot, or an owner or operator who
  starts its session. It then takes its pod place, its phase slot and the other room it needs together, as #2956 FR-029 says.
- **FR-016**: Phase slots MUST stay as #2814 and #2956 set them; only the pod place is new. A task that waits for its checks holds a CI slot and
  none in IMPLEMENT; failed checks return it to IMPLEMENT ahead of every new start that is not a first task (#2956 FR-013, FR-018); green checks move it to REVIEW/SHIP, where it takes its slot
  without needing a pod place.
- **FR-005**: Giving a pod back MUST keep the worker's files, its conversation, its identity and its access. A place counts as free only when the pod is gone,
  and all who count places (starts, come-backs, coordinators, the picks of "run first", the cluster's own limit) MUST agree on it.
  A pod that had a node and is given back, for whatever reason, is freed room for #2915 FR-014 and #2956 FR-016: the silence after a start
  that found no space ends, and waiting tasks are told or started.
- **FR-006**: Pods of kept workers, parked workers and held tasks that exist when an installation is upgraded MUST be given back by the same rules.

**Coming back**

- **FR-007**: A resume, and a parked worker that has work again (FR-004), MUST bring the pod back as #2956 FR-029 says. **Start session** of a finished worker MUST bring it back as #2956 FR-030 says, whether or
  not its task was on hold when it ended. Either takes its place only together with the other room it needs. A worker that comes back MUST get a place before any new start that is not a first task, in the
  order of #2956 FR-013 and FR-018 and #2814 FR-008.
- **FR-008**: A come-back MUST work however long the worker was away, also past its certificate's life, by the re-enrolment of #3064 and with
  no other exception to a check of the link.
- **FR-009**: No outcome of a come-back may remove the files or the worker's identity: no place, no node, no quota, a failed attempt, a
  cancelled one or a restart. A come-back without room is no failed attempt and is tried again (#2956 FR-016, FR-029). A *failed attempt* is one
  of those of #2915 FR-008 (no link within the enrol bound after the pod was placed, a failed pod, a pod not placed for another reason than
  room); time that waits for room does not count. A come-back is *over* once the daemon is linked and the session runs; #2915 FR-022, FR-024
  and FR-034 apply from then, and not before. After the third failed attempt the pod is given back and the worker holds neither a slot nor a
  place. A task that is not over is BLOCKED with the cause and its coordinator is told once; the row of a finished worker says the cause. An
  owner or operator clears it with **Start session**, which tries again with three new attempts; discard stays as in FR-011.
- **FR-010**: While a finished worker's session runs again, its pod is checked as in #2915 FR-019. Once no turn has run in it for 10 minutes and something is still
  unsaved, the session MUST be ended and the pod given back as in FR-001. The coordinator is not told again. The session that an owner or
  operator started for a parked worker MUST likewise keep its pod until no turn has run in it for 10 minutes.
- **FR-011**: The end of the unit and the removal of the coordinator MUST work without a pod, on what was read last, with the confirmations and audit
  entries of #2915 FR-019 and FR-020. A unit that ends while its worker has no pod (a merge) with
  nothing unsaved at the last read MUST have its volume removed without a pod. A discard of kept files is offered once the unit is over, and MUST
  work without a pod in the same way. The
  volume, the secrets and the registration are then gone within 60 seconds.

**Showing it**

- **FR-012**: **Workers** MUST show for a worker without a pod that its files are kept and take no place, what is unsaved and when that was read, and, when it is
  asked for, that it waits for room or why it did not come back. The board MUST show every task whose worker has work and waits for a pod place as waiting for room, as in #2956 FR-035; a task whose
  worker has no work (paused, or waiting for checks, a review or an approval) keeps its own text. The
  coordinator MUST read the same from its tools. No text may say that such a worker holds a place or cannot be reached. For each worker without a pod the runtime MUST
  also keep, across restarts, since when it has had none and when it was last active, and its row MUST show both.
- **FR-013**: Every new text MUST exist in every language of the web client (today English and Polish).

**Proof and documentation**

- **FR-014**: An end-to-end test with a real orchestrator and a real daemon MUST cover: a hold, the certificate's expiry during it, another start in
  the freed place, and the resume with the same files and conversation; a task that waits for its checks, whose worker gives its place to another, comes back to
  IMPLEMENT ahead of a new start that is not a first task on failed checks, and on green takes a REVIEW/SHIP slot with no pod; a paused task likewise; and a finished worker with unsaved work that gives its place to another
  start, comes back, saves and goes. That a pod goes, its claim stays and the limit holds MUST be tested on a cluster.
- **FR-015**: The user guide (coordinators) and the coordinator's instructions MUST describe the new behaviour in the same change.

### What changes from earlier specifications

| Rule | Now |
|---|---|
| #2915 FR-018, FR-019, US2: a pod with unsaved work is kept, takes a place and is checked again every 60 seconds | Its files are kept without a pod. It is checked again only while its pod is back (FR-001, FR-010). |
| #2915 FR-018: work that could not be read is checked once the daemon is online | It is tried for 60 seconds, then the pod goes; it is read again when somebody starts the session (FR-002). |
| #2915 FR-019: the session starts at once in the kept pod | The pod has to come back first and may wait for room (FR-007). |
| #2915 FR-033: the pod of a failed or stopped unit stays | Unchanged, except on hold (#2956) and once the unit is over (FR-001). |
| #2956 as shipped (M1): a held worker's pod stays and keeps its place | It is given back (FR-004). |
| #2915 FR-034, #2956 table: an unlinked worker of a held or parked task is BLOCKED as unreachable until its daemon is back | Once its pod is given back, no unreachable mark is set and one that is set clears (FR-004). |
| #2915 FR-035, US2.12: while an item is open (in CI, in REVIEW/SHIP) its unit is not closed and its pod and conversation stay | The unit still stays open and the conversation is kept; the pod is given back (FR-004, FR-005). |
| #2915 FR-026: after a restart each running worker has exactly one pod | Only a worker that has work has one; a worker without a pod stays without it (FR-004). |
| #2956 table, *closed on hold*: only then do files stay without a pod | Every kept worker's do (FR-001). |
| #2915 FR-012 and #2956 table: a parked worker's pod takes a place and is not released; #2814 FR-031: parking frees only the slot | Parking also gives the pod back and frees the place (FR-004). |
| #2814 FR-032, FR-043: a return resumes the parked worker; the merge uses no session | The pod has to come back first and may wait for a place (FR-004, FR-007). A move to REVIEW/SHIP and the merge need no pod (FR-016). |
| #2915 FR-014, #2956 FR-016: room frees when the pod of a worker that has run is released or given back | Also for the pod of a finished, held or parked worker that had a node (FR-005). |
| #2915 FR-008, FR-009: failed attempts and their bound are for a start only | A come-back has them too, with the same bound of three (FR-009). |
| #2915 FR-034 and #2956 table: an unlinked worker keeps its pod and is BLOCKED; the bound begins when the pod is placed again | Only once a come-back is over. Before that the enrol bound and FR-009 apply. |
| #2956 FR-030: a pod brought back to save work is a kept pod, checked and released as #2915 FR-019 says | It is also given back after 10 minutes without a turn while something is unsaved (FR-010). |
| #2956 edge case: a held worker on a machine that cannot be reached is stopped when the machine is back, and its room frees then | A worker with its own pod has the pod given back after the bound of #2915 FR-034; the place counts as free only once the pod is gone, and what is unsaved is unknown (FR-004, FR-005). The hold and the slot count at once, as before. |

### Key Entities

- **Worker without a pod**: a worker that is held or parked, or whose unit is over with unsaved or unknown work: its files, identity and conversation, what was
  read as unsaved and when, whether it is asked for, since when it waits, since when it has no pod and when it was last active.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: With every place taken by workers that are finished with unsaved work, held or parked, whose daemons are reachable and whose work
  and session state can be read, a waiting task's worker gets a place within 2 minutes after the last turn ended, with no action of a user.
  Where a daemon is away or a state cannot be read, it does within 15 minutes, while the cluster answers.
- **SC-002**: In 100% of the tested come-backs, also after the certificate expired, all uncommitted files, unpushed commits and stashes are there and
  the same conversation goes on.
- **SC-003**: Over all tests, with failures, restarts and full clusters at any point, 0 files with unsaved work are removed without a user's confirmation, and
  the number of pods never passes the limit.
- **SC-004**: A done worker with nothing unsaved leaves no pod and no volume 60 seconds after its unit is over and its session has ended, also when its project was changed meanwhile.
- **SC-005**: Where workers have no pods of their own, the installation behaves as before: its existing tests pass unchanged.

## Assumptions

- Kept files use storage until somebody saves or discards them, as today. Nothing deletes them by age; the times of FR-012 are there for a later rule.
- What counts as unsaved does not change (#2915 FR-018): changed and new files that git does not ignore, commits on no remote and not merged, stashes.
- 10 minutes without a turn (FR-010) is the bound #2915 already uses for a last turn. A terminal opened by a user is no turn.
- A daemon that comes back is on the same installation, which provisioned it and has not revoked it; only such a one can re-enrol (#3064).
- Where workers have no pods of their own nothing changes: a held, parked or finished worker's session is stopped and its host place is free already.

## Out of scope

- Deleting unsaved work, or saving it (commit, push), by the runtime itself.
- Relaxing certificate checks for any link, and coordinators' pods.
- Holding, resuming and running first themselves (#2956).
- Giving back the pod of a failed or stopped worker whose task is still open and not on hold, or of a worker with an unanswered question.
- Archiving workers, and removing their volumes after a time (for example 30 days): separate work.
- Changing the phase slots (FR-016).
- Coming back on another cluster or volume.

## Input (issue #2968, verbatim)

````markdown
## Goal

Where each worker runs in its own pod, a worker that has nothing to do still takes one of the pod places: a task put on hold (#2956), a finished (done) worker whose pod is kept because something in it is unsaved, a paused task, and a task that waits for its checks, its review or its merge. Such a worker's place should be free for other work, with its files kept, and the worker should come back on the same files when there is work for it again, however long it was away.

## Scope

- In: freeing the pod place of every worker that has no work now: held, finished with unsaved work, paused, and waiting for checks, review, approval or merge; bringing the worker back on the same files, identity and conversation (resume, failed checks, asked changes, a conflict, or starting its session); discarding a kept worker without a pod; keeping since when a worker has had no pod and when it was last active.
- Out: deleting unsaved work by itself; archiving workers or removing their files after a time; changing the phase slots; a worker with an unanswered question to the user keeps its pod; relaxing certificate checks for any link (a returning daemon uses the re-enrolment of #3064); holding, resuming and run first themselves (#2956).

## Acceptance

- A held task's worker pod is gone within 60 seconds after its session stopped, and another start can use its place.
- A done worker with unsaved work stops taking a pod place within 60 seconds after its check; **Workers** still lists what is unsaved and offers Start session and Discard.
- A paused task's worker, and one whose task waits for its checks, review or merge, takes no pod place 60 seconds after it was parked.
- Phase slots behave as before: a task whose checks fail returns to implementation and gets a slot and its worker back before any new start gets a place; a task whose checks pass gets a slot in SHIP, also with no free pod place. An end-to-end test shows this.
- A worker brought back after more than its certificate's life continues the same conversation in the same workspace, with its uncommitted files.
- A come-back that finds no place or no node keeps the files and is tried again.
- A done worker with nothing unsaved has its pod and volume removed, as today.
- **Workers** shows since when a worker without a pod has had none and when it was last active.
- An end-to-end test covers hold, expiry, resume, and a kept worker giving its place to another start.

## Depends

#2956, #3064 (both merged)

## Context

- Earlier design notes: the research and second-milestone draft of the #2956 specification.
- jaro 2026-12-27: "when the worker is on hold/paused then his slot should become free" and "currently when worker reaches done phase the pod is left and slot is still occupied".
- jaro 2026-12-27: "also the CI -> when pr waits for CI build it should give the slot to other task. When CI build fails then it should go back to implement phase and get slot" and "when CI will be successfull then worker should get a slot at SHIP phase".

---
_Generated by [Claude Code](https://claude.ai/code)_

````
