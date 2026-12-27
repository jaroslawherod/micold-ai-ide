# Feature Specification: A worker's open pull request is attached to its task

**Feature Branch**: `task-e2e67d1e`

**Created**: 2026-12-27

**Status**: Draft

**Input**: Issue #2900: "A worker's open PR is attached to its task, or the worker is warned at turn end. A task stays in IMPLEMENT holding a slot while its PR already runs CI because the worker did not call report_pr (task a9589af7, PR #2887: get_pr said "no monitored pull request"). The slot is wasted and the PR is unmonitored."

**Direction**: the issue allows two outcomes, attaching the pull request or warning the worker. The plan recorded for this task chose **attach**. The worker is not warned.

## Terms

- **Task**: an item of a coordinator's queue that a worker works on. It stands in one phase: PLAN, IMPLEMENT, CI, or REVIEW/SHIP. In IMPLEMENT it holds one of a limited number of slots.
- **Task's branch**: the branch the runtime started the task's worker on. It has the same name in every repository of the task.
- **Report**: the worker's `report_pr` call. It makes the runtime monitor the pull request, links it to the task, and moves the task to CI when CI has room.
- **Attach**: the runtime does, by itself, what a report of that pull request would have done.
- **Ready pull request**: an open pull request that is not a draft.
- **Monitored for a task**: the runtime reads the pull request's state and checks, and the pull request is linked to that task.
- **Only monitored**: monitored for a task because a lookup found it beside or as a draft (FR-002a), or because it could not be attached after it was found (FR-009, or the report was refused or failed), and since then neither reported nor attached. Whether it is still a draft does not matter.
- **Unfinished turn end**: the worker's turn is over, it has done nothing for 30 seconds, nothing was sent to it in that time, it has no question open, and its task still needs it. It is the moment at which the coordinator is told today that "a worker ended its turn with its task unfinished" (the *idle notice*).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A forgotten report no longer keeps the slot (Priority: P1)

A worker opens a pull request on its task's branch and ends its turn without reporting it. The runtime finds the pull request, attaches it and moves the task on, so the slot in IMPLEMENT is free for other work and the coordinator can read the pull request.

**Why this priority**: this is the whole problem of the issue: a wasted slot and a pull request nobody watches.

**Independent Test**: with a fake GitHub that holds one open pull request on a task's branch, let the worker end its turn without a report. Check the task's phase, the free slot and the coordinator's `get_pr`.

**Acceptance Scenarios**:

1. **Given** a task in IMPLEMENT with no monitored open pull request, one ready pull request on its branch, and room in CI, **When** the worker's turn ends unfinished, **Then** the pull request is monitored for the task, the task is in CI, and its slot in IMPLEMENT is free, without any call by the worker or the coordinator.
2. **Given** scenario 1 happened, **When** the coordinator calls `get_pr` for that pull request, **Then** the answer holds its state, checks and the linked worker, and is not `unknown_pr` ("no monitored pull request matches").
3. **Given** scenario 1 happened, **When** the pull request's checks fail, **Then** the task returns to IMPLEMENT and the worker gets the same `returned` event as after a report of its own.
4. **Given** scenario 1 but no room in CI, **When** the turn ends unfinished, **Then** the pull request is monitored, and the task waits for room in CI exactly as after a report.
5. **Given** scenario 1 happened, **Then** the coordinator gets no idle notice for that turn end, and the worker gets no new kind of message.
6. **Given** a task in IMPLEMENT whose earlier pull request was closed unmerged, with a newer ready pull request on its branch that was not reported, **When** the turn ends unfinished, **Then** the newer one is attached.
7. **Given** a task in IMPLEMENT whose only open pull request on its branch is a draft that was not reported, **When** the turn ends unfinished, **Then** the draft is monitored for the task and `get_pr` answers with its state, but the task stays in IMPLEMENT, its worker is not stopped, nothing is merged or made ready for review, and the coordinator gets the idle notice as today.
8. **Given** scenario 7 happened, **When** the pull request was made ready for review and a later turn ends unfinished without a report, **Then** it is attached.

---

### User Story 2 - Nothing changes when there is nothing to attach (Priority: P1)

A worker ends its turn while its branch has no open pull request, or GitHub cannot be asked. Everything goes as it does today.

**Why this priority**: most turn ends are of this kind. A wrong attachment would stop a worker that still has work to do.

**Independent Test**: end turns with no pull request, with only a closed, merged or foreign one, without a token and with a failing GitHub. Compare the task's phase, the messages and the monitored pull requests with those of today.

**Acceptance Scenarios**:

1. **Given** a task whose branch has no open pull request, **When** the worker's turn ends unfinished, **Then** the task stays in IMPLEMENT, nothing is monitored, and the coordinator gets the idle notice as today.
2. **Given** the project has no usable GitHub token, or GitHub refuses, fails or does not answer in time, **When** the turn ends unfinished, **Then** the result is that of scenario 1 and no error reaches the worker or the coordinator.
3. **Given** the only open pull request with that branch name comes from a fork, or is on another branch, **When** the turn ends unfinished, **Then** it is not attached.
4. **Given** the worker reported its pull request in its turn, **When** the turn ends, **Then** GitHub is not asked for the branch and the result is that of the report alone.

---

### User Story 3 - A task that must not move is left alone (Priority: P2)

A task that is planned, held, paused, or waiting for an answer is not moved to CI because a pull request exists on its branch.

**Why this priority**: attaching stops the worker's session. At the wrong moment that would override the user or cut the worker off from an answer it waits for.

**Independent Test**: put an open pull request on the branch of a task in each of these states, end the turn, and check that neither the task nor the pull request changed.

**Acceptance Scenarios**:

1. **Given** a task in PLAN, on hold, or whose worker is parked, **When** its session is seen idle, **Then** GitHub is not asked and nothing is attached.
2. **Given** a worker that ended its turn with a question open, **When** no answer has come, **Then** nothing is attached; **When** it is answered and the worker's next turn ends unfinished, **Then** the pull request is attached.
3. **Given** a worker that stands at a permission prompt, whose turn was cut off by a restart, or that still runs a background agent, **When** it is observed, **Then** nothing is attached.

### Edge Cases

- **Several open pull requests on the branch in one repository**: the newest is attached, as the newest pull request of a repository decides for a task today.
- **A task with several repositories**: at one turn end each repository is asked, and every one that has an open pull request on the branch gets it attached. When one repository cannot be read, those found in the others are attached all the same.
- **A task with several repositories where one open pull request was reported already**: no lookup is made, so an unreported pull request in another repository stays as today. The worker reports it, or it is listed when the task is done.
- **A returned task**: a task that came back from CI still has its monitored open pull request, so no lookup is made. The worker must report again after its fix, as today.
- **A draft pull request**: a draft says that the work is not finished, and only a report says otherwise. It is monitored but the task does not move (User Story 1, scenarios 7 and 8). A draft that the worker reports is handled as today.
- **A task with several repositories where one of the pull requests found is a draft**: all of them are monitored and the task stays in IMPLEMENT, until a report or a later unfinished turn end at which none is a draft.
- **A ready pull request in a project that needs no approval**: once its checks are green it is merged by the project's own rule, as after a report. This is accepted: a ready pull request is offered for merging, and the project chose to merge without asking.
- **A background shell command of the worker still runs when its turn ends**: the runtime cannot see it, so the pull request is attached and the command ends with the session. Workers are already told never to end a turn while such a command runs.
- **The checks are already green or red when it is attached**: the task goes on as after a report in the same state.
- **The coordinator already watches the pull request without a task**: it is linked to the task.
- **Another coordinator watches the pull request**: it is not attached, and the idle notice is sent.
- **The worker works again, reports, or the task is held, closed or moved while GitHub is being asked**: the result of the lookup is dropped. The state at the time of attaching decides.
- **Many workers end their turns at once, or GitHub is slow**: the supervision of other workers is not delayed.
- **The orchestrator restarts after a turn ended**: the lookup may be made once more for that turn end. The pull request is still attached at most once.
- **The task's branch is the default branch of the repository**: nothing is attached.
- **The worker opened the pull request from a branch other than the task's**: it is not found; the task stays as today.
- **A worker without a task in a queue**: nothing is looked up, as today.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: When a turn of a worker ends unfinished (see Terms), its task is in IMPLEMENT and every open pull request monitored for the task, if there is any, is only monitored (see Terms), the runtime MUST look for an open pull request whose head is the task's branch in the same repository, in each repository of the task.
- **FR-002**: Of the pull requests found, only the newest per repository counts. When all of those are ready, the runtime MUST attach each of them. The outcome of attaching for the task's phase, its slot, its place in the wait for CI, its monitoring, its later events and the answers of `get_pr`, `list_prs` and `list_queue` MUST be the same as if the worker had reported that pull request at that moment.
- **FR-002a**: When one of those is a draft, the runtime MUST monitor all of them for the task and MUST NOT count any as reported: the task keeps its phase and slot, its worker keeps running, and no pull request is made ready for review or merged because of it.
- **FR-003**: An attachment MUST need no call by the worker, the coordinator or the user, and MUST NOT send the worker a message that a report would not have sent.
- **FR-004**: The runtime MUST look at most once per turn end within one run of the orchestrator, whatever the lookup finds. The next lookup for the task comes with its next unfinished turn end.
- **FR-005**: The runtime MUST NOT look up, attach or newly monitor anything for a task that is in another phase than IMPLEMENT, on hold, paused for a dependency, or whose worker is parked, has a question open, stands at a prompt, was cut off in its turn, or still runs a background agent.
- **FR-006**: The runtime MUST NOT attach or newly monitor a pull request that is closed or merged, comes from a fork, has another head branch, has the default branch of the repository as its head, or is monitored for another coordinator.
- **FR-007**: When no pull request is found, no token is usable, or the lookup fails or takes longer than 30 seconds, the task MUST stay as it is today, and the coordinator MUST get the idle notice as today, at most 30 seconds later than today. A failure MUST be recorded in the orchestrator's log with the task and the reason, without any secret.
- **FR-008**: When a pull request was attached, the coordinator MUST NOT get the idle notice for that turn end. When pull requests were only monitored (FR-002a), it MUST get it as FR-007 says.
- **FR-009**: The conditions of FR-001 and FR-005 MUST hold again at the moment of attaching or monitoring; otherwise the result of the lookup is dropped. A pull request MUST never be monitored twice for one coordinator, also when a report arrives at the same time.
- **FR-010**: A lookup MUST NOT delay the supervision, messages or reports of any other worker.
- **FR-011**: The lookup MUST use the GitHub access with which the runtime monitors pull requests of that repository today, and MUST NOT write to GitHub.
- **FR-012**: The user guide's description of the agent tools MUST say that an unreported open pull request on the task's branch is attached when the worker's turn ends, that a draft is only monitored, that a background command of the worker does not hold this up, and which cases are left as they are.

### Out of scope

- The instructions given to workers and coordinators (#2894): the worker is still told to call `report_pr`.
- Counts of full contexts (#2892), automatic compaction (#2891), the GitHub access of sessions (#2816), and the coordinator view (#2890).
- A warning to the worker about an unreported pull request.
- Noticing that a returned task was fixed and pushed without a new report.
- Finding pull requests on branches the runtime did not start the task on.

### Key Entities

- **Task**: its phase, its hold, its worker, its branch, its repositories, and whether and when its pull requests were reported.
- **Monitored pull request**: a repository and number watched for one coordinator, with links to the tasks' workers it belongs to.
- **Turn end**: one end of a worker's turn, with the time since when the worker has been idle. It is looked at once.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: With GitHub reachable and room in CI, a task whose worker opened a ready pull request on the task's branch and forgot to report it leaves IMPLEMENT within 2 minutes after the worker's turn ended, in 100% of the tested cases. No tested task whose pull request is an unreported draft leaves IMPLEMENT by itself.
- **SC-002**: For every pull request attached or monitored by a lookup in the tests, `get_pr` answers with its state and never with "no monitored pull request".
- **SC-003**: In every tested case of User Stories 2 and 3 in which nothing is attached, the task's phase, its monitored pull requests and the messages sent equal those without this feature.
- **SC-004**: A turn end causes at most one lookup per repository of the task, and none when the task has an open monitored pull request that is not only monitored (see Terms).

## Assumptions

- The worker opens its pull request from the branch the runtime started it on. The task of the issue did (PR #2887, head `task-a9589af7`).
- The 30 seconds of quiet that precede the idle notice are enough to tell an ended turn from a short pause, as they are for that notice today.
- A ready pull request on the branch at an unfinished turn end means that the worker's next step was to report it. A worker that has more to do keeps its pull request a draft. If it opened a ready one too early, the task goes on through CI and review, or the merge, as after an early report.
- Attaching while a question is open would stop the session that waits for the answer, so it waits for the next turn end (User Story 3). The task is monitored later, not never.
- The feature has no screen of its own: the board shows the task in its new phase as after a report.
