# Feature Specification: Auto-start the next queued task when the board has room

**Feature Branch**: `task-5ad773fe`

**Created**: 2026-12-24

**Status**: Draft

**Input**: Issue #2910 "Auto-start the next queued task when the board has room (opt-in per project)"

## Clarifications

### Session 2026-12-24

- Q: Can the wait cap be switched off (0 or unlimited)? → A: No. The issue calls the cap "optional" with default 1, meaning the setting need not be configured; "off" is the auto-start setting. Range 1 to 100. _(agent-resolved: issue #2910 Scope)_
- Q: Is a task auto-started with no running coordinator? → A: No; the coordinator is notified and `start_task` is its call (FR-008). _(agent-resolved: specs/2910-auto-start-queued-task/spec.md#Edge Cases)_
- Q: Is a task whose start failed auto-started again? → A: Not until the coordinator starts or re-queues it, so a failing task cannot loop. _(agent-resolved: specs/2910-auto-start-queued-task/spec.md#Edge Cases)_
- Q: Cross-queue order for one project? → A: Earliest queue position first, ties by enqueue time; "queue order" in the issue is the existing position order. _(agent-resolved: issue #2910 Scope)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Work flows without a coordinator round trip (Priority: P1)

A project owner opts in to auto-start. When PLAN has room, the next startable TODO task of that project starts on its own, in queue order, exactly as if the coordinator had started it. Freed capacity no longer idles until the coordinator reacts.

**Why this priority**: This is the feature. Everything else bounds or reports it.

**Independent Test**: Enable auto-start on a project with two queued tasks and a free PLAN slot. The first task in queue order starts with no `start_task` call. The second also starts while PLAN has room, because planning is still under way on the first and only tasks that finished planning and wait for IMPLEMENT count toward the cap.

**Acceptance Scenarios**:

1. **Given** auto-start is on, PLAN has room and the project has startable queued tasks, **When** capacity frees or the board is re-evaluated, **Then** the first startable task in queue order starts and enters the phase `start_task` would put it in.
2. **Given** auto-start is off (the default), **When** capacity frees, **Then** no task starts without `start_task`, and the coordinator gets `capacity_free` as today.
3. **Given** auto-start is on and several tasks are queued, **When** PLAN has room for several, **Then** they start in queue order, never out of order.

---

### User Story 2 - Auto-start never breaks the board's rules (Priority: P1)

Auto-start respects everything `start_task` respects, and never piles up idle sessions.

**Why this priority**: An unsafe auto-start would break the guarantees the board gives today.

**Independent Test**: Queue a task with an unmet `after`, a blocked task, and a startable task, with PLAN at its limit in one run and the global cap reached in another. Only the startable task starts, and only when room exists.

**Acceptance Scenarios**:

1. **Given** the first queued task has an unmet `after`, **When** auto-start runs, **Then** it is skipped and the next startable task starts.
2. **Given** a queued task is blocked or held, **When** auto-start runs, **Then** it is skipped.
3. **Given** a start would exceed a phase limit or the global cap, **When** auto-start runs, **Then** nothing starts.
4. **Given** the wait cap is 1 and one task already finished planning and waits in PLAN for an IMPLEMENT slot, **When** auto-start runs, **Then** no further task starts.
5. **Given** the wait cap is raised to 3, **When** auto-start runs, **Then** up to 3 tasks may wait in PLAN without an IMPLEMENT slot.

---

### User Story 3 - The coordinator is told (Priority: P2)

For each auto-started task the coordinator gets an event and an inbox notice naming the task, so it stays aware of work it did not start.

**Why this priority**: Without it the coordinator's picture of the board goes stale. The work still flows.

**Independent Test**: Auto-start a task and read the coordinator's inbox. One notice names that task.

**Acceptance Scenarios**:

1. **Given** a task was auto-started, **When** the coordinator reads its events or inbox, **Then** a notice names the task and its project.
2. **Given** two tasks auto-start, **When** the coordinator reads its inbox, **Then** it has one notice per task.

---

### User Story 4 - Owner configures it in the board settings (Priority: P2)

The owner turns auto-start on or off and sets the wait cap in the project's board settings, next to the limits and rules, in the web UI and in the project's board configuration. `list_queue` shows both values with the other limits and rules.

**Why this priority**: The opt-in is useless if it cannot be set.

**Independent Test**: Open a project's board settings in the web UI, switch auto-start on, set the cap to 2, save and reload. Both values persist and `list_queue` shows them.

**Acceptance Scenarios**:

1. **Given** a project with no override, **When** the owner opens board settings, **Then** auto-start shows off and the cap shows 1.
2. **Given** the owner saves auto-start on and cap 2, **When** the settings reload, **Then** both values show and take effect on the next evaluation.
3. **Given** the owner enters a cap outside the allowed range, **When** saving, **Then** the change is refused with a message naming the allowed range, as for the other rules.

---

### Edge Cases

- No running coordinator owns the task: the task is not auto-started, since there is nobody to notify and `start_task` is the coordinator's call.
- Two evaluations race (capacity frees while a tick runs; several daemon sessions): a task starts once, and the limits and cap hold at every moment.
- The start fails after admission (worktree creation fails): the task returns to TODO, capacity is released, the coordinator is told, and the task is not auto-started again until the coordinator starts or re-queues it, so a failing task cannot loop.
- Several coordinators have queued tasks for the same project: each coordinator's queue keeps its own order, and across queues the task with the earliest queue position goes first, ties broken by earliest enqueue time. The limits, the global cap and the wait cap are shared by all of them.
- The setting is switched off while tasks are queued: nothing further starts automatically, and tasks already started are unaffected.
- A task's `after` dependency becomes ready later: the task is considered at the next evaluation.
- Fast-path tasks enter IMPLEMENT, not PLAN: they count against the IMPLEMENT limit and not against the PLAN wait cap.
- Empty queue, or no task of the project is startable: nothing happens and no notice is sent.
- Invalid stored values (cap out of range, wrong type) in a project's board file: reported like other invalid board settings, and defaults apply.
- Browser differences: the settings control uses the same form components as the neighbouring board settings, so it behaves the same in every supported browser.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: A project MUST have an auto-start setting, off by default, with the same override-or-default behaviour as the board's other rules.
- **FR-002**: A project MUST have a wait cap, the most tasks that may wait in PLAN for an IMPLEMENT slot (planning done, held only for lack of room in IMPLEMENT), 1 to 100, default 1.
- **FR-003**: With auto-start off, the system MUST start no task except through `start_task`, and every other board behaviour MUST be unchanged.
- **FR-004**: With auto-start on and room in PLAN, the system MUST start the first startable TODO task of that project in queue order, with the same effects as `start_task` (same phase entered, same worktree and first prompt).
- **FR-005**: A task MUST NOT be auto-started when it has an unmet `after`, is blocked or held, or when the start would exceed a phase limit or the global cap. Such a task is skipped and the next task is considered.
- **FR-006**: The number of tasks in PLAN that finished planning and wait only for an IMPLEMENT slot MUST NOT exceed the wait cap because of auto-start; auto-start starts no task while that count has reached the cap. Tasks still planning do not count.
- **FR-007**: The system MUST evaluate auto-start whenever capacity can have freed, a task became startable (enqueued, reordered, `after` met, unblocked), or the setting was turned on or the cap raised, and MUST start at most as many tasks as the limits and the cap allow.
- **FR-008**: The coordinator MUST receive an event and an inbox notice for each auto-started task, naming the task and its project.
- **FR-009**: The board's limits-and-rules views, including `list_queue`, MUST show both values.
- **FR-010**: The owner MUST be able to view and change both values in the project's board settings in the web UI. Out-of-range values MUST be refused with the allowed range.
- **FR-011**: The system MUST NOT change how `start_task`, `capacity_free`, stall handling or slot waits behave.
- **FR-012**: Orchestrator tests MUST cover queue order, phase limits, the global cap, `after` dependencies, blocked tasks, the wait cap and the default off.

### Key Entities

- **Auto-start setting**: per project, on or off, default off. It sits with the board rules.
- **Wait cap**: per project, a number 1 to 100, default 1.
- **Auto-start notice**: an event and inbox entry for the coordinator naming the started task and its project.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: With auto-start off, 100% of task starts come from `start_task`, and the board behaves as before.
- **SC-002**: With auto-start on, a freed PLAN slot with a startable task queued is filled within one board evaluation, with no coordinator action.
- **SC-003**: In every tested scenario, no phase limit, global cap or wait cap is exceeded, and no task with an unmet `after`, a block or a hold is started.
- **SC-004**: Every auto-started task yields exactly one coordinator notice.
- **SC-005**: An owner can find and change both settings in the board settings page in under one minute, and the values persist.

## Assumptions

- "Held" means a task the board will not start for a reason `start_task` already refuses; there is no new hold or pause state (out of scope).
- A task is auto-started only when a coordinator owns it and is running, because that coordinator is notified.
- The wait cap counts tasks in PLAN that finished planning and wait for an IMPLEMENT slot, not tasks still planning; a cap below 1 is not offered, since "off" is the auto-start setting.
- The setting is per project only. There is no install-wide default beyond "off".
- Queue order is the existing task position order.

## Out of Scope

- Changing `start_task`, `capacity_free`, stall handling or slot waits.
- A hold or pause state for queued tasks.
- Stall improvements (a separate task).
