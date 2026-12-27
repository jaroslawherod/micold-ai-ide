# Feature Specification: A worker's unreported pull request is monitored, and the worker is told to report it

**Feature Branch**: `task-e2e67d1e`

**Created**: 2026-12-27, revised the same day after a decision of the user

**Status**: Draft

**Input**: Issue #2900: "A worker's open PR is attached to its task, or the worker is warned at turn end. A task stays in IMPLEMENT holding a slot while its PR already runs CI because the worker did not call report_pr (task a9589af7, PR #2887: get_pr said "no monitored pull request"). The slot is wasted and the PR is unmonitored."

**Direction**: the user decided: "attach a ready PR as monitor only. Never move the task or merge without report_pr." The worker is told at its turn's end that its ready pull request is unreported, so that the task does not sit in IMPLEMENT holding a slot.

## Terms

- **Task**: an item of a coordinator's queue that a worker works on. It stands in one phase: PLAN, IMPLEMENT, CI, or REVIEW/SHIP. In IMPLEMENT it holds one of a limited number of slots.
- **Task's branch**: the branch the runtime started the task's worker on. It has the same name in every repository of the task.
- **Report**: the worker's `report_pr` call, or another call that counts as one today (`report_done` naming the pull request, the coordinator's `watch_pr` for the task). It makes the runtime monitor the pull request, links it to the task, and moves the task to CI when CI has room.
- **Ready pull request**: an open pull request that is not a draft.
- **Monitored for a task**: the runtime reads the pull request's state and checks, and the pull request is linked to that task.
- **Only monitored**: monitored for a task because a lookup found it, and not reported since. Whether it is a draft does not matter.
- **Unfinished turn end**: the worker's turn is over, it has done nothing for 30 seconds, nothing was sent to it in that time, it has no question open, and its task still needs it. It is the moment at which the coordinator is told today that "a worker ended its turn with its task unfinished" (the *idle notice*).
- **Reminder**: the runtime's message to a worker that a ready pull request of its task is not reported and that it should call `report_pr`. It wakes the worker as other messages do.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A forgotten report is noticed (Priority: P1)

A worker opens a ready pull request on its task's branch and ends its turn without reporting it. The runtime finds the pull request, monitors it for the task and reminds the worker. The worker reports it, and the task goes on. The coordinator can read the pull request meanwhile.

**Why this priority**: this is the whole problem of the issue: a wasted slot and a pull request nobody watches.

**Independent Test**: with a fake GitHub that holds one open pull request on a task's branch, let the worker end its turn without a report. Check the coordinator's `get_pr`, the worker's inbox and the task's phase, then report and check the phase again.

**Acceptance Scenarios**:

1. **Given** a task in IMPLEMENT with no monitored open pull request and one ready pull request on its branch, **When** the worker's turn ends unfinished, **Then** the pull request is monitored for the task, the worker gets one reminder that names it and wakes it, and the task stays in IMPLEMENT.
2. **Given** scenario 1 happened, **When** the coordinator calls `get_pr` for that pull request, **Then** the answer holds its state, checks and the linked worker, and is not `unknown_pr` ("no monitored pull request matches").
3. **Given** scenario 1 happened, **When** the worker calls `report_pr`, **Then** everything goes as after a report today: the task moves to CI when it has room, and its slot is free.
4. **Given** scenario 1 happened and no report came, **When** the pull request's checks turn green or red, **Then** the task stays in IMPLEMENT, nothing is merged or made ready for review, and the worker gets no `returned` event.
5. **Given** scenario 1 happened, **When** the worker works on and a later turn ends unfinished without a report, **Then** it gets no second reminder for that pull request, and the coordinator gets the idle notice.
6. **Given** scenario 1 happened, **When** the worker does nothing for 30 seconds after the reminder, **Then** the coordinator gets the idle notice for that turn end.
7. **Given** a task in IMPLEMENT whose earlier pull request was closed unmerged, with a newer ready pull request on its branch that was not reported, **When** the turn ends unfinished, **Then** scenario 1 holds for the newer one.

---

### User Story 2 - A draft is monitored without a word to the worker (Priority: P1)

A worker keeps its pull request a draft because its work is not finished, and ends its turn. The coordinator can read the draft; the worker is not reminded.

**Why this priority**: a draft says that the work goes on. A reminder would push for a report that is too early.

**Independent Test**: as User Story 1, with a draft; then make it ready and end another turn.

**Acceptance Scenarios**:

1. **Given** a task in IMPLEMENT whose only open pull request on its branch is a draft that was not reported, **When** the turn ends unfinished, **Then** the draft is monitored for the task and `get_pr` answers with its state, the task stays in IMPLEMENT, nothing is merged or made ready for review, the worker gets no message, and the coordinator gets the idle notice.
2. **Given** scenario 1 happened, **When** the pull request was made ready for review and a later turn ends unfinished without a report, **Then** the worker gets one reminder.

---

### User Story 3 - Nothing changes where there is nothing to monitor (Priority: P1)

A worker ends its turn while its branch has no open pull request, GitHub cannot be asked, or its task is not at work in IMPLEMENT. Everything goes as it does today.

**Why this priority**: most turn ends are of this kind. A needless message would wake a worker that waits for something else.

**Independent Test**: end turns with no pull request, with only a closed, merged or foreign one, without a token, with a failing GitHub, and in each of the excluded states. Compare the task's phase, the messages and the monitored pull requests with those of today.

**Acceptance Scenarios**:

1. **Given** a task whose branch has no open pull request, **When** the worker's turn ends unfinished, **Then** the task stays in IMPLEMENT, nothing is monitored, the worker gets no message, and the coordinator gets the idle notice.
2. **Given** the project has no usable GitHub token, or GitHub refuses, fails or does not answer in time, **When** the turn ends unfinished, **Then** the result is that of scenario 1 and no error reaches the worker or the coordinator.
3. **Given** the only open pull request with that branch name comes from a fork, or is on another branch, **When** the turn ends unfinished, **Then** the result is that of scenario 1.
4. **Given** the worker reported its pull request in its turn, **When** the turn ends, **Then** GitHub is not asked for the branch and the result is that of the report alone.
5. **Given** a task in PLAN, on hold, or whose worker is parked, **When** its session is seen idle, **Then** GitHub is not asked, and nothing is monitored or sent.
6. **Given** a worker that ended its turn with a question open, stands at a permission prompt, was cut off in its turn by a restart, or still runs a background agent, **When** it is observed, **Then** GitHub is not asked, and nothing is monitored or sent.

### Edge Cases

- **Several open pull requests on the branch in one repository**: the newest counts, as the newest pull request of a repository decides for a task today.
- **A task with several repositories**: at one turn end each repository is asked, and each pull request found is handled by itself: monitored, and the worker reminded when it is ready. When one repository cannot be read, those found in the others are handled all the same. The worker, not the runtime, decides whether a ready one is reported while another is a draft.
- **A task with several repositories where one open pull request was reported already**: no lookup is made, so an unreported pull request in another repository stays as today.
- **A returned task**: a task that came back from CI still has its reported open pull request, so no lookup is made. The worker must report again after its fix, as today.
- **A ready pull request whose work is not finished**: the reminder asks for a report only when the work is finished. A worker that goes on is not reminded again.
- **New commits after the reminder**: no second reminder; one pull request is reminded of once per worker, whatever its head.
- **A pull request closed and opened again**: it is the same pull request, so no second reminder. A new one gets its own.
- **The coordinator already watches the pull request without a task**: it is linked to the task, only monitored.
- **Another coordinator watches the pull request**: it is not linked and the worker is not reminded, as its report would be refused; the idle notice is sent.
- **An only monitored pull request is merged or closed by somebody**: the task does not move, as today for one that was not reported.
- **The worker works again, reports, or the task is held, closed or moved while GitHub is being asked**: the result of the lookup is dropped.
- **Many workers end their turns at once, or GitHub is slow**: the supervision of other workers is not delayed.
- **The orchestrator restarts after a turn ended**: the lookup may be made once more for that turn end. The pull request is still monitored once and the worker reminded once.
- **The task's branch is the default branch of the repository**: nothing is found.
- **The worker opened the pull request from a branch other than the task's**: it is not found; the task stays as today.
- **A worker without a task in a queue**: nothing is looked up, as today.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: When a turn of a worker ends unfinished (see Terms), its task is in IMPLEMENT and it has no open pull request that was reported, the runtime MUST look for an open pull request whose head is the task's branch in the same repository, in each repository of the task. Of those found, only the newest per repository counts.
- **FR-002**: The runtime MUST monitor each pull request found, ready or draft, for the task, so that `get_pr` and `list_prs` answer with it and its worker.
- **FR-003**: An only monitored pull request MUST NOT count as reported: because of it no task changes its phase, slot or place in a wait, no worker is stopped or gets a `returned` event, no pull request is made ready for review or merged, and whether a worker's unit is ready to close does not change.
- **FR-004**: When a pull request found is ready, the runtime MUST send the worker one reminder that names its repository and number and asks it to call `report_pr` when its work is finished. For a draft it MUST NOT send the worker anything.
- **FR-005**: The runtime MUST send at most one reminder per pull request and worker, whatever the number of turn ends, new commits or restarts of the orchestrator.
- **FR-006**: The runtime MUST look at most once per turn end within one run of the orchestrator, whatever the lookup finds.
- **FR-007**: The runtime MUST NOT look up, newly monitor or remind for a task that is in another phase than IMPLEMENT, on hold, paused for a dependency, or whose worker is parked, has a question open, stands at a prompt, was cut off in its turn, or still runs a background agent.
- **FR-008**: The runtime MUST NOT newly monitor or remind of a pull request that is closed or merged, comes from a fork, has another head branch, has the default branch of the repository as its head, or is monitored for another coordinator.
- **FR-009**: When no reminder was sent at a turn end, for whatever reason, the coordinator MUST get the idle notice as today, at most 30 seconds later than today. A failed lookup MUST be recorded in the orchestrator's log with the task and the reason, without any secret.
- **FR-010**: When a reminder was sent, the coordinator MUST get the idle notice for that turn end only if the worker still does nothing 30 seconds after it.
- **FR-011**: The conditions of FR-001 and FR-007 MUST hold again when the answer of GitHub is there; otherwise the result is dropped. A pull request MUST never be monitored twice for one coordinator, also when a report arrives at the same time.
- **FR-012**: A report of an only monitored pull request MUST have the result it has today for one that is not monitored yet.
- **FR-013**: A lookup MUST NOT delay the supervision, messages or reports of any other worker.
- **FR-014**: The lookup MUST use the GitHub access with which the runtime monitors pull requests of that repository today, and MUST NOT write to GitHub.
- **FR-015**: The user guide's description of the agent tools MUST say that an unreported open pull request on the task's branch is monitored when the worker's turn ends, that it never moves the task or is merged without a report, that the worker is reminded once of a ready one, and which cases are left as they are.

### Out of scope

- Moving a task, freeing its slot or merging without a report.
- The instructions given to workers and coordinators (#2894): the worker is still told to call `report_pr`.
- Counts of full contexts (#2892), automatic compaction (#2891), the GitHub access of sessions (#2816), and the coordinator view (#2890).
- Noticing that a returned task was fixed and pushed without a new report.
- Finding pull requests on branches the runtime did not start the task on.

### Key Entities

- **Task**: its phase, its hold, its worker, its branch, its repositories, and its reported pull requests.
- **Monitored pull request**: a repository and number watched for one coordinator, with links to the tasks' workers it belongs to. A link says whether the pull request was reported or is only monitored.
- **Turn end**: one end of a worker's turn, with the time since when the worker has been idle. It is looked at once.
- **Reminder**: a message to one worker about one pull request, sent once.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: With GitHub reachable, a worker that opened a ready pull request on the task's branch and forgot to report it has a reminder within 2 minutes after its turn ended, in 100% of the tested cases.
- **SC-002**: For every pull request found by a lookup in the tests, `get_pr` answers with its state and never with "no monitored pull request".
- **SC-003**: In no tested case does a task leave IMPLEMENT, or is a pull request merged or made ready for review, without a report.
- **SC-004**: However often a tested worker ignores a reminder, it gets one reminder for the pull request, and the coordinator gets the idle notice for every later unfinished turn end.
- **SC-005**: In every tested case of User Story 3 the task's phase, its monitored pull requests and the messages sent equal those without this feature.
- **SC-006**: A turn end causes at most one lookup per repository of the task, and none when the task has a reported open pull request.

## Assumptions

- The worker opens its pull request from the branch the runtime started it on. The task of the issue did (PR #2887, head `task-a9589af7`).
- The 30 seconds of quiet that precede the idle notice are enough to tell an ended turn from a short pause, as they are for that notice today.
- A reminded worker reports, or goes on with its work. One that does neither is the coordinator's to send on, for which the idle notice exists. Until then the slot stays taken, as the user prefers that to a move without a report.
- The feature has no screen of its own.
