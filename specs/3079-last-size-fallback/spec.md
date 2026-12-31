# Feature Specification: A worker waiting for room can go on at its last size

**Feature Branch**: `task-1f5e7c99` (spec number = issue number)

**Created**: 2026-12-30

**Status**: Closed 2026-12-31 — shipped in PRs #3265 (design), #3310, #3328, #3347

**Input**: Issue #3079 "A worker waiting for room for a larger pod can go on at its old size". After a confirmed memory
increase (2 GiB to 4 GiB), two workers that had to start again waited for room in the cluster and did no work, although
they could have run at the old size. Wanted: the user can let such a worker go on at its last size, and sees at the
confirmation of a larger size whether the cluster has room for it now.

**Changes**: #2996 FR-030 (see [What changes from earlier specs](#what-changes-from-earlier-specs)).

**Related**: #2915 (worker pods), #2968 (workers without a pod, places), #3110 and #3143 (requests and limits).

## Terms

- **Size**: the memory and the processor of a worker's pod, each with its request and its limit.
- **Request**: what the cluster keeps free for a pod. **Limit**: the most that the pod may use.
- **Value in force**: the size that a worker pod made now gets: the project's confirmed values, and the template's where
  the project has none.
- **Last size**: the size of the pod that the worker ran in last, as that pod had it on its node.
- **Asks for more**: a pod does so by a larger request, and by a larger limit only where a quota that refused it counts
  limits (#3110 FR-009).
- **Waiting for room**: the state of #2996 FR-030. The worker ran before, its next pod asks for more than its last one
  because of a confirmed value, and the cluster has had no room for that pod for longer than the relink bound (180
  seconds by default).
- **Go on at the last size**: the user's choice of this feature, for one worker.

## Clarifications

### Session 2026-12-30

- Q: Does a waiting worker also fall back to its last size by itself after a time? → A: No, only when a user chooses it.
  _(coordinator)_ The user confirmed the larger size, often because the worker had run out of memory at the old one. A
  fallback by itself would put it back there without anyone having decided so.
- Q: Does the choice also apply to a worker that is brought back after it was held, parked or finished (#2968) and finds
  no room? → A: No, only to the wait of #2996 FR-030. _(coordinator)_ The bring-back keeps the rules of #2968; the same
  choice there is a possible follow-up.
- Q: When does a pod "ask for more" than the last size? → A: By its requests, and by a limit only where the quota that
  refused it counts limits. _(agent-resolved: specs/3110-memory-request/spec.md#FR-009)_
- Q: What is compared for the answer about room when only a limit is raised? → A: The requests with the nodes, and the
  limits only with a quota that counts limits. _(agent-resolved: specs/3110-memory-request/spec.md#FR-009)_
- Q: What may the answer about room be read from? → A: Only from what is readable today, with no new right on the
  cluster; otherwise it is "not known". _(coordinator)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Let a waiting worker go on at its last size (Priority: P1)

A user confirmed 4 GiB for the workers of a project. A worker that had run out of memory at 2 GiB starts again for it,
and the cluster has no room. The user sees that it waits, for which size, and which size it had. They choose to go on at
the last size. The worker comes back with 2 GiB, with its files and its conversation, and works. The project's value
stays 4 GiB.

**Why this priority**: This is the problem of the issue: workers stand still although they could work.

**Independent Test**: Bring a worker into the wait for room, make the choice, and see it work again in a pod of its last
size while the project's value is unchanged.

**Acceptance Scenarios**:

1. **Given** a worker that waits for room for 4 GiB and had 2 GiB, **When** an owner or operator looks at it, **Then**
   they see both sizes and can let it go on at 2 GiB.
2. **Given** that worker, **When** the user makes the choice and the cluster has room for 2 GiB, **Then** the worker runs
   in a pod of its last size, with the same volume, files, uncommitted work and conversation.
3. **Given** the choice was made, **When** the user opens the project's worker settings, **Then** the value is still
   4 GiB, no change is listed, and a worker that starts now asks for 4 GiB.
4. **Given** two workers that wait, **When** the user makes the choice for one, **Then** the other goes on waiting.
5. **Given** the worker is back at its last size, **When** its coordinator reads its messages, **Then** it has one message
   that the worker is back, at which size, by a user's choice, and that the larger value waits for its next pod. The task
   is back in the phase that it had, and no failed attempt is counted.
6. **Given** a worker that waits, **When** nobody chooses anything, for however long, **Then** it goes on waiting for the
   larger size.
7. **Given** a viewer, **When** they look at the worker, **Then** they see the wait and the sizes but cannot choose.

---

### User Story 2 - The larger size comes back into use (Priority: P1)

The worker went on at 2 GiB. The user wants the larger size where it is possible: the choice was for now, and not a
lasting exception for this worker.

**Why this priority**: Without it the confirmed value would silently stop to count for this worker. And a worker that had
run out of memory would be started again at once for the larger value, and wait again.

**Independent Test**: After the choice, let the worker run and see that nothing starts it again. Then have its pod made
again, once with room for the larger size and once without.

**Acceptance Scenarios**:

1. **Given** a worker at its last size after the choice, which had run out of memory before it, **When** it goes on
   working, **Then** it is not started again for that earlier kill.
2. **Given** that worker, **When** its pod is made again for any reason and the cluster has room for the value in force,
   **Then** the new pod has the value in force.
3. **Given** that worker, not held, parked or finished, **When** its pod is made again and the cluster has no room for the value in force, **Then** it
   waits for room as in #2996 FR-030, and the user can choose again.
4. **Given** that worker, **When** it runs out of memory again at its last size, **Then** it starts again for the value in
   force, as #2996 FR-028 says.

---

### User Story 3 - See at the confirmation whether there is room (Priority: P2)

A coordinator proposes 4 GiB for a project's workers. On the proposal the user reads whether the cluster has room for it
now. With no room, they can still confirm, or decline with a note, or make room first.

**Why this priority**: It avoids the wait in the first place, but the way out of story 1 helps also without it.

**Independent Test**: Open a proposal for a larger size with room, without room, and where it cannot be told, and compare
what it says.

**Acceptance Scenarios**:

1. **Given** an open proposal for a larger size and a cluster that is known to have room, **When** the user reads the
   proposal, **Then** it says that there is room now. (No cluster is
   known to have room until a later change makes the free size readable, FR-021.)
2. **Given** a cluster that is known to have no room for it, **When** the user reads it, **Then** it says so, and that a
   worker that starts again for it would wait and can be let go on at its last size.
3. **Given** it cannot be told whether there is room, **When** the user reads it, **Then** it says that this is not known.
4. **Given** any of the three, **When** the user confirms, **Then** the value is confirmed as today.
5. **Given** a proposal for a smaller size, or for something other than a size, **When** the user reads it, **Then** it
   says nothing about room.

### Edge Cases

**Empty input**

- **The last size was never known** (a pod from before the size was recorded): it cannot be told that the next pod is larger,
  so the worker is reported as #2915 FR-034 has it, as today, and no choice is offered.
- **The last size cannot be read any more during the wait**: the worker goes on waiting, and says why there is no choice.
- **A worker that never ran** has no last size. A start without room goes back to TODO as today (#2915 FR-013).
- **A worker that is brought back after a hold, a park or its end (#2968) and finds no room**: it waits as today, and no
  choice is offered.
- **An installation where the orchestrator makes no worker pods**: no worker waits for room, so nothing is offered.

**Failure**

- **The cluster has no room for the last size either**: the choice stays, and the pod is placed when there is room for
  it. After the relink bound the worker is reported as #2915 FR-034 has it, as after a revert today. The user can still
  discard it.
- **The pod of the last size is placed, but fails or is evicted before the worker is back**: the choice still holds, and the
  pod that follows asks for the last size too. A failure is reported as #2915 FR-034 has it.
- **The cluster refuses to store the choice**: the user is told so, the worker goes on waiting, and the user can choose
  again. When it is not clear whether the cluster stored it, the choice stays and is carried out once the cluster takes it.
- **The orchestrator or the listener restarts after the choice**: the choice is not lost, and it is carried out once.
- **A part of the installation is older and does not know the choice**: where the choice cannot be stored, the user is told
  that it did not work, and the worker goes on waiting. Where it can be stored but is not yet carried out, during an update,
  the worker is shown as starting, and after the relink bound as #2915 FR-034 has it, until the update is complete. In
  neither case does it lose anything.

**Concurrency (Principle II)**

- **The larger pod finds room while the user chooses**: whichever is first counts. A larger pod that is already placed is
  not taken away, and the user is told that the worker has its room.
- **Two users choose for the same worker**: it is one choice; the second one changes nothing and is no error.
- **One user chooses and another discards the worker**: the discard counts.
- **The value in force changes after the choice, before the worker is back**: the choice stays while the value in force
  asks for more than the last size. When it no longer does, the value in force applies.
- **The value in force is lowered, but still above the last size, without a choice**: the worker goes on waiting, for the
  lower size, as today, and the choice is offered.
- **The value in force is lowered after the worker is back, but stays above the last size**: the worker is not started again
  for an earlier kill. Its next pod asks for the lower value.
- **An administrator lowered a limit below the last size meanwhile**: the pod gets the lowered limit (#2996, edge cases).
- **The task is put on hold, parked or closed after the choice, before the worker is back**: that counts, and the choice
  ends with it. The next pod, if any, asks for the value in force (#2968).
- **Several coordinators in one project**: the choice is for one worker and changes nothing for the others.

**Browser differences (Principle VI)**

- The choice and the line about room work the same in Chromium, Firefox and WebKit, at phone width, by keyboard and with a
  screen reader. A choice made in one window shows in the others without a reload.

## Requirements *(mandatory)*

### Functional Requirements

**The choice**

- **FR-001**: An owner or operator MUST be able to let a worker that waits for room go on at its last size, in the app, for
  that worker alone. It MUST need no change of the project's values.
- **FR-002**: A worker that waits for room MUST show the size that it waits for and its last size, and what the choice
  does: it goes on at the last size now, and the larger value waits for its next pod. When it was killed for want of
  memory at its last size, that MUST be said too.
- **FR-003**: A worker MUST NOT go on at its last size without a user's choice, however long it waits. No agent tool may
  make the choice, and words typed to a coordinator are no choice.
- **FR-004**: The choice MUST NOT be offered to viewers, to a worker in another state, or when the last size is not known.
  One that arrives all the same MUST be refused with the reason and change nothing.
- **FR-005**: The choice MUST be offered only in the wait of #2996 FR-030. A worker that is brought back after it was held,
  parked or finished and finds no room MUST wait by the rules of #2968, unchanged, without this choice.

**What the worker gets**

- **FR-006**: After the choice the worker's next pod MUST have the last size as a whole: memory and processor, request and
  limit. Everything else of the pod MUST be as for any new pod of this worker. A limit that an administrator lowered since
  MUST hold.
- **FR-007**: The volume, the files with everything unsaved, the conversation and the unit MUST stay, and the session MUST
  go on by itself. No failed attempt is counted.
- **FR-008**: The project's values, their list of changes and every other worker MUST stay as they are.
- **FR-009**: The choice MUST survive a restart of the orchestrator and of the listener, and MUST hold until the
  worker is back in a pod of the last size. It ends before that when a larger pod was already placed (FR-010), when the cluster refuses to store it, when the value in force no longer asks for more than the last size, or when the
  worker is held, parked, discarded or over.
- **FR-010**: The choice MUST be carried out at most once, also when it is made twice or by two users. It MUST NOT take
  away a larger pod that is already placed; the user is then told that the worker has its room.
- **FR-011**: When the cluster has no room for the last size within the relink bound, the worker MUST be reported as #2915
  FR-034 has it, and MUST still go on by itself once the pod is placed.

**After it**

- **FR-012**: Once the worker is back, each later pod of it MUST ask for the value in force at that moment. When that
  one finds no room, #2996 FR-030 holds again, with a new choice; for a worker that is brought back, #2968 holds (FR-005).
  A pod that replaces the worker's pod in the moment between its being back and the removal of the choice from the cluster
  may still have the last size.
- **FR-013**: A kill for want of memory from before the choice MUST NOT start the worker again while the memory limit in force
  is at most the one that was in force at the choice, also when it was lowered since and is still above the last size. It MUST count again,
  as #2996 FR-028 says, once a memory limit above the one at the choice is confirmed. A kill after the choice MUST count as FR-028 says.
  This MUST hold over a restart of the orchestrator and of the listener, also after the worker is back.
- **FR-014**: The worker's diagnostics MUST show the size that it runs with, and that a larger value waits for its next pod.

**Who is told**

- **FR-015**: When the worker is back, its coordinator MUST be told once, in the message that says so: the size, that a
  user chose it, and that the value in force waits for the next pod. The task MUST go back to the phase that it had. Until
  then the coordinator MUST read from its tools that the worker is on its way at its last size.
- **FR-016**: From the choice until the worker is back, the app MUST show in every open window that the worker starts at its
  last size, and no longer that it waits for the larger one.
- **FR-017**: The choice MUST be in the audit log, with the user, the worker, its project and both sizes.

**Room at the confirmation**

- **FR-018**: An open proposal that raises a worker's memory or processor, request or limit, MUST say whether the cluster
  has room for it now, as one of three answers: there is room, there is no room, or it is not known. No other proposal says
  anything about room.
- **FR-019**: When workers would start again for the proposal, the answer MUST be about those workers together, with the
  room that their old pods give back counted as free. Otherwise it MUST be about one more worker.
- **FR-020**: "There is room" MUST be said only when it is known for the nodes and for each quota that applies, and "there
  is no room" only when one of them is known to lack it: the requests against the nodes, and each quota against what it counts, requests or limits. What is missing or cannot be read MUST give "not known". The answer MUST be at most 60 seconds old when the
  proposal is opened, and MUST say that it holds for now: it reserves nothing.
- **FR-021**: The answer MUST be read only from what the installation may read today. It MUST NOT add a right on the cluster, no
  ClusterRole and no other one (#2689 FR-011). What these sources do not show MUST give "not known". A worker pod of the
  installation that finds no node now shows how much no node has free, and so can settle "there is no room" alone: room in
  a quota would not change it. The free size of the nodes and the quotas cannot be read, so "there is room" is not said
  until a later change makes them readable.
  **Decided limit (user, 2026-12-30)**: "no room" or "not known" is enough for the issue's "show whether the cluster has
  room for it now"; no new cluster right.
- **FR-022**: The answer MUST NOT stop, delay or change a confirmation, and MUST NOT need another step. A proposal whose
  answer is late or fails MUST be readable and answerable as before.

**Texts, documentation and tests**

- **FR-023**: Every new text MUST exist in English and Polish, and the new parts MUST follow the UI design rules.
- **FR-024**: The user guide MUST describe the wait, the choice, when the larger size applies again, that nothing falls
  back by itself, and the three answers about room. The coordinator's instructions and the guide to the agent tools MUST
  describe what the coordinator is told.
- **FR-025**: Tests of the resize step function MUST cover: the choice in the wait, the wait without a choice, no new start
  for an earlier kill, also after the value was lowered, a new start for a later kill and for a later larger value, the next pod with and without room, a last size without room, and a
  change of the value in force after the choice. A test on a cluster MUST show the size of the pod after the choice, the
  same volume, and the unchanged value of the project.

### What changes from earlier specs

| Rule | Now |
|---|---|
| #2996 FR-030: a worker whose larger pod finds no room waits until the pod is placed, a revert applies, or the user discards it | There is one more way out: a user lets it go on at its last size, and the value stays (FR-001). Without that choice it waits as before (FR-003). The rest of FR-030 stays: the state, the cause, the one message, and that a revert applies at once. |
| #2996 FR-027: every worker pod made after a confirmation has the values in force | Not a pod that a user chose at the last size, until the worker is back (FR-006, FR-009). Each later one has them (FR-012). |
| #2996 FR-028: a worker killed for want of memory under a smaller limit than the value in force starts again with that value | Not for a kill from before the choice, until a limit above the one at the choice is confirmed (FR-013). Unchanged for a later kill and a later raise. |
| #2996 FR-038, #2689 FR-005: an instance holds no value of its pod | Still so. It may hold that its next pod takes the last size, but never a size (FR-006). |
| #2996 FR-037: configuration reaches workers only through the custom resources | Unchanged; the choice goes the same way. *Choice for the plan*: how. |

### Key Entities

- **Choice of the last size**: for one worker; who made it and when, the last size, and the value in force at that moment.
  It is spent when the worker is back in a pod of the last size; the memory limit in force at the choice is kept
  for as long as FR-013 needs it.
- **Last size**: for each worker that ran; memory and processor, request and limit, of the pod that was last on a node.
- **Room answer**: for an open proposal of a larger size; room, no room or not known, and when it was found. Not stored as
  part of the proposal.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A user lets a waiting worker go on in at most 2 actions from the list of workers, without a visit to the
  project's settings.
- **SC-002**: With room for the last size, the worker works again in the same conversation within 240 seconds after the
  choice, and 100% of its uncommitted files are unchanged.
- **SC-003**: In every test, the project's value and its list of changes are the same before and after the choice.
- **SC-004**: In every test without a choice, 0 workers go on at their last size.
- **SC-005**: While no memory limit above the one at the choice is confirmed, the worker is started again 0 times for a kill from
  before the choice, and 100% of its pods after it is back ask for the value in force (but for the case in FR-012).
- **SC-006**: The coordinator gets exactly one message for a choice after which the worker is back within the relink bound.
- **SC-007**: In tests with a known free size and known quotas, 0 answers say that there is room when there is none, or the
  reverse.

## Assumptions

- The last size is already known for each worker whose pod the listener made, because #2996 compares the next pod with it.
- The choice removes nothing, so it needs no second confirmation.
- One message is enough for the coordinator. A message at the choice itself would wake it while there is nothing to do yet.
- The answer about room is a hint. The cluster can fill between the answer and the restart.
- There is no way to take the choice back. The larger size applies with the next pod, and until then the worker works.

## Out of Scope

- A fallback that happens by itself, after a time or by a setting.
- Management of the cluster's capacity, and the places of workers (#2968).
- A size that the user picks for one worker. Only the last one is offered.
- The choice for a worker that is brought back and finds no room (#2968). It is a possible follow-up.
- A restart on demand of a worker at its last size, to get the larger one.
- The answer about room for a revert, for a start, or for a coordinator's pod.
