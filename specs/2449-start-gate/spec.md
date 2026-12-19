# Feature Specification: Start gate and cap in the runtime (coordinators M4)

**Feature Branch**: `feat/2449_m4-start-gate-and-cap-in-the-runtime-2286`

**Created**: 2026-12-18

**Status**: Closed 2026-12-19 — shipped in PRs #2710, #2713, #2736, #2760 (default mode `warn` until M5 of #2286, D7)

**Input**: Issue #2449, M4 of epic #2286 (`specs/2286-coordinator/plan.md`): port `supervisor.sh cap` and `gate` (memory from the daemon's own cgroup, load, live count; a coordinator weighs one third of a worker) into a pure core function called by `create_session`. Test: 6 GiB limit, 1536 MiB reserve and per-unit gives 3 workers plus the coordinator; a refusal carries `no_capacity` (M23 code) and a reason.

## Clarifications

### Session 2026-12-18

- Q: Does the coordinator count against the worker cap? → A: Its weight (one third) is added on top: capacity is `3 * cap + 1` thirds, so 3 workers and one coordinator fit and a second coordinator does not. _(agent-resolved: the skill's "this session not counted")_
- Q: Default mode? → A: `block`. The script gate it replaces failed closed, so a `warn` default would drop the cap for every bot the day the script goes. The gate guards tool-created sessions only (`create_session`, `create_worktree` over the tool server), never a person starting one in the app. `warn` stays as the opt-out. _(agent-resolved; supersedes the first draft's `warn`)_ **Amended by owner decision D7 (2026-12-18): the default is `warn` until M5 of #2286 switches it to `block`.** With the script gate deleted and the default `warn`, nothing enforces the cap until M5; the owner accepted that.
- Q: Unreadable figures? → A: Their check is skipped (a host without cgroup files, no load average); the script failed closed because it had no other source. _(agent-resolved)_
- Q: Which calls? → A: `create_session` and `create_worktree` when it also starts a session; `start_session` of an existing session is not gated. _(agent-resolved)_
- Q: The script? → A: Deleted. `supervisor.sh cap` and `gate` (with their helpers and test cases) go; the callers move to the runtime: the coordinator skill reads the read-only tool `start_capacity`, `queue.sh pop` keeps its ledger-cap check (`running < cap`, the bot's own slots) and takes the capacity verdict from the caller (`--gate PASS|FAIL <reason>`), `bot-live.sh` drops its own gate probe. A script has no supported way to get the session's binding and bearer for the tool server, so the agent that holds the tool passes the verdict in. _(agent-resolved; supersedes the first draft's keep-the-script decision, issue criterion 2)_
- Q: What does the tool return? → A: `{mode, cap, live_workers, live_coordinators, free_workers, admit, reason}` from the same `decide` the refusal uses, so the answer and the refusal never differ. _(agent-resolved)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A full daemon refuses another session (Priority: P1)

**Why**: a daemon in a 6 GiB cgroup that starts too many agents is OOM-killed.

**Independent Test**: the daemon tool-server test `mcp_start_gate` and the core `start_gate` table.

**Acceptance Scenarios**:

1. **Given** `[session.start_gate] mode = "block"` and a daemon with little available memory, **When** an agent calls `create_session`, **Then** it is refused with code `no_capacity` and a reason naming the figures; nothing is created.
2. **Given** `mode = "warn"`, **When** the same call is made, **Then** it goes through and the daemon logs the reason. With no setting, the mode is `warn` until M5 of #2286 (D7); an explicit `block` refuses.
3. **Given** 3 live workers and a coordinator on a 6 GiB daemon, **When** one more worker starts, **Then** it is refused for the cap.

### User Story 2 - The scripts stop owning cap and gate (Priority: P1)

A coordinator needs the cap and the gate before it starts a unit. They come from the runtime, so a pod of its own gets its own answer.

**Independent Test**: `mcp_start_capacity` over the tool server, and the shell suites of the changed scripts.

**Acceptance Scenarios**:

1. **Given** the tool server, **When** an agent calls `start_capacity`, **Then** it gets the cap, the live counts, the free worker slots and `admit` with the reason of the refusal `create_session` would give; it creates nothing.
2. **Given** the repository, **When** `scripts/autopilot/supervisor.sh cap` or `gate` is run, **Then** it is an unknown command (exit 2), and no script, skill or test calls either.
3. **Given** `queue.sh pop <bot> --gate FAIL "<reason>"`, **When** a unit is ready, **Then** it is refused with that reason and the row stays `queued`; with `--gate PASS` it is marked `starting`.

### Edge Cases

- No readable cgroup limit (macOS, a bare host): there is no cap and no memory check; only the load check applies. No `/proc/loadavg`: the load check is skipped.
- Which sessions count: every live AI session of this daemon without a stored coordinator role counts as one worker, including the project-root bot, a session a person started in the app and sessions of other projects (they share the cgroup's memory). Nothing in production stores `Role::Coordinator` yet, so until it does the coordinator holds one worker slot and the third worker may be refused; the core table covers the weights. Storing the role is a follow-up. A person's own sessions use up slots; only tool-created starts are refused (Principle II).
- A unit that waits only on CI: its session is still live, so the runtime counts it; the queue's own slot count may be lower than the daemon's, and `create_session` is the final word (`no_capacity`: the coordinator puts the row back to `queued`).
- Two `create_session` calls at once: each reads the live count under the state lock it already takes, so the second sees the first's session; a start racing the sampler may read memory one sample old (the sampler interval bounds it).
- A limit under the reserve: the cap is 1, never 0.
- `start_capacity` with a missing or bad config: it uses the defaults, like the gate.
- A coordinator start: weighs one third, added on top of the worker cap; a second one is refused only when its third no longer fits (a full daemon).

## Out of scope

Dedicated per-pod limits (the gate already reads the cgroup it runs in), queue ordering (M5), the web client, gating `start_session` of an existing session.

## Requirements *(mandatory)*

- **FR-001**: One pure decision, made on the readings, settings and role alone, returns admit or a refusal checking cap, memory, load in that order.
- **FR-002**: Cap is `max(1, (limit - reserve) / per_unit)` workers; a coordinator weighs one third and is added on top.
- **FR-003**: `[session.start_gate]`: `mode` (`warn` default until M5 of #2286, D7; `block`), `reserve_mib`, `per_unit_mib` (1536), `min_available_mib` (default `max(1536, 15% of the limit)`), `max_load` (default the core count), read per request.
- **FR-004**: A blocked start fails `service_error` with code `no_capacity`, message `no_capacity: <reason>`.
- **FR-005**: The figures are the daemon's own cgroup sample, `/proc/loadavg` and its live AI CLI sessions.
- **FR-006**: The user guide documents the setting and the tool.
- **FR-007**: The same decision has a read-only view returning cap, live counts, free worker slots and the admit or refusal for a worker; the refusal of FR-004 and the view never disagree for the same readings.
- **FR-008**: A read-only tool `start_capacity` (no arguments, any caller) returns that view from the live readings of FR-005. It is not gated and creates nothing; it is in the policy table without a role restriction.
- **FR-009**: `supervisor.sh cap` and `gate`, their memory, load and core helpers and their cases in `scripts/tests/supervisor.test.sh` are deleted. `queue.py` takes the gate verdict from `queue.sh pop --gate`; `bot-live.sh` reports the gate only when `--gate` is given (else `n/a`); the coordinator skill (cap, gate, queue, status sections), `.claude/skills/coordinator/supervisor.md` (resource gate), `.claude/skills/speckit-autopilot/schemas/queue.yml` (its `about`) and `scripts/tests/supervisor.test.sh` lines that assert the skill names the script use or name `start_capacity`; stale mentions in `scripts/autopilot/preflight.sh` and `scripts/image-binaries.list` (the `uptime` need) are reworded; `uptime` itself stays required because the session probe still uses it. Helpers other scripts share (`scripts/lib/memory.sh`) stay.

## Success Criteria *(mandatory)*

- **SC-001**: A core table test (6 GiB gives 3 workers plus the coordinator) and a daemon in-process test over the real tool server (refusal, nothing created; warn lets it through).
- **SC-002**: a repository search for `supervisor.sh cap` or `gate` in `scripts`, `.claude` and `docs` (outside `docs/design` and `specs`) finds no call; `scripts/tests/supervisor.test.sh`, `autopilot-queue*.test.sh` and `autopilot-bot-live.test.sh` pass; a daemon test shows `start_capacity` agrees with a refusal.
