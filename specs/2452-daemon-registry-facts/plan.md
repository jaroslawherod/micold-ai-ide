# Implementation Plan: Daemon registry facts, minimal (M17 cut)

**Branch**: `claude/project-thread-7i7ocp` | **Date**: 2026-12-18 | **Spec**: [spec.md](spec.md)

**Input**: Issue #2452; epic #2286 (`specs/2286-coordinator/plan.md` M17).

## Summary

A daemon pushes a `DaemonFacts` frame (`ClientMsg::DaemonFacts`, a link-control message) to its orchestrator at link confirm, on change and every 10 s, only when the orchestrator's verdict lists the new capability `daemon-facts/1`. The orchestrator keeps the last facts per daemon, in memory, with a receive time from its injected `Clock`, and offers a `FactsView` per daemon whose `placeable` flag also needs a live transport and fresh facts from the current link. M18 will read the views; nothing is persisted and no agent-facing surface is added. ONE implementation milestone.

## Technical Context

**Language/Version**: Rust (workspace edition). **Primary Dependencies**: none new (`serde`, `tokio`, `tracing`).

**Storage**: none (orchestrator memory). **Testing**: `micold-core` unit tests; `micold-daemon` lib tests; `tests/orchestrator/ws_facts.rs` (e2e, a real daemon on the real link).

**Project Type**: Rust workspace (core + daemon). **Target Platform**: Linux; no client or UI change.

**Performance Goals**: one small control frame per daemon per 10 s (at most one per second on change).

**Constraints**: an older orchestrator must never get a frame it cannot decode (its link would end); no daemon id in any agent result; open PR #2713 rewrites `start_gate.rs`, `mcp/tools.rs` (`check_start_gate`, cores via `affinity_cores`) and `state.rs` (`live_session_counts`): M17 changes `start_gate.rs` only additively and touches neither of the other two.

## Constitution Check

- [x] **I. Test-First**: tasks order each behavior test before its code; the e2e is written red first (Test strategy).
- [x] **II. Multi-Session**: facts are per daemon; one mutex-guarded map, no cross-session state.
- [x] **III. Worktree Integration**: N/A, no worktree behavior.
- [x] **IV. Kubernetes Runtime, User-Owned Data**: nothing leaves the cluster; nothing persisted, so no volume or DB change; per-pod limits are each daemon's own cgroup.
- [x] **V. TypeScript client, Rust core**: Rust only; `DaemonFacts` is render-free core; the view has no serde, so a daemon id cannot reach a result.
- [x] **VI. Linux Daemons, Web Client Reach**: Linux daemons; no client change; non-Linux hosts report absent memory.
- [x] **VII. Documentation**: no user-facing change; the link protocol doc (`grep -rn "migration/1" docs`) gets the capability line if it lists capabilities (task checks).
- [x] **VIII. Reusable UI**: N/A.

Post-design re-check: unchanged, PASS.

## Project Structure

### Documentation

```text
specs/2452-daemon-registry-facts/
├── plan.md, research.md, data-model.md, quickstart.md
├── contracts/daemon-facts.md
└── tasks.md   (tasks unit)
```

### Source Code

```text
crates/micold-core/src/
├── start_gate.rs                       # + pub fn memory_floor_mib, load_limit (ADDITIVE, placed between `decide` (ends ~149) and `mod tests`; tests at the end of the test module; #2713)
├── orchestrator/facts.rs               # NEW: DaemonFacts, FACTS_* consts, from_readings, structural_key, weighted_thirds, capacity_thirds -> Option<u64>
├── orchestrator/mod.rs                 # + pub mod facts
├── orchestrator/registry.rs            # + Registry::link_live(&WireDaemonId) -> bool (Slot.ended)
├── work_order.rs                       # + CAP_DAEMON_FACTS; added to ORCHESTRATOR_CAPABILITIES; takes_daemon_facts()
└── protocol/{messages.rs,version.rs}   # + ClientMsg::DaemonFacts { facts }; PROTOCOL_VERSION 116 -> 117
crates/micold-daemon/
├── src/orchestrator/facts.rs           # NEW: FactsBook, StoredFacts, FactsView, FactsProbe
├── src/orchestrator/mod.rs             # Shared owns Arc<FactsBook>; ApiOptions carries the FactsProbe (precedent: metrics, mod.rs:1362-1366)
├── src/orchestrator/directory.rs       # forget (Forgotten::Removed arm, ~4395-4399) clears the book
├── src/orchestrator/link.rs            # inbound() -> Inbound::Facts; stored in steady()'s match; clear at confirm (Ok branch ~459-468)
├── src/orchestrator_link/{mod.rs,dial.rs,facts.rs}  # announce cap; attempt_caps; FactsReporter arm in steady_peer; spawn_timed
├── src/facts_readings.rs               # NEW: daemon-side readings fn (cores as #2713's affinity_cores); check_start_gate NOT changed
└── tests/orchestrator/{ws_facts.rs, main.rs}        # NEW e2e
```

**Structure Decision**: wire type and pure figures in core (testable without a runtime); the keeping and reading of facts in the daemon crate beside `Shared`; the reporter beside the link task. The earlier epic Touches list (core `daemons.rs`, `db/registry.rs`) is superseded: no persistence (D1), and the facts type fits `orchestrator/facts.rs` (decision D4).

## Design

1. **Core `DaemonFacts`** (`orchestrator/facts.rs`, serde): `memory: Option<{limit_mib, available_mib}>`, `live_workers`, `live_coordinators`, `worker_cap`, `memory_floor_mib: Option<u64>`, `load_limit: f64`, `load1: Option<f64>`, `cores`. `worker_cap` is `Option<u64>` (set only inside `if let Some(memory)`, as `decide` does at start_gate.rs:107-109). `from_readings(&Readings, &StartGate)` is the one builder (FR-002); it clamps `available` to `limit` and drops a non-finite load. `weighted_thirds()` uses `start_gate::weight`/`WORKER_THIRDS`; `capacity_thirds() -> Option<u64>` is `worker_cap * WORKER_THIRDS + COORDINATOR_THIRDS` (the constants, not literals). `structural_key()` is the tuple of role counts, `worker_cap`, `memory_floor_mib`, `load_limit` and whether memory is present; it is what the reporter compares. `start_gate::memory_floor_mib(limit, &StartGate)` and `load_limit(cores, &StartGate)` are new pub fns mirroring the two expressions in `decide`; a drift test (inside the existing `mod tests`, appended at its end) asserts `decide` refuses exactly when the facts' own comparison does, over a table. Making `decide` call them is a follow-up after #2713 merges.
2. **Wire** (`messages.rs`): `ClientMsg::DaemonFacts { facts: DaemonFacts }`, serde-tagged like its siblings. `CAP_DAEMON_FACTS = "daemon-facts/1"` joins `ORCHESTRATOR_CAPABILITIES` and the daemon's `CAPABILITIES`. `PROTOCOL_VERSION` 117, `MIN_COMPATIBLE_PROTOCOL_VERSION` stays 97, with a doc line like the neighbours.
3. **Orchestrator keeps** (`FactsBook`, daemon `orchestrator/facts.rs`): `Mutex<BTreeMap<String, StoredFacts>>`, `StoredFacts { facts, received: Instant, wall_secs, link: LinkToken }`. `inbound()` (link.rs:~953) has no `Shared`, token or clock, so it returns `Inbound::Facts(DaemonFacts)` only when a `facts_cap` bool (computed like `peer` at link.rs:~626-628, from the announced capabilities) is true, else `Inbound::Handled` (ignored, link stays). `steady()`'s match (link.rs:~747-772) stores it with `book.store(daemon, link, facts, now, wall)`, after the `Stale` return at ~741. Replaces the link's earlier entry (FR-004). After `registry.confirm` succeeds (the `Ok` branch, link.rs:~459-468), `book.clear(daemon)` (FR-006); `directory.rs` forget calls `clear` in its `Forgotten::Removed` arm (~4395-4399).
4. **Read** (FR-005, FR-008): `FactsBook::views(&Registry, now)` returns `Vec<FactsView>`: for each registry record, `facts: Option<DaemonFacts>`, `age: Option<Duration>`, `health: Health`, `placeable`. `placeable = health == Online && registry.link_live(id) && announced && stored.link == registry.confirmed_link(id) && age <= FACTS_STALE`. `FactsView` has no serde. `FactsProbe` is a `pub` handle holding a `Weak<Shared>` (like `SessionProbe`, mod.rs:~1551), filled when the orchestrator starts and carried in `ApiOptions` (precedent: metrics, mod.rs:~1362-1366), so `serve`/`serve_all` signatures do not change; `FactsProbe::views()` is the test-visible read, and the in-process read M18 will use. It is not on any HTTP, MCP or agent path. `note_memory` and `memories` stay for `DaemonDetail` only; placement reads the memory inside `DaemonFacts`.
5. **Daemon reporter** (`orchestrator_link/facts.rs`): `FactsTiming { interval, min_interval }`, default `FACTS_INTERVAL`/`FACTS_MIN_INTERVAL`. Plumbing for tests: a `#[doc(hidden)] spawn_timed` sibling of `spawn_with` passes `FactsTiming` through `spawn_link`, `run` and `Link`; `LinkedDaemon::link_timed` (tests/support) and an `Api` helper call it; existing callers keep the default. The dial returns the verdict's capabilities: a new `attempt_caps` (dial.rs:~106) returns the verdict set, and `attempt_peer` (called at mod.rs:~551) maps it to its bool, leaving its signature. The report loop is a `select!` arm in `steady_peer` (dial.rs:~246, loop ~284), not `steady_link`: when the verdict listed the capability and `state` is present it builds the report with the NEW daemon-side readings function (`src/facts_readings.rs`: memory from the hub snapshot, `/proc/loadavg`, `live_session_counts`, cores as #2713's `affinity_cores`) and `DaemonFacts::from_readings`, and sends `ClientMsg::DaemonFacts` right after confirm, then when `structural_key` differs from the last sent and `min_interval` has passed, and at least every `interval`. `available_mib`/`load1` alone never trigger a send (they move every second). `check_start_gate` is left alone (#2713); a follow-up makes it call the readings function.
6. **Registry accessor**: `Registry::link_live(&WireDaemonId) -> bool`, true when the id has a confirmed slot with `ended == false`. Additive, with unit tests beside `ended`.

## Test strategy

- **e2e (would have caught it)**: `ws_facts.rs`, over `ws_support.rs` `Api` with `FactsProbe`, `link_timed` (shortened `FactsTiming`) and the `TestClock`. Cases: (1) a REAL daemon (`Api::daemon_and_state`) links and its facts are readable right after `listed_online` (SC-001, FR-003); a session started on it raises the stored `live_workers` (US1.6, catches "daemon never sends on change" and "wrong build"); (2) a second, fake daemon (`FakeDaemon`, tests/orchestrator/support.rs, sending a raw `ClientMsg::DaemonFacts`) with different figures: stored apart, then replaced by a later report (US1.1, 1.2); (3) end one transport (`drop_link`): not placeable at once, registry health `Online` until the clock passes `LIVENESS_DEADLINE`, other placeable (US2.1); (4) stale: advance the `TestClock` in steps below `PING_INTERVAL` while the fake daemon answers each `LinkPing` (heartbeat.rs:17-21), so the link stays up (a silent fake would turn `Offline` past 9 s, link.rs:~730-733, registry.rs:~445-462) and assert health `Online`, link live, age above `FACTS_STALE`, `placeable == false` (US2.2); (5) a daemon without the capability (`older_daemon_with` made to remove `CAP_DAEMON_FACTS`, ws_support.rs:~194-211; it is a REAL daemon): unknown, frame ignored, link stays (US2.3, edge); (6) forget clears (US2.4); (7) relink clears then first report restores (US2.5). US2.6 (daemon sends nothing when the verdict lacks the capability) is a test in `tests/orchestrator_dial/` against a scripted orchestrator (`Incoming::accepted()` sends empty capabilities, orchestrator_dial/main.rs:~120-124): no `DaemonFacts` within a shortened interval and the link stays up.
- **Core unit**: `DaemonFacts::from_readings` (US1.4, US1.5, clamps), weights, `memory_floor_mib`/`load_limit`, the drift test against `decide`, serde round trip, `ClientMsg::DaemonFacts` decode; `Registry::link_live`; announce capability tests; `worker_cap`/`capacity_thirds` absent without memory (US1.5).
- **Daemon unit**: `FactsBook` (replace, clear, placeable table with a manual `Instant`), reporter timing and send rule (min interval; structural change sends; a change of `available_mib` or `load1` alone does not; the periodic send after `interval`).
- Layers: no client, geometry or quickstart §B visual pass: no UI.

## Complexity Tracking

None.
