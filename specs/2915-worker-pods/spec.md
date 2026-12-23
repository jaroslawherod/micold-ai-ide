# Feature Specification: Each worker runs in its own pod

**Feature Branch**: `claude/project-thread-91z7pj` (spec number = issue number)

**Created**: 2026-12-23

**Status**: Draft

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
  `close_unit`, the board closes it (its item is merged or rejected, or its worker reported success without a pull request),
  or its coordinator is removed.
- **Release**: remove a worker pod, its volume, its secrets and its daemon's registration.
- **Template**: the operator's recipe for daemon pods. It holds the limits of each role and the largest number of pods
  (its *places*), which coordinators, workers and daemons added by the owner share.
- **Room**: a free place in the template, and a cluster that can run one more pod of the worker's size.
- **Unsaved work**: changed or untracked files (ignored files do not count), stashed changes, and commits that no remote
  has. A commit that was pushed once, or that is part of a merged pull request, is saved, also after its remote branch is
  deleted.
- **Kept pod**: a worker pod that outlives its closed unit because it holds unsaved work, or because that could not be read.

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
  volume, 4 places for all roles together. The local stack (`ci/overlays/local.yaml`): coordinator 8 GiB, because its
  workers run in it, worker 1 CPU and 2 GiB, 2 places.
- **Parked workers keep their workspace** (#2814 FR-031), so an item keeps its worker's daemon from its first start until its
  unit is closed, also while it waits for checks or for a review.

## Clarifications

### Session 2026-12-23

- Decision (jaro, 2026-12-18, recorded in #2460): orchestrator state MUST never be lost; daemon state MAY be lost. Worker
  pods may use volumes that are removed with the pod (permitted, not required). Effect: FR-022, FR-024, FR-026.
- Q: Which workers get a pod? A decision card is open: every worker (recommended), only when the shared pods are full, or
  opt-in per coordinator. → A: assumed *every worker*, as the issue's scope says; see Assumptions. An answer other than this
  changes FR-001 and FR-002.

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
   already been answered, the task shows that its worker is starting, and the coordinator gets one message when the worker runs.
4. **Given** two running workers, **When** one uses all the memory of its pod, **Then** only that worker is interrupted; the
   other worker and the coordinator go on.
5. **Given** a worker in its own pod, **When** it pushes, asks a question, reports pull requests or reports done, **Then** that
   works as for a worker in the coordinator's pod today, with the GitHub access of its own project only.
6. **Given** the provisioner is off, or its backend is `pod`, **When** a coordinator starts a worker, **Then** it is placed as
   today and no pod is made.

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
7. **Given** a coordinator with running and parked workers, **When** the user removes it, **Then** its workers' pods are released
   with it. [NEEDS CLARIFICATION: when some of those pods hold unsaved work, does the removal (a) list that work and ask
   the user to confirm, then release every pod, or (b) go through and leave those pods kept, to be discarded one by one?
   Recommended: (a). A removed coordinator has no page left on which kept pods could be shown and discarded.]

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
3. **Given** a free place in the template but a cluster that cannot run the pod, **When** the coordinator starts a task,
   **Then** after the start bound the pod is released, the task is back in the queue with the cluster's reason in plain
   words, and this counts as no failed attempt.
4. **Given** one free place, **When** two coordinators start a task at the same moment, **Then** one worker starts and the other
   call is refused `no_capacity`; there is never a pod above the limit.
5. **Given** a template full of workers, **When** a coordinator's own pod has to be replaced, **Then** the coordinator gets
   its place back before any worker starts.

---

### User Story 4 - A worker pod that does not come up is replaced, a bounded number of times (Priority: P2)

**Why this priority**: a wrong image or a broken node must not make pods forever, and must not leave a task that never starts
and never fails.

**Independent Test**: on kind with a template whose image never enrols, start a task: three pods are made and released one
after the other, then the start fails, the task shows the cause, and nothing is left in the cluster.

**Acceptance Scenarios**:

1. **Given** a worker pod whose daemon does not enrol within the enrol bound (120 seconds by default), **When** the bound
   passes, **Then** that pod is released and a new attempt begins.
2. **Given** three failed attempts of one start, **When** the third fails, **Then** no further pod is made, the task is back in
   the queue with a plain cause (for example "the worker's machine did not come online within 120 seconds"), and the
   coordinator is told once.
3. **Given** a start that failed in this way, **When** nobody acts, **Then** it is not tried again: the place that its own
   pods gave back does not count as news of room for it.
4. **Given** a pod that is online but whose clone the git host refuses, **When** the refusal arrives, **Then** the start fails at
   once with that cause, without a second attempt, and the pod is released.
5. **Given** a worker that is still starting, **When** its task is cancelled, its unit is closed or its coordinator is
   removed, **Then** the start stops and nothing of it remains within 60 seconds.

---

### User Story 5 - A worker survives a restart, and a lost one is reported (Priority: P2)

A worker's pod restarts: its files are there and its conversation goes on. A pod that is lost for good ends its worker, and
the coordinator hears about it once.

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
4. **Given** worker pods that are running, starting and being released, **When** the orchestrator restarts, **Then** each running
   worker has one pod, each start and each release is finished, and no pod is left without a unit.
5. **Given** a change of the template's image, **When** it rolls out, **Then** workers are interrupted and resume in their pods
   as in scenario 1.

---

### User Story 6 - The user sees where a worker stands (Priority: P2)

The coordinator's page shows that a worker is starting, why a task waits, and which pods are kept with what in them.

**Why this priority**: starting now takes minutes instead of seconds, and a kept pod needs a decision only the user can take.

**Independent Test**: in the web client against a backend with one starting, one waiting and one kept worker, each shows its state
and reason, and an owner can discard the kept one by keyboard alone.

**Acceptance Scenarios**:

1. **Given** a worker that is starting, **When** the user looks at the board, **Then** its item says so, and says which attempt
   it is from the second one on.
2. **Given** a kept pod, **When** the user opens the worker's row, **Then** it shows how many files and commits are unsaved and
   names them, and an owner or operator can discard them after a confirmation.
3. **Given** a viewer, **When** they open the same row, **Then** they see the state, have no discard action, and a discard sent
   past the page is refused.
4. **Given** the owner's list of daemons, **When** a worker pod's daemon is in it, **Then** it names the coordinator it belongs to,
   and stopping or removing it there is refused with a message that says closing the unit releases it.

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
- The template is missing, has no worker entry or is invalid: the start fails at once with that cause, with no further attempt.
- The volume is full: the worker sees the failure of its own command, as today. No other worker is affected.
- A pod cannot be deleted: the release is tried again until it is done. The pod counts as taken until it is gone.
- The unsaved work cannot be read although the daemon is online: the pod is kept and shows that; it is never released on a guess.
- The AI CLI is not signed in on a new pod: the worker shows that it needs a sign-in, as a session does today, and its pod
  stays. The guide says to give the template a sign-in, because a sign-in by hand holds for one pod only.
- A closed worker is in the middle of a turn: it ends its turn first (as today, `close_unit`), then the 60 seconds begin.

**Concurrency (Principle II)**

- Two starts of one task at once: one pod, one worker (#2778 FR-062).
- A unit is closed at the moment its worker pushes: the check reads the state after the session has ended.
- The user discards a kept pod while its last commit is being pushed: whichever finishes first counts, and the pod is released
  either way.
- A project leaves the coordinator's selection while its worker starts: the worker goes on (#2778 FR-010).
- An item returns from CI: its worker resumes in the pod it had, not in a new one.

**Life cycle**

- Workers that run in a coordinator's pod when the version with this feature is installed stay there until their units end.
- The provisioner is switched off while worker pods run: running workers go on, and new ones are placed as today. The pods of
  closed units are released when it is on again, and until then the list of daemons shows them.
- On an install that waits for an unreachable pod instead of replacing it (the local stack), an unreachable worker pod counts as
  lost only when its volume or its instance is gone.
- A coordinator without a pod of its own (its session was started by hand on an owner's daemon) starts a worker: the worker gets
  its own pod all the same.

**Browsers (Principle VI)**: the states and the discard action work the same in Chromium, Firefox and WebKit, at phone width, by
keyboard and with a screen reader.

## Requirements *(mandatory)*

### Functional Requirements

**Placement**

- **FR-001**: Where the orchestrator makes pods from a template (provisioner on, backend `crd`), every worker a coordinator starts
  MUST run in a new worker pod made for it, on every start path (`start_task` and `create_worktree`).
- **FR-002**: A worker MUST NOT be placed in a coordinator's pod, in another worker's pod or on a daemon the owner added, also when
  that is the only daemon with room.
- **FR-003**: A worker pod MUST have the CPU and memory requests and limits, the volume and the credentials that the template gives
  the worker role, and nothing a coordinator or a worker can choose.
- **FR-004**: Before the worker's session starts, every repository of its project that a worker may use (#2816) MUST be cloned
  in its pod and its branch and worktree made there. A project without a repository URL MUST be refused before a pod is made.
- **FR-005**: A worker in its own pod MUST have the same tools, GitHub access, git author and message delivery as a worker in a
  coordinator's pod has, and no access to another project's credentials or to its coordinator's state area.
- **FR-006**: With the provisioner off or its backend `pod`, placement, closing and removal MUST be as before this feature.

**Starting**

- **FR-007**: A call that starts a worker MUST be answered within 10 seconds, either refused or saying that the worker is starting.
  The coordinator MUST then get exactly one durable message: the worker runs, or the start failed and why. Until the worker runs,
  a call that needs its session MUST be refused with a cause that says it is starting.
- **FR-008**: A daemon that is not online within the enrol bound of the installation (default 120 seconds), a pod that failed, and a
  clone that broke off or was not finished 10 minutes after the daemon came online MUST each count as one failed attempt. The pod
  is released before the next attempt begins.
- **FR-009**: One start MUST make at most 3 failed attempts. After the third, or at once for a cause that a new pod cannot cure (the
  git host refuses the clone, the repository is empty, the template is missing or has no valid worker entry), it fails: the task is back
  in the queue with the cause in plain words, and a direct `create_worktree` leaves no unit.
- **FR-010**: A failed start MUST NOT start again by itself, and the places its own attempts gave back MUST NOT be announced for that
  task.
- **FR-011**: Cancelling, closing or removing (US4.5) MUST be possible at every step of a start and MUST leave no pod, volume,
  secret, daemon registration or taken place in a phase.

**Room**

- **FR-012**: A start with no free place in the template MUST be refused `no_capacity` within 10 seconds, with a cause that names the
  limit and its value, without making a pod. Starting, running, parked, kept and not yet deleted pods all take a place.
- **FR-013**: A pod the cluster cannot place (no node with room, a namespace quota) by the end of the enrol bound MUST be released,
  the task put back in the queue with the cluster's reason, and no failed attempt counted.
- **FR-014**: When room frees that the orchestrator can see (a pod was released, the template's limit was raised), a running coordinator
  with a startable queued task MUST be told within 60 seconds by the existing `capacity_free` event, once per change. After a refusal
  under FR-013, whose end the orchestrator cannot see, it MUST be told 5 minutes later at the latest, and after each further one
  in a row at most twice as long, up to 60 minutes.
- **FR-015**: A coordinator whose pod is being made or replaced MUST get a free place before any worker, so that workers can never
  keep a coordinator from coming back.
- **FR-016**: The number of pods of a template MUST never exceed its limit, also with starts at the same moment and across an
  orchestrator restart. [NEEDS CLARIFICATION: does this feature raise the default number of places (4 for all roles; 2 on
  the local stack)? A parked worker keeps its pod until its unit is closed, so a default install stops at 3 items in all phases
  together, although the board's defaults allow 21, and the local stack at 1 item. Recommended: raise the default to 10 and
  the local stack to 4, and let FR-013 handle a cluster that is smaller than that. Pod sizes stay as they are (#2458).]

**Releasing**

- **FR-017**: When a unit is closed, in any of the ways in *Terms*, the runtime MUST end its session after the current turn and check its
  pod for unsaved work. Without unsaved work, the pod, its volume, its secrets and its daemon's registration MUST be gone within 60
  seconds of the session's end.
- **FR-018**: A pod with unsaved work, or whose work cannot be read, MUST be kept. The unit is done all the same. The coordinator MUST
  get one message, and the worker's row MUST list the unsaved files and commits (each list bounded, with the count of the rest).
- **FR-019**: A kept pod MUST be checked again at least every 60 seconds while its daemon is online, and released when its work is
  saved and no turn runs in it. An owner or operator MUST be able to start the worker's session again in its kept pod, to save the
  work. An owner or operator MUST be able to discard it after a confirmation that lists what is lost; a coordinator can only ask for
  that confirmation, never give it; a worker and a viewer can do neither. A discard MUST be in the audit log with the user, the unit
  and what was lost.
- **FR-020**: Removing a coordinator MUST release the pods of all its workers: running, parked, starting and kept (US2.7).
- **FR-021**: A pod whose unit is over, or that has no unit, MUST be found and handled by FR-017 to FR-020 after an orchestrator or
  listener restart, so that no worker pod stays for ever unseen. A pod with no unit that holds unsaved work is shown in the owner's
  list of daemons and can be removed there.

**Restart and loss**

- **FR-022**: A worker's files MUST survive a restart or a replacement of its pod while its volume exists, and its conversation MUST be
  resumed there. The volume lives as long as the unit's pod is wanted and goes with the release.
- **FR-023**: A restart that the worker did not cause (pod deleted, node drained, template rollout) MUST NOT count as a failure of the
  worker.
- **FR-024**: A worker pod MUST count as lost when its instance is gone or failed, when its volume was lost, or when its daemon stays
  unlinked longer than the installation's relink bound (default 180 seconds), unless the installation waits for unreachable pods. Then,
  within 60 seconds, the unit is `stopped`, the board item is blocked with that cause, the coordinator gets one message (US5.2), and
  what is left of the pod is released. The worker is not started again by itself.
- **FR-025**: Losing, replacing or restarting a coordinator's pod MUST NOT stop, restart or release its workers' pods. The new session's
  briefing MUST list them as running, and their questions and reports MUST reach it.
- **FR-026**: After an orchestrator restart, each running worker MUST have exactly one pod, and starts and releases that were under way
  MUST be finished, without counting the restart as a failed attempt.

**Showing it**

- **FR-027**: The board and the children list MUST show, live: starting (with the attempt from the second on), waiting for room with the
  cause, and kept with its unsaved work. No tool result, message or answer names a daemon or a pod (#2778 FR-013); the owner's
  list of daemons is the one exception, and there a worker's daemon names its coordinator.
- **FR-028**: Stopping or removing a worker's daemon from the owner's list MUST be refused, naming the way to release it, while its unit
  is not over or its pod is kept.
- **FR-029**: Every new string MUST be a key in the client's `en` and `pl` catalogues, with plural forms for counts.

**Proof and documentation**

- **FR-030**: Every milestone MUST ship an end-to-end test on the kind stack that drives its behaviour through the backend API and would
  fail without the milestone. Together they cover SC-001 to SC-008.
- **FR-031**: The user guide (coordinators, provisioned daemons, installing on Kubernetes) and the coordinator skill MUST describe worker
  pods: how many places and how much memory an install needs for a number of workers, the sign-in, kept pods, and what is lost
  when a pod is lost.

### Key Entities

- **Worker pod record** (orchestrator, durable): the unit it belongs to, the coordinator, the pod it wants, its state (starting,
  running, releasing, kept, lost), the count of attempts and the last cause.
- **Unsaved work**: the files and commits read from a pod when its unit closes, and when they were read.
- **Template**: gains nothing new for a worker; its worker entry, unused so far, now applies.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: On the kind end-to-end run with the image already on the node and a small repository, a started task has its worker
  running in its own pod, with the project cloned, within 180 seconds.
- **SC-002**: In every sample taken during the end-to-end runs, each worker pod holds one worker and no coordinator's pod holds a worker.
- **SC-003**: While one worker uses all of its pod's memory, the coordinator and a second worker each answer a message within 30 seconds
  and neither is restarted.
- **SC-004**: After a close, a discard, a failed start, a loss or a coordinator's removal, nothing of the worker is left in the cluster
  within 60 seconds of the event that allows the release.
- **SC-005**: In tests with an uncommitted file, a commit that was not pushed, a stash and an unreachable daemon, 100% of the closed
  units keep their pod; with everything pushed or merged, 100% release it.
- **SC-006**: A start on a template that never comes up makes exactly 3 pods and then fails with its cause.
- **SC-007**: With the template full, a queued task's worker runs within 240 seconds after another unit is closed, and at no
  moment are there more pods than places.
- **SC-008**: After a worker's pod is deleted and its volume kept, its uncommitted file is unchanged and the same conversation goes on
  within 240 seconds; after both are deleted, the coordinator has exactly one message about it within 300 seconds.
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

- **Every worker gets its own pod**, with no setting to share. jaro has a card open on this; the issue's scope and the
  recommendation say so.
- Enrol bound, relink bound and "wait for unreachable pods" are the installation's existing settings for coordinators and apply to workers
  too. The limit of 3 attempts is the coordinators' (#2460 FR-005).
- A volume that is removed with the release is what jaro permitted for workers. A volume that goes with every pod restart would break the
  issue's acceptance "a restarted worker pod keeps its work", so it is not used.
- A project without a repository URL (from an old migration) can no longer have workers where this feature is on. It could, on the
  daemon that holds it; giving it a URL restores that.
- A task that has no room waits in the queue, and its coordinator starts it when told (#2778 FR-062). The runtime starts no task by itself.
- A worker's 5 GiB default volume may be too small for a large build. Sizing is #2458; FR-031 documents the setting.

## Dependencies

- **#2816 M2 (PR #2880, open)** changes the same start path and adds repositories per worker. The plan decides the order; this feature must
  not take back what it adds.
- **#2873 and #2820 (open)**: the coordinator's kind run fails at its recovery steps, and a template rollout can leave a coordinator `failed`.
  FR-025 and US5.5 are tested beside them, so a fix or a clear separation of the test runs is needed before this feature's
  end-to-end result can be trusted.
- **Instance resource (#2689)**: a worker instance must name a parent instance today. A coordinator without a pod of its own has none, and a
  recovered coordinator has a new one, while its workers go on (FR-025). The plan must solve this without breaking #2689 FR-008
  (additive changes only).
