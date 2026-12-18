# Feature Specification: Daemon registry facts, minimal (coordinators M17 cut)

**Feature Branch**: `claude/project-thread-7i7ocp` (cloud thread; autopilot branch name does not apply)

**Created**: 2026-12-18

**Status**: Draft

**Input**: Issue #2452, M17 of epic #2286 (`specs/2286-coordinator/plan.md`, `mvp.md` row 10): each daemon reports over its orchestrator link its memory limit and available memory (its own cgroup), its live sessions weighted as in M4, its load, the projects it holds and its health; the orchestrator keeps them per daemon with a freshness time. M18 (daemon selection) reads them; this milestone only collects and stores them. Depends on M4 (#2449, merged, `micold-core` `start_gate.rs`).

## Clarifications

### Session 2026-12-18

- Q: What exists already? → A: The daemon samples its own cgroup (`micold-daemon/src/memory.rs`, `MemoryHub`) and pushes `DaemonMsg::Memory` over the link; the orchestrator keeps the last snapshot per daemon in memory (`Shared::note_memory`, `list.rs`) with no time. The registry holds link health per daemon (`Health::Online | Offline | NeedsUpdate`, `registry.rs`) and the heartbeat (`liveness.rs`) flips it on a silent link. The M4 gate (`start_gate.rs`) already weighs a worker 3 and a coordinator 1 (thirds) and derives the worker cap from the cgroup limit. M17 adds the missing facts (live sessions, load, projects) and the freshness time, and reuses all of this rather than re-implementing it. _(agent-resolved: code check)_
- Q: Where is the weighting done? → A: On the daemon, with the M4 constants (`start_gate::weight`, `worker_cap`) and the daemon's own `[session.start_gate]` settings, so the figures stay right when each daemon runs in its own pod with its own limit. The report carries the counts and the daemon's worker cap, not a verdict; the orchestrator never reads a daemon's settings. _(agent-resolved: issue "facts are per daemon")_
- Q: Who reports health? → A: Nobody on the wire: a daemon cannot report that its own link dropped. Health is the registry's link health, combined by the orchestrator with the age of the facts. _(agent-resolved)_
- Q: Persisted? → A: No. The facts are held in the orchestrator's memory, like the memory snapshot and Claude state they sit beside. A daemon pushes them again at once when it links, and a restarted orchestrator must not place on figures from before the restart; the freshness time makes a missing push visible. `db/registry.rs` is not touched. _(agent-resolved; recorded as a decision)_
- Q: How does an older daemon behave? → A: Facts are requested only from a daemon announcing the capability `daemon-facts/1`; one without it has no facts, which reads as unknown, never as healthy or as empty. _(agent-resolved: the `claude-state/1` pattern)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - The orchestrator knows each daemon's headroom (Priority: P1)

Each daemon tells the orchestrator how loaded it is, so that the daemon selection (M18) can place a unit on a daemon with room, and the cluster-wide live-unit cap can be summed over the daemons (`mvp.md`).

**Why this priority**: it is the whole milestone; M18 reads these facts.

**Independent Test**: in-process orchestrator test (`crates/micold-daemon/tests/orchestrator/ws_facts.rs`, beside `ws_units.rs`): two fake daemons link over the real WebSocket link with different facts; read each daemon's facts from the orchestrator.

**Acceptance Scenarios**:

1. **Given** two linked daemons with different limits, live sessions, loads and projects, **When** each reports, **Then** the orchestrator holds each daemon's own figures, each with the time the orchestrator received it, and neither overwrites the other.
2. **Given** a daemon that reported earlier, **When** it reports again with changed figures, **Then** the stored facts and their time are replaced.
3. **Given** a daemon that links (or relinks), **When** the link is confirmed, **Then** its facts arrive without waiting for the next periodic report.
4. **Given** a daemon holding 2 workers and 1 coordinator on a 6 GiB limit with the default gate, **When** it builds its report, **Then** the report says 2 live workers, 1 live coordinator, the daemon's worker cap (from `start_gate::worker_cap`), its limit and available memory, and the weighted use equals `2*3 + 1*1` thirds as in M4.
5. **Given** a daemon on a host without cgroup files, **When** it reports, **Then** the memory figures are absent (not zero) and the other facts are still stored.

### User Story 2 - A daemon that is gone, or silent, is not used (Priority: P1)

**Why this priority**: placement on a dead daemon is the failure M17 exists to prevent.

**Independent Test**: the same test: drop one fake daemon's link, and let one stop reporting while linked.

**Acceptance Scenarios**:

1. **Given** two daemons with stored facts, **When** one daemon's link drops, **Then** the orchestrator reports that daemon unhealthy (offline), keeps its last facts readable with their age, and still reports the other healthy.
2. **Given** a linked daemon whose last report is older than the freshness limit, **When** its facts are read, **Then** they read as stale and the daemon as unhealthy for placement, though its link is up.
3. **Given** a daemon without `daemon-facts/1`, **When** its facts are read, **Then** they read as unknown: no figures, not healthy for placement.
4. **Given** a daemon that is forgotten (removed from the registry), **When** its facts are read, **Then** none remain.
5. **Given** a daemon whose link dropped and came back, **When** it reports, **Then** it is healthy again with fresh facts.

### Edge Cases

- A report from a link whose daemon is not in the registry is ignored.
- A report with an impossible figure (available above limit, negative or non-finite load) is stored with the figure clamped or dropped, never rejected so that the daemon looks absent: `available` is capped at `limit`, a non-finite load is absent.
- A burst of reports (a daemon on a hot loop) is bounded by the daemon: it reports on change at most once per `FACTS_MIN_INTERVAL` and at least every `FACTS_INTERVAL`.
- A clock step on the orchestrator: the age is measured on the orchestrator's `Clock::now()` (an `Instant`), so a wall-clock step never changes it; the Unix `reported_at` is kept for display only.
- Daemons that share one pod limit are not summed by this milestone; each reports what its own cgroup says (the sum is M18's).
- No UI: browser differences (Principle VI) none.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: A render-free core type `DaemonFacts` holds: memory limit and available in MiB (both absent without cgroup files), live workers, live coordinators, the daemon's worker cap, the one-minute load and the core count (load absent when unreadable), and the projects it holds (their names).
- **FR-002**: The daemon builds `DaemonFacts` from the same sources as the M4 gate (the memory hub's snapshot, `/proc/loadavg`, its live sessions by role, its `[session.start_gate]`), through one shared function so the gate and the report cannot drift. The weights are `start_gate::WORKER_THIRDS` and `COORDINATOR_THIRDS`; nothing re-implements them.
- **FR-003**: A daemon announcing `daemon-facts/1` pushes `DaemonMsg::Facts` over its orchestrator link when the link is confirmed, then on change (at most once per `FACTS_MIN_INTERVAL`) and at least every `FACTS_INTERVAL`. The protocol version is bumped; `MIN_COMPATIBLE_PROTOCOL_VERSION` stays.
- **FR-004**: The orchestrator keeps, per daemon id, the last `DaemonFacts` and the time it received them (`reported_at`), in memory. A new report replaces both.
- **FR-005**: A read returns, per daemon, a view: facts or none, the age, the link health from the registry, and a single `placeable` flag that is true only when the link is `Online`, the daemon announced the capability and the facts are no older than `FACTS_STALE` (3 x `FACTS_INTERVAL`). A dropped link is therefore unhealthy at once (the registry's heartbeat flips it), and a silent but linked daemon turns unhealthy when its facts age out.
- **FR-006**: Forgetting a daemon removes its facts. A daemon relinking keeps nothing stale: its next report replaces them.
- **FR-007**: The weighted use of a view is computed from the counts with `start_gate::weight`, in thirds, as M4 does; `capacity` is `worker_cap * 3 + 1`. A reader never needs the daemon's settings.
- **FR-008**: The facts are per daemon and carry no figure about another daemon; the view type is internal to the orchestrator and has no agent-facing serialized form (no daemon id in any agent tool result, as in #2450 FR-009).
- **FR-009**: Acceptance (e2e, required by the project owner for every milestone): an in-process orchestrator test in `crates/micold-daemon/tests/orchestrator/ws_facts.rs`, with two fake daemons on the real link, would fail on `main` today and shows FR-004, FR-005 and FR-006 as User Stories 1 and 2 state them. A daemon-side test shows FR-002 (the report equals the gate's own readings for a daemon holding known sessions).

### Out of scope

Daemon selection, reservation and the cluster-wide cap sum (M18, mvp.md); showing the facts in the client API or a UI (the existing `DaemonDetail.memory` stays as is); persisting facts; per-pod build cache (P3 #2458); any change to the M4 gate's decisions or to open PR #2713.

### Key Entities

- **DaemonFacts**: the figures one daemon reports (FR-001).
- **StoredFacts**: `DaemonFacts` plus `reported_at`.
- **FactsView**: facts or none, age, link health, `placeable`.

## Success Criteria *(mandatory)*

- **SC-001**: With two fake daemons on the link, each daemon's facts are stored apart and refreshed by a later report (US1 scenarios 1 and 2).
- **SC-002**: After one fake daemon's link drops, its view is not placeable and the other's is; after it relinks and reports, it is placeable again (US2 scenarios 1 and 5).
- **SC-003**: A stale report, a daemon without the capability and a forgotten daemon each read as not placeable or absent, shown by tests (US2 scenarios 2 to 4).
- **SC-004**: The report a daemon builds equals the M4 gate's readings for the same sessions (FR-002).
