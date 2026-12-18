# Feature Specification: Start gate and cap in the runtime (coordinators M4)

**Feature Branch**: `claude/project-thread-19fh7a`

**Created**: 2026-12-18

**Status**: Draft

**Input**: Issue #2449, M4 of epic #2286 (`specs/2286-coordinator/plan.md`): port `supervisor.sh cap` and `gate` (memory from the daemon's own cgroup, load, live count; a coordinator weighs one third of a worker) into a pure core function called by `create_session`. Test: 6 GiB limit, 1536 MiB reserve and per-unit gives 3 workers plus the coordinator; a refusal carries `no_capacity` (M23 code) and a reason.

## Clarifications

### Session 2026-12-18

- Q: Does the coordinator count against the worker cap? → A: Its weight (one third) is added on top: capacity is `3 * cap + 1` thirds, so 3 workers and one coordinator fit and a second coordinator does not. _(agent-resolved: the skill's "this session not counted")_
- Q: Default mode? → A: `warn`, as the role rows (spec 2416): every existing daemon keeps starting sessions for one release. _(agent-resolved)_
- Q: Unreadable figures? → A: Their check is skipped (a host without cgroup files, no load average); the script failed closed because it had no other source. _(agent-resolved)_
- Q: Which calls? → A: `create_session` and `create_worktree` when it also starts a session; `start_session` of an existing session is not gated. _(agent-resolved)_
- Q: The script? → A: `supervisor.sh cap` and `gate` stay until the queue and the coordinator skill stop calling them (M5, M20); the runtime is now the enforcing gate. Recorded as a follow-up. _(agent-resolved)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A full daemon refuses another session (Priority: P1)

**Acceptance Scenarios**:

1. **Given** `[session.start_gate] mode = "block"` and a daemon with little available memory, **When** an agent calls `create_session`, **Then** it is refused with code `no_capacity` and a reason naming the figures; nothing is created.
2. **Given** the default `warn` mode, **When** the same call is made, **Then** it goes through and the daemon logs the reason.
3. **Given** 3 live workers and a coordinator on a 6 GiB daemon, **When** one more worker starts, **Then** it is refused for the cap.

## Requirements *(mandatory)*

- **FR-001**: A pure core function `start_gate::decide(readings, settings, role)` returns admit or a refusal (cap, memory, load, in that order).
- **FR-002**: Cap is `max(1, (limit - reserve) / per_unit)` workers; a coordinator weighs one third and is added on top.
- **FR-003**: `[session.start_gate]`: `mode` (`warn` default, `block`), `reserve_mib`, `per_unit_mib` (1536), `min_available_mib` (default `max(1536, 15% of the limit)`), `max_load` (default the core count), read per request.
- **FR-004**: A blocked start fails `service_error` with code `no_capacity`, message `no_capacity: <reason>`.
- **FR-005**: The figures are the daemon's own cgroup sample, `/proc/loadavg` and its live AI CLI sessions.
- **FR-006**: The user guide documents the setting.

## Success Criteria *(mandatory)*

- **SC-001**: A core table test (6 GiB gives 3 workers plus the coordinator) and a daemon in-process test over the real tool server (refusal, nothing created; warn lets it through).
