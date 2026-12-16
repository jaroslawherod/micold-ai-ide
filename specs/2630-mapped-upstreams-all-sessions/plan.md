# Implementation Plan: Mapped MCP upstreams in every session of a project

**Branch**: `feat/2630_mapped-mcp-upstreams-do-not-reach-sessions-outside` | **Date**: 2026-12-16 |
**Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/2630-mapped-upstreams-all-sessions/spec.md`

## Summary

An app-started session already holds its project's upstream credentials through its location's
task (#2175 M17, [research R1](research.md)); what fails is everything around it: a mapping change
never reaches a running location (G1), a location created while nothing was mapped has no task
(G2), the web client cannot restart a session at all (G3), and skip reasons stay in the log (G4).
The plan re-orders a project's location tasks when its mapping changes, adds a `restart_session`
request and a *Restart and refresh configuration* menu item that re-orders the location and
restarts the CLI with a fresh binding on the same conversation, and carries a live
`binding_notice` from the daemon to the session view. The spec's per-session token (FR-002) is
amended to the location task's shared token (ledger D5). Sessions started without a location order
(run groups, review sends, worktree-definition starts, an agent's session from a work-order session
or an untasked location) get the upstreams by restart with refresh, not at start (ledger D6,
[research R7](research.md)).

## Technical Context

**Language/Version**: Rust stable (workspace toolchain); TypeScript + React Native client
(`apps/client`).

**Primary Dependencies**: existing only: `micold-core` (protocol, client API, `mcp::binding`),
`micold-daemon` (state, orchestrator, `mcp_relay`), the client's generated API types. No new crate.

**Storage**: none new. Holdings and the notice are daemon memory; the task book and mapping are the
orchestrator's existing store.

**Testing**: `cargo test` (core unit, daemon integration incl. `tests/orchestrator/*`), client
tests (`apps/client`, vitest/jest as the package runs them), `micold-e2e` and the Playwright UI
suite (`e2e/ui`) on Chromium, Firefox, WebKit.

**Target Platform**: Linux pods (orchestrator, daemon); web client on three browsers.

**Project Type**: web service + daemon + web client (monorepo).

**Performance Goals**: a start is not slowed: no new orchestrator round trip in the daemon's start
path (FR-013). The restart adds one order and one stop to the existing start.

**Constraints**: no credential value in any file, argument, log or notice (FR-002, FR-011, SC-003).

**Scale/Scope**: one new client request, one wire field, one ws handler change, one menu item.

## Constitution Check

| Principle | Status |
|---|---|
| I. Test-First | PASS: each change below starts from a failing test at the layer named in *Test strategy*; an e2e test drives map → restart → tool list through orchestrator, daemon and client. |
| II. Multi-Session | PASS: the notice is per session; holdings stay per location task, as today; deleting one session leaves another's untouched. |
| III. Worktree Integration | PASS: no file or VCS operation added; locations (worktree or Default) are unchanged. |
| IV. Kubernetes, user-owned data | PASS: no runtime added; nothing persisted outside the existing store; nothing leaves the cluster beyond the upstream the user configured. |
| V. TS client, Rust core | PASS: the request and field are Rust types with generated TS; new strings go through i18n (en, pl). |
| VI. Linux daemons, browser reach | PASS: no browser-specific code; the Playwright check runs on all three engines. |
| VII. Documentation | PASS: `docs/user-guide/orchestrator-mode.md` § *Credentials for MCP tools* updated in the same change (FR-015). |
| VIII. Reusable UI | PASS: the menu item uses `OverflowMenu`; the notice is a `Text` line as `session-env-received`; no new widget. |

## Design

1. **Mapping change re-orders locations (FR-006, FR-009; G1)**. `UpstreamService::map`
   (`crates/micold-daemon/src/orchestrator/upstreams.rs`) also reports whether the mapped set
   changed; `RequestBody::MapProjectUpstreams` in `orchestrator/ws.rs` then calls
   `self.directory.project_changed(&project)` (the `rehold_project` path of #2614, `Hold::Change`).
   [research R2](research.md).
2. **Restart with refresh (FR-007, FR-008, FR-009; G2, G3)**. `RequestBody::RestartSession` in
   `crates/micold-core/src/client_api/messages.rs` (+ `classify.rs`), handled in `ws.rs` by a new
   `Directory::restart_session` → `InProcess::restart_session` in `orchestrator/directory.rs`:
   `hold_location` (`Hold::Change` if `shared.tasks()` books the location's task, else
   `Hold::Begin`), then `SessionStop` when live, `SessionRestart { allow_additional_session: true }`,
   Ping/Pong. When the session's `cwd` holds a work-order task (the task book books a non-location
   task there: new `TaskBook::work_order_at(daemon, identity, dir)` in
   `orchestrator/task_book.rs`, matching `TaskRow.dir` against the session's worktree directory
   name), the location hold is skipped: that task's order already carries the upstreams
   (FR-005). A refused or failed hold fails the request with its error; no restart follows. This
   also serves the sessions of D6 (no task at their location until now). Daemon unchanged: its `SessionRestart` is a non-respawn start. Client: `orchestrator
   .restartSession` and a menu item in `SessionContent.tsx`. [research R3](research.md),
   [contract](contracts/client-api.md).
3. **Skip notice (FR-010, FR-011; G4)**. `BindingNotice` in `crates/micold-core/src/mcp/binding.rs`;
   `SessionSummary.binding_notice` (`protocol/messages.rs`, version 113 → 114) and the client API
   session field; daemon `State` keeps a per-session map, set in `tool_server_launch_for` (every
   outcome, `None` when fully bound) and by `with_relay_servers` (`RelayUnavailable`, which now
   returns the reason instead of only logging it); the log line stays. Client line in
   `SessionContent.tsx` with `session.bindingNotice.*` keys. [data-model](data-model.md).
4. **Delete (FR-012)**: existing path ([research R5](research.md)); the notice entry is dropped with
   `env_received`'s.
5. **Docs (FR-015)**: user guide § *Credentials for MCP tools*: every session of a mapped project,
   *Restart and refresh configuration*, the notice kinds; fix the "per-session token" wording to
   the location's token.

### Requirement map

| FR | Where |
|---|---|
| FR-001, FR-003 | existing location order (`hold_location` + `with_upstreams`, `grants_for`) for app creates and agent sessions sharing a location task (`share_location_task`); Design 2 for sessions whose location had no task and for the daemon-started sessions of D6 |
| FR-002 (amended) | existing `UpstreamHoldings` per location task; binding file holds relay URL and token only |
| FR-004 | existing `grants_for` audit `upstream.handed` (actor `orchestrator`); see Assumptions note below |
| FR-005 | existing; one task per location, so one entry per name |
| FR-006, FR-009 | Design 1, Design 2 (`UpstreamHoldings::hold` drops unmapped) |
| FR-007, FR-008 | Design 2 |
| FR-010, FR-011 | Design 3 |
| FR-012 | Design 4 |
| FR-013 | no daemon → orchestrator call added at start; an app create keeps its existing location order; `restart_session` waits on its hold (Design 2) |
| FR-014 | existing lease ([research R6](research.md)) |
| FR-015 | Design 5 |

Audit actor: hand-overs keep the actor `orchestrator`, as location orders do today; the spec's
assumption is amended to match ([research R8](research.md)).

### Spec amendments (ledger D5)

Background, FR-002, FR-012, FR-013, SC-001, SC-005, US1 scenario 1, US4, the clarification on
item 3, the assumptions on delete and audit actor, *Session upstream holding* and the edge cases on
an unreachable orchestrator and on "Two app-started sessions" are rewritten to the location task: an app-started session holds the relay token of its
location's task, shared with the location's other sessions; deleting the last session of the
location revokes it. FR-001 is narrowed and an edge case and an out-of-scope line added for the
sessions started without a location order (ledger D6).

## Test strategy

| Layer | What |
|---|---|
| Core unit (`micold-core`) | `BindingNotice::from(&SkipReason)` for every variant, never a value; serde round trip; client API `restart_session` parse and classify; schema hash / protocol version note. |
| Daemon unit (`state.rs` tests) | notice set per skip reason, `None` after a bound start, kept on respawn as `unbound_at_start`, removed on delete; `with_relay_servers` without a relay yields `relay_unavailable` with names. |
| Orchestrator integration (`tests/orchestrator/ws_session_token.rs`, `ws_upstreams.rs`) | **first, before any code task**: map, create a session from the client, assert `<data_dir>/mcp/<id>.json` has `micold-<name>` with the relay URL and no secret (US1 AS1, FR-001, SC-001; pins R1: if it fails, R1 and D5 are revisited before implementation); map after create → location task holds the new upstream (FR-006); unmap → old token refused by the relay (FR-009); `restart_session` on a location with no task begins one and the binding file lists `micold-<name>` (FR-001, FR-007); restart of a live session resumes (`--resume`) with the new entry; two sessions in one location: delete one → its file gone, the other's token still works; delete the last → token refused, file gone (FR-012, SC-005); `restart_session` of a session in a work-order location keeps one entry per name (FR-005); a session created by a run group in an untasked location has `micold` only, and `restart_session` gives it the upstream (D6); lease lapse and recovery on a location task (SC-006); no value in files, logs, notice (SC-003). |
| Client (`apps/client/tests/session/SessionContent.test.tsx`) | menu item sends `restart_session`; notice line renders each kind through i18n. |
| E2E (`crates/micold-e2e`, `e2e/ui` on three engines) | map an upstream while a session runs, click *Restart and refresh configuration*, the session's history keeps its earlier message and its MCP config names `micold-<name>`; relay-unavailable notice visible (quickstart). |
| Visual (quickstart §B, three engines) | the menu item and the notice line render under the session header without overlap or clipping (quickstart §B step 5). |

## Project Structure

### Documentation (this feature)

```text
specs/2630-mapped-upstreams-all-sessions/
├── plan.md  research.md  data-model.md  quickstart.md
├── contracts/client-api.md
└── tasks.md   (next unit)
```

### Source Code (touched)

```text
crates/micold-core/src/mcp/binding.rs            BindingNotice
crates/micold-core/src/protocol/{messages,version}.rs   SessionSummary.binding_notice, 114
crates/micold-core/src/client_api/{messages,classify}.rs  RestartSession, session field
crates/micold-daemon/src/state.rs                notice map, launch, summary
crates/micold-daemon/src/orchestrator/{upstreams,ws,directory,task_book}.rs  map change, restart, field copy, work_order_at
apps/client/src/features/session/SessionContent.tsx, src/i18n/{en,pl}.json, orchestrator client
docs/user-guide/orchestrator-mode.md
```

**Structure Decision**: existing monorepo crates and client; no new module.

## Complexity Tracking

None.
