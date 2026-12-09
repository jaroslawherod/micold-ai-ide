# Implementation Plan: Web client - transcript read-only for viewers

**Branch**: `feat/1736_triage-web-live-transcript` | **Date**: 2026-12-09 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/1736-web-viewer-read-only/spec.md`

## Summary

A viewer reads sessions and changes nothing. The orchestrator refuses a viewer's changing requests
with `forbidden` (the security property), tells the client its role on connect and whenever it
changes, and the web client removes every changing control for a viewer, failing closed while the
role is unknown.

Approach (details in [research.md](research.md)):

- **Server**: split `Access::Write` into `Follow` (the five viewer-allowed kinds) and `Write`
  in `classify.rs`; refuse `Write` for a viewer in `ws.rs` via a new `authz::may_change` (R1).
- **Role push**: type `auth_ok` and add `role_changed` to `ServerBody`; `revalidate` (already run
  every second, on `AuthEvent::Changed` and before each request) reports a changed role and the
  loop sends `role_changed` (R2, SC-004).
- **Protocol**: `OrchestratorApi.caller` observable (`unknown` until told), `mayChange(role)`; the
  mock defaults to owner so existing tests are untouched (R3, R4).
- **UI**: `useMayChange()`, shared `<WhenMayChange>` and `<ReadOnlyNotice>`; each control of FR-004
  is unmounted for a viewer at its call site (R5).

## Technical Context

**Language/Version**: Rust stable (via `mise`); TypeScript + React Native (web) in `apps/client`
and `packages/protocol`.

**Primary Dependencies**: existing only: `tokio`, `tokio-tungstenite`, `serde`, `schemars`
(`micold-core`, `micold-daemon`); React Native Web, Jest, Playwright (client). No new dependency.

**Storage**: none changed (roles already stored by #1733).

**Testing**: `cargo test` (core unit, daemon unit, `orchestrator` ws integration test target),
Jest (protocol and client projects), Playwright stack config (`apps/client/playwright.stack.config.ts`).

**Target Platform**: orchestrator on Linux; client on current Chromium, Firefox, Safari.

**Project Type**: Rust orchestrator + web client monorepo.

**Performance Goals**: role change visible in an open view within 5 s (SC-004): worst case 1 s
revalidation tick plus delivery on the event path; about 2 s on the tick path (`SNAPSHOT_TTL` plus the tick, R7).

**Constraints**: fail closed (FR-002); controls absent from the DOM, not styled away; no change for
owner/operator (FR-005, SC-003); generated API types only (Principle V).

**Scale/Scope**: 1 classify table, 1 authz rule, 2 server messages, 1 client observable, ~10 UI call
sites, 1 settings page gate, 1 new ws test file, 1 new Playwright spec.

## Constitution Check

*Re-checked after Phase 1 design: all PASS, no Complexity Tracking entries.*

| Principle | Status | How |
|---|---|---|
| I. Test-First | PASS | Every rule has a failing test first: `classify` table and `authz::may_change` (unit), `ws_viewer.rs` (integration), `caller.test.ts`, the two `readOnly.test.tsx`, `viewer.spec.ts` (R6); each milestone adds its part of `viewer.spec.ts` (real path) first. UI call sites carry no logic beyond `WhenMayChange`, which is tested. |
| II. Multi-Session | PASS | The role is per connection, not per session; no session state added. Each tab follows its own socket's role (spec *Edge Cases*). |
| III. Worktree Integration | PASS | No VCS or worktree behaviour changes; `create_worktree` is only refused for viewers. |
| IV. Local-First | PASS | No remote service: role push is on the existing socket; local mode signs in with the local link as owner, so local behaviour is unchanged. |
| V. TS + RN client, Rust core | PASS | `auth_ok` and `role_changed` become `ServerBody` variants; TS from `mise run api-types`. The allowed set is a type-level `Access` variant in an exhaustive match. |
| VI. Linux, browser reach | PASS | Orchestrator change is Linux-only Rust; UI uses no browser-specific API; `viewer.spec.ts` runs in the stack Playwright projects; manual pass in all three (quickstart B). |
| VII. Documentation | PASS | `docs/user-guide/orchestrator-mode.md` *Manage people*: what a viewer may do and that a role change shows within 5 s; `docs/user-guide/web-client.md`: a viewer's read-only session view. |
| VIII. Reusable UI | PASS | `WhenMayChange` and `ReadOnlyNotice` are new shared components in `apps/client/src/components/` with typed props; call sites reuse them. |

## Requirement map

| Req | Where |
|---|---|
| FR-001 | R2, contract *Unsolicited messages*; `ws.rs` `serve`/`revalidate`; `RealOrchestratorApi.handleMessage`; data-model *Caller role* |
| FR-002 | R3; `CallerRole "unknown"`, `mayChange` |
| FR-003, FR-004 | R5 call-site table; `WhenMayChange`, `ReadOnlyNotice` |
| FR-005, SC-003 | R4 mock default owner; existing tests unmodified |
| FR-006, FR-007 | R1; contract *Requests*; data-model *Access* |
| FR-008 | existing per-request `revalidate` before `classify`; tested in `ws_viewer.rs` |
| FR-009, SC-002 | R6 table-driven `ws_viewer.rs` over `KINDS` x roles |
| FR-010, SC-001, SC-004 | R6/R7 `apps/client/e2e/stack/viewer.spec.ts` |

## Project Structure

### Documentation (this feature)

```text
specs/1736-web-viewer-read-only/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/viewer-access.md
└── tasks.md             # tasks unit
```

### Source Code (repository root)

```text
crates/micold-core/src/client_api/
├── classify.rs          # Access::Follow; table test
└── messages.rs          # ServerBody::AuthOk, ServerBody::RoleChanged
crates/micold-daemon/src/orchestrator/
├── authz.rs             # may_change(role); D1 doc revised
└── ws.rs                # refuse Write for viewer; typed auth_ok; role_changed from revalidate
crates/micold-daemon/tests/orchestrator/
├── main.rs              # mod ws_viewer
└── ws_viewer.rs         # new
packages/protocol/
├── schema/client-api.schema.json, src/generated/client-api.ts   # regenerated
├── src/api.ts           # CallerRole, caller, mayChange
├── src/real/RealOrchestratorApi.ts   # auth_ok / role_changed -> caller
├── src/mock/index.ts    # owner default, setRole
└── tests/real/caller.test.ts         # new
apps/client/src/
├── api/useMayChange.ts  # new hook
├── components/WhenMayChange.tsx, components/ReadOnlyNotice.tsx   # new shared
├── features/transcript/TranscriptView.tsx, PermissionCard.tsx
├── features/session/SessionContent.tsx, TerminalPanes.tsx
├── features/sidebar/Sidebar.tsx, components/LocationRow.tsx (SetupTag mounts), components/NewSessionFab.tsx,
│   features/shell/AppShell.tsx,
│   features/shell/useShellDrawer.tsx, features/navigation/shortcuts.ts
├── features/changes/ChangesView.tsx
└── features/settings/SettingsPage.tsx
apps/client/tests/transcript/readOnly.test.tsx, apps/client/tests/sidebar/readOnly.test.tsx   # new
apps/client/e2e/stack/
├── fixtures.ts          # invite(), asIdentity() moved here from signin.spec.ts; new setRole()
└── viewer.spec.ts       # new
docs/user-guide/orchestrator-mode.md, docs/user-guide/web-client.md
```

**Structure Decision**: existing crates and packages only; three new client files (hook, two shared
components), one new ws test file, one new Playwright spec.

## Suggested milestones (for the tasks unit)

1. **Server refusal and role push**: `classify`, `authz`, `ws.rs`, `ServerBody`, regenerated types,
   `ws_viewer.rs`, fixtures move and the first `viewer.spec.ts` test (a viewer's prompt is refused).
   Ships the security property alone; the client ignores `role_changed` safely.
2. **Client session view read only**: `caller`, mock, hook, shared components, session-view call
   sites, Jest tests, `viewer.spec.ts` for the session view and the live role change.
3. **Client app-wide entry points**: sidebar, new session, review, settings, shortcut, their Jest
   and `viewer.spec.ts` tests.

Each milestone carries its own end-to-end test (Constitution I), so US3's browser test is built up
across the three, not in a milestone of its own.

## Complexity Tracking

None.
