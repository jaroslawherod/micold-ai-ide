# Feature Specification: Daemon registry facts, minimal (coordinators M17 cut)

**Feature Branch**: `claude/project-thread-7i7ocp` (cloud thread; autopilot branch name does not apply)

**Created**: 2026-12-18

**Status**: Closed 2026-12-18 — shipped in PRs #2723, #2734 and the close PR

**Input**: Issue #2452, M17 of epic #2286 (`specs/2286-coordinator/plan.md`, `mvp.md` row 10): each daemon pushes over its orchestrator link its memory limit and available memory (its own cgroup), its live sessions by role, its load and the gate limits it resolved from its settings (the projects it holds are already in the registry, #1727); the orchestrator keeps them per daemon with a freshness time. M18 (daemon selection) reads them; this milestone only collects and stores them. Depends on M4 (#2449, merged, `micold-core` `start_gate.rs`).

## Clarifications

### Session 2026-12-18

- Q: What exists already? → A: The daemon samples its own cgroup (`micold-daemon/src/memory.rs`, `MemoryHub`) and broadcasts `DaemonMsg::Memory` to the clients of that daemon; the orchestrator sees it only inside a conversation it opened itself (`list.rs:271-279`, `watch.rs`), and keeps the last snapshot per daemon in memory (`Shared::note_memory`) with no time, for `DaemonDetail` only. Nothing is pushed on the link for it. The registry holds link health per daemon (`Health::Online | Offline | NeedsUpdate`) and a per-link `ended` flag, and it already stores and persists each daemon's `ProjectIdentity` set (#1727: `set_project_identities`, `daemons_with_identity`). The M4 gate (`start_gate.rs`) weighs a worker 3 and a coordinator 1 (thirds), derives the worker cap from the cgroup limit, and takes the memory floor and load limit from the daemon's `[session.start_gate]`. M17 adds the missing facts (live sessions by role, load, the resolved gate limits) and the freshness time, and reuses all of this. _(agent-resolved: code check)_
- Q: Where is the weighting done? → A: On the daemon, with the M4 constants and the daemon's own `[session.start_gate]` settings, so the figures stay right when each daemon runs in its own pod with its own limit. The report carries counts and resolved limits (worker cap, memory floor, load limit), not a verdict; the orchestrator never reads a daemon's settings. _(agent-resolved: issue "facts are per daemon")_
- Q: Who reports health? → A: Nobody on the wire: a daemon cannot report that its own link dropped. Health is the registry's link health, plus whether the confirmed link's transport is still up, plus the age of the facts. _(agent-resolved)_
- Q: Persisted? → A: No. Held in the orchestrator's memory beside the memory snapshot and Claude state; a daemon pushes at link confirm, and a restarted orchestrator must not place on figures from before the restart. Nothing under `db/` is touched. _(agent-resolved; decision D1)_
- Q: How is it carried? → A: Pushed by the daemon as a link-control frame `ClientMsg::DaemonFacts` (the daemon's control frames on the link are decoded as `ClientMsg`, `link.rs:inbound`; a frame the orchestrator does not know is `Inbound::Invalid` and ends the link). So a new daemon sends it only when the orchestrator's `LinkVerdict::Accepted.capabilities` lists `daemon-facts/1` (the `migration/1` pattern, `announce.rs`), and an older orchestrator never receives it. The daemon also announces `daemon-facts/1`; the orchestrator stores only from a daemon that announced it. A daemon without it has no facts, which reads as unknown, never as healthy or empty. _(agent-resolved: link.rs:958-975, announce.rs:140-145)_
- Q: Projects in the facts? → A: No. The registry already holds each daemon's `ProjectIdentity` set; M18 reads it with `daemons_with_identity`. `DaemonFacts` carries no project field. _(agent-resolved: registry.rs set_project_identities)_
- Q: Intervals? → A: `FACTS_MIN_INTERVAL` 1 s, `FACTS_INTERVAL` 10 s, `FACTS_STALE` 30 s (3 x interval). The daemon's timing is a parameter of its reporter so tests shorten it; the orchestrator measures age on the injected `Clock` (`orchestrator/mod.rs`), which tests advance. _(agent-resolved)_
- Q: Which memory does placement read? → A: The memory in `DaemonFacts`. `note_memory` and the `memories` map stay only for `DaemonDetail`; M17 does not merge them. _(agent-resolved)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - The orchestrator knows each daemon's headroom (Priority: P1)

Each daemon pushes to the orchestrator how loaded it is, so that the daemon selection (M18) can place a unit on a daemon with room, and the cluster-wide live-unit cap can be summed over the daemons (`mvp.md`).

**Why this priority**: it is the whole milestone; M18 reads these facts.

**Independent Test**: `crates/micold-daemon/tests/orchestrator/ws_facts.rs` (beside `ws_units.rs`): a REAL daemon (`LinkedDaemon`, real link task and `DaemonState`) and a fake one link to an in-process orchestrator; the test reads each daemon's facts through the test read surface (FR-008).

**Acceptance Scenarios**:

1. **Given** two linked daemons with different limits, live sessions and loads, **When** each reports, **Then** the orchestrator holds each daemon's own figures, each with the time the orchestrator received it, and neither overwrites the other.
2. **Given** a daemon that reported earlier, **When** it reports again with changed figures, **Then** the stored facts and their time are replaced.
3. **Given** a real daemon that links (or relinks), **When** the link is confirmed, **Then** its facts arrive without waiting for the next periodic report.
4. **Given** a daemon holding 2 workers and 1 coordinator on a 6 GiB limit with the default gate, **When** it builds its report, **Then** the report says 2 live workers, 1 live coordinator, the daemon's worker cap (from `start_gate::worker_cap` over its limit), its limit and available memory, its resolved memory floor and load limit, and the weighted use equals `2*3 + 1*1` thirds as in M4.
5. **Given** a daemon on a host without cgroup files, **When** it reports, **Then** the memory figures, the worker cap and the memory floor are all absent (not zero; the cap is derived from the cgroup limit, so without it the cap means nothing) and the live counts, load limit, load and cores are still stored.
6. **Given** a real daemon, **When** a session starts on it, **Then** its stored live-worker count rises within `FACTS_MIN_INTERVAL` plus the test's shortened interval, with no other trigger.

### User Story 2 - A daemon that is gone, or silent, is not used (Priority: P1)

**Why this priority**: placement on a dead daemon is the failure M17 exists to prevent.

**Independent Test**: the same test: end one daemon's transport, advance the injected clock, and let one fake daemon stop reporting while linked.

**Acceptance Scenarios**:

1. **Given** two daemons with stored facts, **When** one daemon's link transport ends (before the heartbeat deadline), **Then** that daemon is not placeable at once, its last facts stay readable with their age, and the other stays placeable; after `LIVENESS_DEADLINE` on the advanced clock its registry health reads `Offline` too.
2. **Given** a linked daemon whose last report is older than the freshness limit, **When** its facts are read, **Then** they read as stale and the daemon as unhealthy for placement, though its link is up.
3. **Given** a daemon without `daemon-facts/1`, **When** its facts are read, **Then** they read as unknown: no figures, not healthy for placement.
4. **Given** a daemon that is forgotten (removed from the registry), **When** its facts are read, **Then** none remain.
5. **Given** a daemon whose link dropped and came back, **When** the new link is confirmed, **Then** the facts from before the relink are gone (it reads unknown, not placeable) until its first report on the new link, after which it is placeable with fresh facts.
6. **Given** a daemon announcing `daemon-facts/1` to an orchestrator whose verdict does not list it, **When** the link is up for longer than its shortened report interval, **Then** the daemon sends no facts frame and the link stays up. (Tested in `tests/orchestrator_dial/` against a scripted orchestrator, not in `ws_facts.rs`: the in-process orchestrator always lists the capability.)

### Edge Cases

- A report from a link whose daemon is not in the registry is ignored.
- A report with an impossible figure (available above limit, negative or non-finite load) is stored with the figure clamped or dropped, never rejected so that the daemon looks absent: `available` is capped at `limit`, a non-finite load is absent.
- A burst of reports is bounded by the daemon: on a structural change at most once per `FACTS_MIN_INTERVAL` (1 s), and at least every `FACTS_INTERVAL` (10 s). Available memory and load move every second, so they alone never trigger a send; they ride on the periodic report (FR-003).
- A `DaemonFacts` frame from a daemon that did not announce the capability is ignored, and the link stays up.
- A clock step on the orchestrator: the age is measured on the orchestrator's `Clock::now()` (an `Instant`), so a wall-clock step never changes it; the Unix `reported_at` is kept for display only.
- Daemons that share one pod limit are not summed by this milestone; each reports what its own cgroup says (the sum is M18's).
- No UI: browser differences (Principle VI) none.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: A render-free core type `DaemonFacts` holds: memory limit and available in MiB (both absent without cgroup files), live workers, live coordinators, the daemon's worker cap (`Option`, absent without cgroup files: `start_gate` derives it only from the cgroup limit), its resolved memory floor in MiB (absent without cgroup files) and resolved load limit (the figures `start_gate::decide` compares against, computed with the daemon's `[session.start_gate]`), the one-minute load (absent when unreadable) and the core count. It carries no project and no daemon id: the projects a daemon holds are the registry's `ProjectIdentity` set (#1727), which M18 reads with `daemons_with_identity`.
- **FR-002**: The daemon builds `DaemonFacts` from the same sources as the M4 gate (the memory hub's snapshot, `/proc/loadavg`, `DaemonState::live_session_counts`, its `[session.start_gate]`), through one function in `micold-core` (`DaemonFacts::from_readings`) over `start_gate::Readings`, fed by a NEW readings function in `micold-daemon` that takes its core count the way open PR #2713 does (`affinity_cores`, `sched_getaffinity`, not `available_parallelism`), so a daemon's report and its gate agree once #2713 merges. `check_start_gate` (`mcp/tools.rs`) and `live_session_counts` (`state.rs`), which #2713 rewrites, are NOT touched; a follow-up makes the gate call the new function after #2713 merges. The floor and load limit come from small additive public functions in `start_gate.rs` that `decide` is checked against by a drift test. The weights are `start_gate::WORKER_THIRDS` and `COORDINATOR_THIRDS`; nothing re-implements them.
- **FR-003**: The wire: a link-control frame `ClientMsg::DaemonFacts { facts }`, handled in the orchestrator's `inbound()`. The orchestrator lists `daemon-facts/1` in its verdict capabilities; a daemon sends the frame only when it announced `daemon-facts/1` and the verdict listed it: once when the link is confirmed, then when its structural key changes (the live worker and coordinator counts, the worker cap, the memory floor, the load limit, or memory appearing or disappearing; at most once per `FACTS_MIN_INTERVAL` = 1 s) and at least every `FACTS_INTERVAL` = 10 s. `available_mib` and `load1` change every second and are not part of the key: they are refreshed by the periodic report only. The orchestrator stores a frame only from a daemon that announced the capability. `PROTOCOL_VERSION` is bumped; `MIN_COMPATIBLE_PROTOCOL_VERSION` stays. An older orchestrator never receives the frame, so no link ends over it.
- **FR-004**: The orchestrator keeps, per daemon id, the last `DaemonFacts` and the time it received them (`reported_at`, an `Instant` from the injected `Clock`, plus Unix seconds for display), in memory. A new report replaces both.
- **FR-005**: A read returns, per daemon, a `FactsView`: facts or none, the age, the registry link health, and a single `placeable` flag, true only when (a) the registry health is `Online`, (b) the daemon has a confirmed link whose transport has not ended (a new additive registry accessor over `Slot.ended`), (c) the daemon announced the capability, (d) the facts were received on the current link, and (e) they are no older than `FACTS_STALE` = 30 s. So a transport that ended is not placeable at once, though the registry keeps `Online` until `LIVENESS_DEADLINE` (9 s); a silent but linked daemon turns not placeable when its facts age out.
- **FR-006**: Forgetting a daemon removes its facts. When a new link of a daemon is confirmed (`link.rs`, the `Ok` branch after `registry.confirm`) its facts are cleared; when it is forgotten (`directory.rs`, the `Forgotten::Removed` arm of forget) they are removed; so a restarted daemon never reads placeable on pre-restart counts; they return with its first report on the new link (FR-003 sends it at confirm).
- **FR-007**: The weighted use of a view is computed from the counts with `start_gate::weight`, in thirds, as M4 does; `capacity` is `worker_cap * WORKER_THIRDS + COORDINATOR_THIRDS`, absent when `worker_cap` is absent. A reader never needs the daemon's settings; M18 compares the view's memory floor and load limit with its available memory and load.
- **FR-008**: The facts are per daemon and carry no figure about another daemon. The read surface is a test-visible `pub` read on the orchestrator handle (`FactsProbe::views()`), not an HTTP, MCP or agent-facing surface: the view type has no serde derive, and no daemon id appears in any agent tool result (as in #2450 FR-009). M18 reads the same view in-process.
- **FR-009**: Acceptance (e2e, required by the project owner for every milestone): `crates/micold-daemon/tests/orchestrator/ws_facts.rs` links at least one real daemon (`LinkedDaemon` from `tests/support/linked_daemon.rs`, with its real link task and `DaemonState`) and would fail on `main` today. It shows FR-003 and FR-004 (a fake daemon with a raw frame sender for the two-daemon cases) (the real daemon's facts arrive right after linking, with the live-worker count changing after a session starts on it, within a shortened interval), FR-005 (transport drop, then clock advance past `FACTS_STALE`), FR-006 (relink clears), and keeps fake daemons for the two-daemon and stale cases, and uses a real daemon without the capability (`older_daemon_with`) for the no-capability case (US2.3); the forgotten case runs on either. A core test shows FR-002 (the report equals the gate's own readings, drift test against `decide`).

### Out of scope

Daemon selection, reservation and the cluster-wide cap sum (M18, mvp.md); showing the facts in the client API or a UI (the existing `DaemonDetail.memory` stays as is); persisting facts; per-pod build cache (P3 #2458); any change to the M4 gate's decisions or to the files open PR #2713 rewrites (`start_gate.rs` existing items, `mcp/tools.rs`, `state.rs`); making the gate call the new readings function (follow-up after #2713 merges).

### Key Entities

- **DaemonFacts**: the figures one daemon pushes (FR-001); the wire payload of `ClientMsg::DaemonFacts`.
- **StoredFacts**: `DaemonFacts` plus `reported_at` and the link it came on.
- **FactsView**: facts or none, age, link health, `placeable`.

## Success Criteria *(mandatory)*

- **SC-001**: With a real daemon and a fake one on the link, each daemon's facts are stored apart and refreshed by a later report (US1 scenarios 1 and 2).
- **SC-002**: After one daemon's transport ends, its view is not placeable at once and the other's is; after it relinks it reads unknown, then placeable once it reports (US2 scenarios 1 and 5).
- **SC-003**: A stale report, a daemon without the capability and a forgotten daemon each read as not placeable or absent, shown by tests (US2 scenarios 2 to 4).
- **SC-004**: The report a daemon builds equals the M4 gate's readings for the same sessions (FR-002), and a real daemon's stored count changes after a session starts on it (US1 scenario 6).
