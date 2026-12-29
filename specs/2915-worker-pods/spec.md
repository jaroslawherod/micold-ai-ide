# Feature Specification: Each worker runs in its own pod

**Feature Branch**: `claude/project-thread-91z7pj` (spec number = issue number)

**Created**: 2026-12-23

**Status**: Closed 2026-12-25 — shipped in PRs #2918 (design), #2924 (M1), #2975 (M2) and the close PR. Open: the visual pass on the
local stack (T047, quickstart C), which needs a person. tdd-verify says `FAIL`, because most tests were not written first
(tdd/verification.md)

**Input**: Issue #2915 (epic #2286), the worker half of #2460 that was cut on 2026-12-18: "Workers share a pod with a
coordinator or with each other, so one worker's build can starve the rest, and a default-sized coordinator pod has almost
no room for a worker. Each worker should run in a pod of its own with the worker limits of the daemon template."
jaro, 2026-12-23: "what is blocking us to run workers in dedicated pods?", "start work on it".

**Builds on**: #2689 and #2794 (daemon template, instances and the listener that makes their pods), #2460 (a pod per
coordinator), #2778 (coordinators, workers, queue), #2814 (board, phases, parked workers), #2816 (a worker's GitHub access).

## Terms

- **Worker**: a session that a coordinator started for one unit of work, with `start_task` or `create_worktree`.
- **Worker pod**: a pod made for one worker, with its own volume and its own daemon. Nobody else's session runs in it.
- **Unit**: the orchestrator's record of one worker's piece of work. **Closing** a unit ends it: the coordinator calls
  `close_unit`, or the runtime closes it (its item is done, by whatever route, or was rejected; FR-035).
- **Over**: a unit is over when it was closed, when its coordinator ended it with `delete_worktree`, or when its coordinator
  was removed. A unit that is `failed` or `stopped` for another reason (its restarts are used up, its session was ended) is
  **not** over: its coordinator still closes it.
- **Start**: all attempts to get one worker running, from the accepted call until the worker's session first runs or the
  start fails, finds no room or is cancelled.
- **Release**: remove a worker pod, its volume, its secrets and its daemon's registration.
- **Template**: the operator's recipe for daemon pods. It holds the limits of each role and the largest number of pods
  (its *places*), which coordinators, workers and daemons added by the owner share.
- **Room**: a free place in the template, and a cluster that can run one more pod of the size asked for.
- **Placed**: the cluster has given a pod a node to run on. A pod that is not placed waits for room; nothing has failed.
- **Unsaved work**: changed or untracked files (ignored files do not count), stashed changes, and commits that no remote
  has. A commit that was pushed once, or that is part of a merged pull request, is saved, also after its remote branch is
  deleted.
- **Kept pod**: a worker pod that stays after its unit is over because it holds unsaved work, or because that could not be read.

## Background: what exists today (verified in the tree, main e940dcf)

- **Only coordinators get pods.** The orchestrator makes instances of role `coordinator` alone
  (`crates/micold-daemon/src/orchestrator/provisioning/crd.rs`). The instance resource already has the role `worker` with a
  required parent instance, and the listener answers it `Unsupported`
  (`crates/micold-core/src/daemon_instance/reconcile.rs`, `spec.rs`).
- **A worker is placed on a daemon that already holds its project** (`start_flow.rs`, `candidates_for` in
  `coordinator_calls.rs`). Every linked daemon is offered, a coordinator's pod and another coordinator's pod included. The
  whole start runs inside the tool call.
- **Closing a unit only marks it done** (`messages.rs`, `merge_gate.rs`). The cleanup check of M10
  (`unit_supervision.rs`) has no caller in the product, and a worker's worktree stays.
- **Losing or removing a coordinator's pod loses its workers**, because they run in it (`coordinator_hooks.rs`,
  `stop_units_on`; `coordinator_runtime.rs`, `remove`). A removal asks nothing about unsaved work.
- **Default sizes** (`deploy/helm/micold/values.yaml`): coordinator 1 CPU and 2 GiB, worker 4 CPU and 6 GiB, a 5 GiB
  volume, 4 places for all roles together. The local stack (`deploy/environments/local/micold.yaml`): coordinator 8 GiB, because its
  workers run in it, worker 1 CPU and 2 GiB, 2 places.
- **Waiting for room counts as a failure today.** An instance held back by a full template, or whose pod no node can run, is
  shown as waiting by the listener (`reconcile.rs`: `TemplateFull`, `Unschedulable`), but the orchestrator's 120-second enrol
  clock runs all the while (`provisioning/crd.rs`), so a coordinator fails after three such waits.
- **Other ways a unit ends.** `delete_worktree` ends the session, removes the worktree and sets the unit `stopped`
  (`coordinator_calls.rs`); a worker whose restarts are used up is `failed` (`unit_supervision.rs`). Nothing checks for
  unsaved work.
- **Parked workers keep their workspace** (#2814 FR-031), so an item keeps its worker's daemon from its first start until its
  unit is closed, also while it waits for checks or for a review.

## Clarifications

### Session 2026-12-23

- Decision (jaro, 2026-12-18, recorded in #2460): orchestrator state MUST never be lost; daemon state MAY be lost. Worker
  pods may use volumes that are removed with the pod (permitted, not required). Effect: FR-022, FR-024, FR-026.
- Q: Which workers get a pod: every worker, only when the shared pods are full, or opt-in per coordinator? → A: every worker
  (jaro, decision card, 2026-12-23). Effect: FR-001, FR-002.
- Q: What happens when a coordinator is removed whose workers hold unsaved work? → A: that work is listed, the user confirms,
  and then every worker pod and its volume is released (jaro, decision card, 2026-12-23). Effect: US2.7, FR-020.
- Q: Does this feature raise the default number of places? → A: yes, from 4 to 10, and on the local stack from 2 to 4
  (decided in the run and told to jaro, who did not object). A parked worker keeps its pod until its unit is closed, so 4
  places would stop a default install at 3 items in all phases together. Effect: FR-016.
- Q: Ten places can be more than a cluster can run. Is a pod that waits for a node a failed attempt? → A: no, a full cluster
  is handled like a full template: the start waits, with the reason, and no attempt is spent. For a worker the waiting is
  done in the queue, for a coordinator in its start. Effect: FR-008, FR-013, FR-015.
- Q: A worker's daemon is in the user's lists like any other. May a user remove the worker's project from it? → A: no, it is
  refused as stopping or removing that daemon is. Removing a cloned project deletes its clone folder, so it would destroy
  unsaved work past the check of FR-017. Effect: FR-028.
  _(agent-resolved: docs/user-guide/web-client.md#Add a project by GitHub URL; issue #2915#Acceptance, unsaved work is
  reported and kept)_
- Q: When should a worker's pod be removed? → A: when the task is Done, also after a merge on GitHub. A worker waiting for checks
  or review keeps its pod and its conversation (jaro, decision card, 2026-12-24). Effect: US2.12, FR-035.
- Q: May a user start a session, add a project or make a worktree of their own on a worker's daemon? → A: no. A worker pod
  is made for one worker and goes with it, and so would the user's work. Effect: FR-028.
  _(agent-resolved: this spec#Terms, *Worker pod*; SC-002; issue #2915#Goal)_
- Q: May a project be deleted from the registry while a worker pod holds it? → A: no, the existing refusal for a project that
  is still on a daemon covers worker pods too. Effect: Edge Cases.
  _(agent-resolved: crates/micold-daemon/src/orchestrator/projects.rs#delete_project, `still_placed`)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A worker gets a pod of its own (Priority: P1)

A coordinator starts a task. The orchestrator gets a new pod with the template's worker limits, clones the project there, and
starts the worker. Its builds use that pod's CPU, memory and disk, and nothing of the coordinator's or of another worker's.

**Why this priority**: it is the feature. Without it, one build can stop a coordinator and all its workers.

**Independent Test**: on kind, a running coordinator starts two tasks; the cluster then has two more pods, each with the
worker limits, each with its project cloned and one worker session, and none of them in the coordinator's pod.

**Acceptance Scenarios**:

1. **Given** a running coordinator and room for a pod, **When** it starts a task, **Then** one new pod with the template's
   worker limits comes up, the project's repository is cloned in it, and the worker session runs there and receives the
   task's brief.
2. **Given** a coordinator with one running worker, **When** it starts a second task of the same project, **Then** the second
   worker runs in another new pod, and neither worker runs in a coordinator's pod.
3. **Given** a coordinator that started a task, **When** the pod is still coming up, **Then** the coordinator's call has
   already been answered, the item is in the phase it was started into (PLAN, or IMPLEMENT on the fast path) and shows that its
   worker is starting, and the coordinator gets one message when the worker runs.
4. **Given** two running workers, **When** one uses all the memory of its pod, **Then** only that worker is interrupted; the
   other worker and the coordinator go on.
5. **Given** a worker in its own pod, **When** it pushes, asks a question, reports pull requests or reports done, **Then** that
   works as for a worker in the coordinator's pod today, with the GitHub access of its own project only.
6. **Given** the provisioner is off, or its backend is `pod`, **When** a coordinator starts a worker, **Then** it is placed as
   today and no pod is made.
7. **Given** a PLAN limit of 1 and an item in PLAN whose worker is starting, **When** the coordinator starts a second item of
   that project, **Then** it is refused `no_capacity` naming PLAN: a starting item holds its slot.

---

### User Story 2 - A closed worker gives its pod back, and no work is lost (Priority: P1)

When a unit is closed its pod goes, so the next task can start. If the pod still holds work that exists nowhere else, it is
kept, and the user is told what is in it and decides.

**Why this priority**: pods that are never released fill the template after a few tasks, and releasing blindly destroys work.

**Independent Test**: on kind, close the unit of a worker whose commits are pushed: its pod and volume are gone within a
minute. Close one with a file that is not committed: the pod stays and the file is named; discard it: the pod goes.

**Acceptance Scenarios**:

1. **Given** an idle worker with no unsaved work, **When** its unit is closed, **Then** within 60 seconds its session has
   ended, and no pod, volume or secret of it remains.
2. **Given** an item whose pull request the board merges, **When** its unit closes by itself, **Then** the pod is released in
   the same way, also when GitHub deleted the branch on the merge.
3. **Given** a worker with an uncommitted file and a commit that was not pushed, **When** its unit is closed, **Then** the unit
   is done, the pod and volume stay, the coordinator gets one message, and the worker's row shows the file, the commit and
   that the pod is kept.
4. **Given** a kept pod, **When** the owner or an operator chooses to discard it and confirms the list of what is lost,
   **Then** it is released.
5. **Given** a kept pod, **When** the owner starts its worker's session again and has it commit and push the work, **Then** the
   pod is released within 60 seconds of the end of that turn, with no further action.
6. **Given** a unit closed while the worker's daemon cannot be reached, **When** the daemon is back, **Then** the check runs
   and the pod is released or kept by its result; until then the row shows that the work could not be checked.
7. **Given** a coordinator with a parked worker that holds a commit that was not pushed and one with nothing unsaved,
   **When** the user removes the coordinator, **Then** the user is shown the commit and its worker and nothing is released
   yet; **When** they confirm, **Then** the coordinator is removed and within 60 seconds no pod or volume of either worker is
   left; **When** they cancel instead, **Then** the coordinator and its workers go on as before.
8. **Given** a unit closed while its worker is in a turn that does not end, **When** 10 minutes have passed, **Then** the
   session is stopped, the check runs, and the pod is released or kept by its result.
9. **Given** a worker whose restarts are used up, so that its unit is `failed`, **When** nobody acts, **Then** its pod and
   files stay; **When** the coordinator closes the unit, **Then** the pod is released or kept as in scenarios 1 and 3.
10. **Given** a worker with an uncommitted file, **When** its coordinator calls `delete_worktree` for it, **Then** the
    worktree is not removed, the pod is kept, and the coordinator is told what is unsaved; with nothing unsaved the pod is
    released.
11. **Given** a kept pod whose work could not be read, **When** the owner discards it, **Then** the confirmation says that
    its content is unknown and may be lost, and after it the pod is released.
12. **Given** a worker whose item waits for its checks or its review, **When** nobody acts, **Then** its pod and its conversation
    stay; **When** somebody merges its pull request on GitHub, **Then** its unit is closed with no call of the coordinator, and
    the pod is released or kept as in scenarios 1 and 3.

---

### User Story 3 - A task waits when there is no room (Priority: P1)

The template or the cluster has no room for another pod. The task stays in the queue with the reason, and can start when a pod
is released.

**Why this priority**: with one pod per worker, "full" is a normal state, not an error.

**Independent Test**: on kind with a template of 3 places, one coordinator and three tasks: two workers run and the third task
stays queued with the reason; close one unit, and the third task's worker runs.

**Acceptance Scenarios**:

1. **Given** every place of the template is taken, **When** the coordinator starts a task, **Then** the call is refused
   `no_capacity` with a cause that says the limit of pods is reached, the task stays queued, and no pod is made.
2. **Given** a task that was refused for want of room, **When** a pod is released, **Then** the coordinator is told once within
   60 seconds that it can try again, and the start then succeeds.
3. **Given** a free place in the template but a cluster that has no node for the pod, **When** the coordinator starts a
   task, **Then** after 120 seconds the pod is released, the item is back in TODO at its old position with the cluster's
   reason in plain words, its slot is free, this counts as no failed attempt, and the coordinator is told that it can try
   again only 5 minutes later, or when the pod of a worker that has run is released before.
4. **Given** one free place, **When** two coordinators start a task at the same moment, **Then** one worker starts and the other
   call is refused `no_capacity`; there is never a pod above the limit.
5. **Given** a template full of workers, **When** a coordinator's own pod has to be replaced, **Then** the coordinator gets
   its place back before any worker starts.
6. **Given** a template full of workers, **When** the user creates a coordinator, **Then** it stays `starting` with the cause
   that no place is free, also after 10 minutes, and spends no attempt; **When** a worker's pod is released, **Then** it gets
   that place.
7. **Given** a coordinator whose pod has to be replaced while no node has room for it, **When** 10 minutes pass, **Then** it
   is still `recovering` with the cluster's reason, no attempt was spent and no worker pod was made meanwhile; **When** a
   node has room, **Then** it runs.
8. **Given** a task that was refused because of the waiting coordinator of scenario 7, and a free place in the template,
   **When** that coordinator runs or the user removes it, **Then** the coordinator of the task is told once within 60 seconds
   that it can try again.

---

### User Story 4 - A worker pod that does not come up is replaced, a bounded number of times (Priority: P2)

**Why this priority**: a wrong image or a broken node must not make pods forever, and must not leave a task that never starts
and never fails.

**Independent Test**: on kind with a template whose image never enrols, start a task: three pods are made and released one
after the other, then the start fails, the task shows the cause, and nothing is left in the cluster.

**Acceptance Scenarios**:

1. **Given** a worker pod that was placed and whose daemon does not enrol within the enrol bound (120 seconds by default),
   **When** the bound passes, **Then** that pod is released and a new attempt begins.
2. **Given** three failed attempts of one start, **When** the third fails, **Then** no further pod is made, the item is back
   in TODO at its old position, its slot is free, and it shows a plain cause (for example "the worker's machine did not come
   online within 120 seconds"), and the coordinator is told once.
3. **Given** a start that failed in this way, **When** nobody acts, **Then** it is not tried again: the slot and the place
   that it gave back, and room that frees later, are not announced for it. **When** the coordinator starts it again and is
   refused `no_capacity`, **Then** it is told as in US3.2.
4. **Given** a pod that is online but whose clone the git host refuses, **When** the refusal arrives, **Then** the start
   fails at once with that cause, without a second attempt, and the pod is released.
5. **Given** a worker that is still starting, **When** the user or the coordinator cancels its task, the coordinator closes
   its unit, or its coordinator is removed, **Then** the start stops, the item is `cancelled`, and nothing of the start
   remains within 60 seconds.

---

### User Story 5 - A worker survives a restart, and a lost one is reported (Priority: P2)

A worker's pod restarts: its files are there and its conversation goes on, however long the restart took. Only a worker whose
volume is gone is lost, and the coordinator hears about it once.

**Why this priority**: with a pod per worker, restarts happen more often (node drains, image rollouts), one worker at a time.

**Independent Test**: on kind, delete a worker's pod and keep its volume: an uncommitted file is still there and the same
conversation resumes. Delete the pod together with its volume: the worker shows `stopped` and the coordinator has one message.

**Acceptance Scenarios**:

1. **Given** a running worker with an uncommitted file, **When** its pod is deleted and comes back on its volume, **Then** the
   file is there, the same conversation is resumed, and no failed attempt is counted for the worker.
2. **Given** a running worker, **When** its pod and its volume are both gone, **Then** its unit is `stopped`, its board item is
   blocked with that cause, the coordinator gets one message that names the project and the branch and says that work
   that was not pushed is lost, and what is left of the pod is released.
3. **Given** a coordinator with two running workers, **When** the coordinator's own pod is lost and replaced, **Then** both
   workers go on in their pods without interruption, and the new coordinator session's briefing lists them as running.
4. **Given** worker pods that are running, starting and being released, **When** the orchestrator restarts, **Then** each
   running worker has one pod, each start and each release is finished, and no pod is left without a unit.
5. **Given** a change of the template's image, **When** it rolls out, **Then** workers are interrupted and resume in their pods
   as in scenario 1.
6. **Given** a running worker with an uncommitted file on a node that is drained, **When** its pod is back only after 10
   minutes, **Then** after 3 minutes the item was marked BLOCKED with the cause that the worker cannot be reached and the
   coordinator got one message, nothing was released, and now the file is there, the same conversation goes on and the mark
   is gone.
7. **Given** a worker that cannot be reached and whose volume exists, **When** the owner discards its pod after the
   confirmation that its content is unknown, **Then** the pod is released and the worker counts as lost, as in scenario 2.

---

### User Story 6 - The user sees where a worker stands (Priority: P2)

The coordinator's page shows that a worker is starting, why a task waits, and which pods are kept with what in them.

**Why this priority**: starting now takes minutes instead of seconds, and a kept pod needs a decision only the user can take.

**Independent Test**: in the web client against a backend with one starting, one waiting and one kept worker, each shows its
state and reason, and an owner can discard the kept one by keyboard alone.

**Acceptance Scenarios**:

1. **Given** a worker that is starting, **When** the user looks at the board, **Then** its item says so, and says which attempt
   it is from the second one on.
2. **Given** a kept pod, **When** the user opens the worker's row, **Then** it shows how many files, commits and stashes are
   unsaved and names them, and an owner or operator can discard them after a confirmation.
3. **Given** a viewer, **When** they open the same row, **Then** they see the state, have no discard action, and a discard sent
   past the page is refused.
4. **Given** the owner's list of daemons, **When** a worker pod's daemon is in it, **Then** it names the coordinator it
   belongs to, and stopping or removing it there is refused with a message that says closing the unit releases it.
5. **Given** a worker with an uncommitted file, **When** the owner removes the worker's project from its daemon, or starts a
   session of their own there, **Then** it is refused with a message that says why, and the file and the worker are
   untouched.

### Edge Cases

**Empty input**

- The project has no repository URL, so a new pod cannot clone it: the start is refused before a pod is made, and the cause
  says that the project needs a repository URL.
- The project's repository is empty (no commit): the start fails with the cause that there is no branch to start from, with no
  second attempt.
- A worker that never changed a file has no unsaved work: its pod is released on close.

**Failure**

- The listener is not running: the start waits, the task shows that cause, and no attempt is counted (as for a coordinator,
  #2689 FR-019).
- The template is missing, has no worker entry, is invalid, or keeps the volumes of removed pods (retention `keep`, refused for
  coordinators too, #2460 FR-007): the start fails at once with that cause, with no further attempt.
- The volume is full: the worker sees the failure of its own command, as today. No other worker is affected.
- A pod cannot be deleted: the release is tried again until it is done. The pod counts as taken until it is gone.
- The unsaved work cannot be read although the daemon is online: the pod is kept and shows that; it is never released on a
  guess.
- No node is ever big enough for a worker: each start ends with the cluster's reason and no failed attempt, the coordinator
  is told that it can try again less and less often (FR-014), and the item keeps showing the reason until the operator
  changes the size or the cluster.
- A pod waits for something other than room (its volume cannot be made, its image cannot be pulled): that is a failed
  attempt, not a wait.
- Running workers fill the cluster, not the template, while a coordinator's pod has to be replaced: no new worker pod is
  made, the coordinator shows the cluster's reason, and it gets the next room that is freed. No running worker is stopped for
  it.
- The AI CLI is not signed in on a new pod: the worker shows that it needs a sign-in, as a session does today, and its pod
  stays. The guide says to give the template a sign-in, because a sign-in by hand holds for one pod only.
- A closed worker is in the middle of a turn: it ends its turn first (as today, `close_unit`), for at most 10 minutes, then
  its session is stopped; the 60 seconds begin when the session has ended. `delete_worktree`, a discard and a coordinator's
  removal wait for no turn.

**Concurrency (Principle II)**

- Two starts of one task at once: one pod, one worker (#2778 FR-062).
- A unit is closed at the moment its worker pushes: the check reads the state after the session has ended.
- The user discards a kept pod while its last commit is being pushed: whichever finishes first counts, and the pod is released
  either way.
- A worker writes a file between the list that the user was shown and the confirmation of the coordinator's removal: a worker
  in a turn was on the list as still working, so it is covered. Another worker that now holds unsaved work and was not on the
  list makes the removal ask again, with the new list, before anything is released.
- A discard is confirmed at the moment an unreachable worker comes back: whichever is handled first counts. After the release
  the returning daemon is refused.
- A project leaves the coordinator's selection while its worker starts: the worker goes on (#2778 FR-010).
- A project is deleted from the registry while a worker pod holds it: refused, as for a project that is still on any daemon.
- An item returns from CI: its worker resumes in the pod it had, not in a new one.

**Life cycle**

- Workers that run in a coordinator's pod when the version with this feature is installed stay there until their units end.
- The provisioner is switched off while worker pods run: running workers go on, and new ones are placed as today. The pods of
  closed units are released when it is on again, and until then the list of daemons shows them.
- An unreachable worker pod is never replaced or released for being unreachable, whatever the install does with a
  coordinator's (setting `onUnlinked`), because its volume may hold the only copy of its work (FR-034).
- A coordinator without a pod of its own (its session was started by hand on an owner's daemon) starts a worker: the worker gets
  its own pod all the same.

**Browsers (Principle VI)**: the states and the discard action work the same in Chromium, Firefox and WebKit, at phone width, by
keyboard and with a screen reader.

## Requirements *(mandatory)*

### Functional Requirements

**Placement**

- **FR-001**: Where the orchestrator makes pods from a template (provisioner on, backend `crd`), every worker a coordinator
  starts MUST run in a new worker pod made for it, on every start path (`start_task` and `create_worktree`).
- **FR-002**: A worker MUST NOT be placed in a coordinator's pod, in another worker's pod or on a daemon the owner added,
  also when that is the only daemon with room.
- **FR-003**: A worker pod MUST have the CPU and memory requests and limits, the volume and the credentials that the template
  gives the worker role, and nothing a coordinator or a worker can choose.
- **FR-004**: Before the worker's session starts, every repository of its project that a worker may use (#2816) MUST be cloned
  in its pod and its branch and worktree made there. A project without a repository URL MUST be refused before a pod is made.
- **FR-005**: A worker in its own pod MUST have the same tools, GitHub access, git author and message delivery as a worker in a
  coordinator's pod has, and no access to another project's credentials or to its coordinator's state area.
- **FR-006**: With the provisioner off or its backend `pod`, placement, closing and removal MUST be as before this feature.

**Starting**

- **FR-007**: A call that starts a worker MUST be answered within 10 seconds, either refused or saying that the worker is
  starting. The coordinator MUST then get exactly one durable message: the worker runs, or the start failed and why. Until
  the worker runs, a call that needs its session MUST be refused with a cause that says it is starting.
- **FR-008**: During a start, a daemon that is not online within the enrol bound of the installation (default 120 seconds)
  after its pod was placed, a pod that failed, a pod that is not placed for another reason than room, and a clone that broke
  off or was not finished 10 minutes after the daemon came online MUST each count as one failed attempt. The pod is released
  before the next attempt begins. Time a pod waits for room MUST NOT count against the enrol bound. This and FR-013 hold for
  a start only: once a worker's session has run, a pod that fails, is not placed or is not online is handled by FR-022,
  FR-024 and FR-034 alone, and never released for it.
- **FR-009**: One start MUST make at most 3 failed attempts. After the third, or at once for a cause that a new pod cannot
  cure (the git host refuses the clone, the repository is empty, the template is missing or has no valid worker entry), it
  fails: the item is back in TODO (FR-032) with the cause in plain words, and a direct `create_worktree` leaves no unit.
- **FR-010**: A failed start MUST NOT start again by itself. It keeps its place between its attempts. After its end the task
  MUST NOT be named in a `capacity_free` event, whatever room frees: the coordinator was told why it failed (FR-007) and
  decides about another start. When that start is refused for want of room, the task waits for room like any other (FR-014).
- **FR-011**: Cancelling, closing or removing (US4.5) MUST be possible at every step of a start and MUST leave no pod, volume,
  secret, daemon registration or taken place in a phase. The coordinator cancels with `cancel_task`, an owner or operator on the
  board; the item is then `cancelled`, whichever of the three it was, because no work was done.
- **FR-032**: An item whose start is accepted MUST be in the phase it was started into (PLAN, or IMPLEMENT on the fast path)
  from that moment, marked as starting. It holds a slot of that phase and counts for the global cap as an item with a running
  worker does. When the start fails (FR-009) or finds no room in the cluster (FR-013), the item MUST go back to TODO at the
  queue position it had, free its slot, and show the cause. That return is no bounce, no rejection and no BLOCKED mark, and
  the item can be started again.

**Room**

- **FR-012**: A start with no free place in the template MUST be refused `no_capacity` within 10 seconds, with a cause that
  names the limit and its value, without making a pod. Starting, running, parked, unreachable, kept and not yet deleted pods
  all take a place, a coordinator's as well as a worker's.
- **FR-013**: During a start, a worker pod that the cluster has no room for (no node can take it, or a namespace quota
  refuses it) for as long as the enrol bound MUST be released, its item put back in TODO with the cluster's reason (a direct
  `create_worktree` leaves no unit), and no failed attempt counted. It is not left waiting in the cluster, because it would
  hold a place of the template and a slot of its phase for a time nobody knows.
- **FR-014**: A queued task that could be started now (#2814 FR-016), with a free place in the template and no hold of FR-015,
  MUST be told to its running coordinator within 60 seconds by the existing `capacity_free` event, whatever made the room (a pod
  released, a limit raised, a slot of a phase, the end of a hold), and also when that happened while the orchestrator was
  down. While an earlier `capacity_free` of that coordinator is not acknowledged, the 60 seconds run from its acknowledgement.
  The event is sent for a task once, and again only when the task could not be started for a time since, or when a start
  of it was refused for want of room or ended under FR-013. A task whose last start failed is left out (FR-010).
  An end under FR-013 MUST silence the event for every task for 5 minutes, because no other worker pod would fit either and
  the orchestrator cannot see when that changes. A further such end after that time silences it for twice as long, up to 60
  minutes; a worker pod that is placed begins the row anew. The silence delays the event and is no reason to send it again for
  a task that was told before. When the pod of a worker that has run is released, the silence ends at once.
- **FR-015**: A coordinator whose pod is being made or replaced MUST get a free place before any worker, the longest waiting
  coordinator first. While it has no free place, or its pod no room in the cluster, it MUST stay `starting` or `recovering`
  with that cause shown, spend no attempt however long it waits, and go on by itself when there is room; the user can remove
  it meanwhile. While a coordinator waits for a place, or one that is `recovering` waits for the cluster's room, no worker
  pod is made for a start: a new start is refused `no_capacity` with that cause, and a start under way makes no further
  attempt and ends as in FR-013, without the silence of FR-014. A newly created coordinator that waits for the cluster's
  room does not hold up the workers of the others.
- **FR-016**: The number of pods of a template MUST never exceed its limit, also with starts at the same moment and across an
  orchestrator restart. The default number of places MUST be 10 (4 before), and 8 on the local stack (2 before). A number an
  operator set stays as it is. A cluster that is smaller than its number of places is handled by FR-013 and FR-015. Pod sizes
  stay as they are (#2458).

**Releasing**

- **FR-017**: When a unit is closed (by `close_unit` or by the board), the runtime MUST end its session after the current
  turn, or stop it when that turn has not ended 10 minutes after the close, and then check its pod for unsaved work. Without
  unsaved work, the pod, its volume, its secrets and its daemon's registration MUST be gone within 60 seconds of the
  session's end.
- **FR-018**: A pod that this check finds with unsaved work, or whose work it cannot read, MUST be kept. The unit is done
  all the same. The coordinator MUST get one message, and the worker's row MUST list the unsaved files, commits and stashes
  (each list bounded, with the count of the rest) or say that the work could not be read. A pod whose work could not be read
  is checked once its daemon is online.
- **FR-019**: A kept pod MUST be checked again at least every 60 seconds while its daemon is online, and released when its
  work is saved and no turn runs in it. An owner or operator MUST be able to start the worker's session again in its kept
  pod, to save the work. An owner or operator MUST be able to discard it after a confirmation that lists what is lost or,
  when the work cannot be read, says that its content is unknown and may be lost; a coordinator can only ask for that
  confirmation, never give it; a worker and a viewer can do neither. A discard MUST be in the audit log with the user, the
  unit and what was lost.
- **FR-020**: Removing a coordinator MUST release the pods of all its workers: running, parked, starting and kept, also
  unreachable ones. Before anything is stopped or released, the user MUST be shown, within 10 seconds, each worker that
  holds unsaved work (with its files, commits and stashes), whose work cannot be read, or that is in a turn, and MUST
  confirm that this is lost. With no such worker nothing more is asked than today. If another worker has to be on that list
  when the user confirms, the user is asked again. After the confirmation FR-017 to FR-019 do not apply: no turn is waited
  for, no pod is checked or kept, everything is gone within 60 seconds (a pod that cannot be deleted as in *Edge Cases*),
  and the audit log names the user, the units and what was lost.
- **FR-021**: A pod whose unit is over, or that has no unit, MUST be found and handled by FR-017 to FR-020 after an
  orchestrator or listener restart, so that no worker pod stays for ever unseen; a removal or a discard that was confirmed
  is finished without a new check. A pod with no unit that holds unsaved work is shown in the owner's list of daemons and
  can be removed there.
- **FR-035**: The runtime MUST close the unit of every board item that ends as done, by whatever route: its own merge, a merge
  by a person on GitHub, or a report of success without a pull request. FR-017 to FR-019 then hold for its pod: the last turn
  ends first, and unsaved work keeps it. While its item is open, in CI and in REVIEW/SHIP too, the unit is not closed by this
  rule, and its pod and conversation stay. Items that end as failed or cancelled are not touched by it.
- **FR-033**: The pod of a unit that is `failed` or `stopped` but not over MUST stay, with its files, and take a place until
  the unit is over or its pod is lost (FR-024). `delete_worktree` for a worker in its own pod MUST end the session at once
  and check for unsaved work before any worktree is removed: without unsaved work the pod is released, otherwise the worktree
  stays and the pod is kept (FR-018, FR-019). The call is answered within 10 seconds, with the result or saying that the
  check goes on.

**Restart and loss**

- **FR-022**: A worker's files MUST survive a restart or a replacement of its pod while its volume exists, and its
  conversation MUST be resumed there. The volume lives as long as the unit's pod is wanted and goes with the release.
- **FR-023**: A restart that the worker did not cause (pod deleted, node drained, template rollout) MUST NOT count as a
  failure of the worker.
- **FR-024**: A worker MUST count as lost only when its work is gone: its instance no longer exists, its volume is gone or
  was replaced by an empty one, or a user discarded its pod (FR-034). Then, within 60 seconds of finding it, the unit is
  `stopped`, the board item is BLOCKED with that cause, the coordinator gets one message (US5.2), and what is left of the
  pod is released without a check. The worker is not started again by itself. When the unit is over, only the rest of its
  pod is released and its row says that the work is gone.
- **FR-034**: A worker whose session has run, of a unit that is not over, whose daemon stays unlinked longer than the
  installation's relink bound (default 180 seconds), or whose pod failed or is not placed again, while its volume exists
  MUST be reported once as unreachable: its item is BLOCKED with that cause and the coordinator gets one message. Its unit
  stays as it is and its pod and volume stay, however long. When the daemon is back, the conversation is resumed, the mark
  clears, the coordinator is told once, and no failed attempt is counted. An owner or operator MUST be able to discard the
  pod before that, with the confirmation of FR-019 for unknown content.
  *Amended by #2904:* a worker on a daemon without a pod of its own is marked unreachable too, once that daemon is offline for longer
  than 180 seconds (2904 FR-018).
- **FR-025**: Losing, replacing or restarting a coordinator's pod MUST NOT stop, restart or release its workers' pods. The
  new session's briefing MUST list them as running, and their questions and reports MUST reach it.
- **FR-026**: After an orchestrator restart, each running worker MUST have exactly one pod, and starts and releases that were
  under way MUST be finished, without counting the restart as a failed attempt.

**Showing it**

- **FR-027**: The board and the children list MUST show, live: starting (with the attempt from the second on), waiting for
  room with the cause, unreachable, and kept with its unsaved work. No tool result, message or answer names a daemon or a pod
  (#2778 FR-013); the owner's list of daemons is the one exception, and there a worker's daemon names its coordinator.
- **FR-028**: Stopping or removing a worker's daemon from the owner's list MUST be refused, naming the way to release it,
  while its unit is not over or its pod is kept. So MUST be, on that daemon, removing the worker's project, and starting a
  session, adding a project or making a worktree by hand, also when the request is sent past the page. The worker's own
  session can be ended (its pod then stays, FR-033) and started again as today, in a kept pod as FR-019 says.
- **FR-029**: Every new string MUST be a key in the client's `en` and `pl` catalogues, with plural forms for counts.

**Proof and documentation**

- **FR-030**: Every milestone MUST ship an end-to-end test on the kind stack that drives its behaviour through the backend
  API and would fail without the milestone. Together they cover SC-001 to SC-008.
- **FR-031**: The user guide (coordinators, provisioned daemons, installing on Kubernetes) and the coordinator skill MUST
  describe worker pods: how many places and how much memory an install needs for a number of workers, the sign-in, kept pods,
  and what is lost when a pod is lost.

### What changes from #2689, #2460, #2778 and #2814

These hold where the orchestrator makes pods from a template (FR-001). Elsewhere the old rules stay (FR-006).

| Rule | Now |
|---|---|
| #2689 FR-008, US2: a coordinator's workers run in its pod; a `worker` instance creates no pod and is `Unsupported` | A `worker` instance runs exactly one pod, and no worker runs in a coordinator's pod (FR-001, FR-002). The resource changes by additions only. The kind check "a worker instance gets no pod" is replaced. |
| #2689 FR-009, #2460 FR-005: the 120 seconds run from the instance's creation (#2689) or its first status (#2460), and passing them is a failed attempt | They run from the moment the pod is placed. Waiting for a place or for the cluster's room is no failed attempt, for a coordinator as for a worker (FR-008, FR-013, FR-015). |
| #2460 Clarifications, US1.3, FR-016: a worker runs in its coordinator's pod and adds no pod | Each worker adds one pod. The kind assertion "adds no pod" is replaced by "adds one pod, with the worker limits". |
| #2460 FR-008, FR-009, FR-011: units on a lost coordinator's pod are lost with it, and the briefing says that their worktrees are gone | Only workers placed there before this feature. The others go on and the briefing lists them as running (FR-025). |
| #2460 FR-008: `onUnlinked` decides whether an unlinked daemon is lost | For coordinators only. A worker is never lost for being unlinked (FR-034). |
| #2460 FR-007: removing a coordinator | It also releases its workers' pods, after a confirmation when work would be lost (FR-020). |
| #2778 FR-012: the least loaded existing daemon; reserved for 120 seconds; the next candidate on failure | A new pod for each worker; a failure is retried on a new pod, at most 3 attempts (FR-001, FR-009). |
| #2778 FR-014: `delete_worktree` ends the session and removes the worktree | It checks for unsaved work first and may keep the pod (FR-033). |
| #2778 FR-062: `start_task` places the task before it answers; `no_capacity` leaves it queued | It answers that the worker is starting; the result comes as a message. A full template is still refused at once; a full cluster shows later and puts the item back (FR-007, FR-012, FR-013). A task starts at most once per stay in TODO, as #2814 has it. |
| #2778 FR-065: `cancel` of a running task is refused `task_running` | Allowed while its worker is starting, for the user and with `cancel_task` for the coordinator (FR-011). |
| #2778 FR-068: coordinator removal ends the running units as `done` | Unchanged for workers that run; an item whose worker is starting is `cancelled` (FR-011). |
| #2778 FR-026, FR-076: a merged pull request does not make the unit `done`, only `close_unit` or the coordinator's removal does | The runtime closes the unit of an item that is done, also where workers have no pods of their own (FR-035). A unit without an item stays as it was: ready to close. |
| #2814 FR-006: the moves are exactly its table | Two more, only while the worker is starting: PLAN or IMPLEMENT to TODO when the start fails or finds no room (FR-032), and PLAN or IMPLEMENT to cancelled when it is cancelled, its unit is closed or its coordinator is removed (FR-011). |
| #2814 FR-016: `capacity_free` when a slot opens for a pull | Sent for a task that can be started and was not told so yet, instead of once per transition; a place in the template is part of "can be started". Not for a task whose last start failed (FR-010), not while FR-015 holds back worker pods, and not for 5 to 60 minutes after a start that found no room in the cluster (FR-014). |
| #2814 FR-031: parking frees the machine slot | It frees the slot of the start gate, but the pod stays and takes a place (FR-012). |
| #2814 FR-036: causes of BLOCKED | One more: the worker cannot be reached (FR-034). |

### Key Entities

- **Worker pod record** (orchestrator, durable): the unit it belongs to, the coordinator, the pod it wants, its state (starting,
  running, unreachable, releasing, kept, lost), the count of attempts and the last cause.
- **Unsaved work**: the files, commits and stashes read from a pod when its unit is over or its coordinator is to be removed,
  and when they were read; or that they could not be read.
- **Template**: gains nothing new for a worker; its worker entry, unused so far, now applies.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: On the kind end-to-end run with the image already on the node and a small repository, a started task has its
  worker running in its own pod, with the project cloned, within 180 seconds.
- **SC-002**: In every sample taken during the end-to-end runs, each worker pod holds one worker and no coordinator's pod
  holds a worker.
- **SC-003**: While one worker uses all of its pod's memory, the coordinator and a second worker each answer a message within
  30 seconds and neither is restarted.
- **SC-004**: After a close, a discard, a failed start, a loss or a coordinator's removal, nothing of the worker is left in
  the cluster within 60 seconds of the event that allows the release.
- **SC-005**: In tests with an uncommitted file, a commit that was not pushed, a stash and an unreachable daemon, 100% of the
  units that are closed or ended by `delete_worktree` keep their pod; with everything pushed or merged, 100% release it. In
  no test does a volume with unsaved work go without a user's confirmation.
- **SC-006**: A start on a template that never comes up makes exactly 3 pods and then fails with its cause. A start that
  waits for room, of a worker or a coordinator, spends none of its 3 attempts.
- **SC-007**: With the template full, a queued task's worker runs within 240 seconds after another unit is closed, and at no
  moment are there more pods than places.
- **SC-008**: After a worker's pod is deleted and its volume kept, its uncommitted file is unchanged and the same
  conversation goes on within 240 seconds, and also when the pod is held back for 10 minutes, then within 60 seconds of its
  daemon being online; after both are deleted, the coordinator has exactly one message about it within 300 seconds.
- **SC-009**: The end-to-end runs that existed for installs without the provisioner and with the backend `pod` pass unchanged.

## Out of scope

- Placement with the backend `pod` or the provisioner off (today's placement stays).
- Releasing the pod of a parked worker, shared build caches, and the sizes of pods and volumes (#2458).
- Setting namespace quotas. A quota the operator set is respected (FR-013).
- Starting a lost worker again on another pod without the coordinator (M19).
- Workers over several repositories, until #2816 allows them; FR-004 then covers them.
- Pods for sessions that a user starts by hand.
- The recovery problems of coordinators' pods themselves (#2873, #2820).

## Assumptions

- The enrol bound and the relink bound are the installation's existing settings for coordinators and apply to workers too.
  The limit of 3 attempts is the coordinators' (#2460 FR-005).
- A volume that is removed with the release is what jaro permitted for workers. A volume that goes with every pod restart
  would break the issue's acceptance "a restarted worker pod keeps its work", so it is not used.
- A project without a repository URL (from an old migration) can no longer have workers where this feature is on. It could,
  on the daemon that holds it; giving it a URL restores that.
- Ten minutes are enough for the last turn of a closed worker: its work is reported or merged by then. The bound is fixed,
  not a setting.
- A coordinator's pod gets no higher rank in the cluster than other pods, because that needs an object outside the namespace,
  which the chart does not create today. FR-015 can only hold back new worker pods; it moves no running one.
- A task that has no room waits in the queue, and its coordinator starts it when told (#2778 FR-062). The runtime starts no
  task by itself.
- A worker's 5 GiB default volume may be too small for a large build. Sizing is #2458; FR-031 documents the setting.

## Dependencies

- **#2816 M2 (PR #2880, open)** changes the same start path and adds repositories per worker. The plan decides the order;
  this feature must not take back what it adds.
- **#2873 and #2820 (open)**: the coordinator's kind run fails at its recovery steps, and a template rollout can leave a
  coordinator `failed`. FR-025 and US5.5 are tested beside them, so a fix or a clear separation of the test runs is needed
  before this feature's end-to-end result can be trusted.
- **Instance resource (#2689)**: a worker instance must name a parent instance today. A coordinator without a pod of its own
  has none, and a recovered coordinator has a new one, while its workers go on (FR-025). The plan must solve this without
  breaking #2689 FR-008 (additive changes only).
