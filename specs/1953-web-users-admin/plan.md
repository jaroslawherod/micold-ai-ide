# Implementation Plan: Web client owner screens for users, invites, audit and signed-in browsers

**Branch**: `feat/1953_triage-web-users-daemons` | **Date**: 2026-12-08 | **Spec**: [spec.md](spec.md)

**Input**: `specs/1953-web-users-admin/spec.md` (clarified).

## Summary

Add the read side the existing owner operations lack (users with identities, invites, audit pages,
signed-in browsers), a sign-out-one-browser operation, widening of `identity_unlink` to the caller's
own identities, and a per-daemon Claude Code sign-in state; then the web screens for all of it.
Approach: new request/reply messages on the existing `/api/ws` (R1), browsers modelled as refresh
families with a `sid` claim marking the current one (R2, R3), `AuthEvent::SignedOut` to close one
browser's sockets (R4), Claude state reported by the daemon over the link (`claude auth status` or
configured credential) and held in memory (R8). Details: [research.md](research.md),
[data-model.md](data-model.md), [contracts/client-api.md](contracts/client-api.md),
[quickstart.md](quickstart.md).

## Technical Context

**Language/Version**: Rust (stable via `mise`) for core, orchestrator and daemon; TypeScript + React
Native (Expo web export) for `apps/client` and `packages/protocol`.

**Primary Dependencies**: existing only: `serde`, `schemars` (type generation), `tokio`, the SQL
store (`rusqlite`/`sqlx` as `db/auth.rs` uses), `react-native-paper`, jest. No new crate or package.

**Storage**: SQLite (local) / PostgreSQL (network, opt-in) via existing `refresh_tokens`,
`identities`, `invites` and audit tables; no migration. Claude state in memory only.

**Testing**: `cargo test` (core unit, `micold-daemon` orchestrator suite `tests/orchestrator`),
`packages/protocol` jest (vectors, mock contract), `apps/client` jest per screen, Playwright
smoke and stack e2e (`mise` tasks), quickstart section B visual pass.

**Target Platform**: Linux orchestrator and daemons; web client on Chromium, Firefox, Safari.

**Project Type**: web client + Rust service (monorepo).

**Performance Goals**: SC-003 sockets closed within 5 s; audit pages of 50 over 10,000 rows
without repeat or gap.

**Constraints**: no secret in any list reply, log or audit; tokens and emails of invitees absent
from the audit; older daemon or orchestrator degrade to "unknown" / "not available".

**Scale/Scope**: tens of users, thousands of audit rows; 5 screens, 7 new request types, 2 link
messages.

## Constitution Check

*GATE: pass before research; re-checked after design (unchanged).*

- [x] **I. Test-First**: every task list entry is test-then-code; TDD tasks per layer below. The
  thin render glue exception is not needed: screens are tested with jest against the mock.
- [x] **II. Multi-Session Support**: no session state touched; sign-in chains are per browser and
  isolated by family.
- [x] **III. Worktree Integration**: no file or VCS operation added.
- [x] **IV. Local-First**: local mode needs no remote service; new reads use the local store; the
  Claude check runs the local CLI; nothing leaves the device. Network mode stays opt-in.
- [x] **V. TS + RN client, Rust core**: the client calls only the orchestrator API; types are
  generated from Rust (`JsonSchema`), none hand-written; `ClaudeAuth` is an enum, so a daemon cannot
  report an invalid state.
- [x] **VI. Linux daemons, web reach**: no browser-specific code; clipboard and provider return
  behave per R7/quickstart B on all three engines, behind the existing `platform/` abstractions.
- [x] **VII. Documentation**: `docs/user-guide/web-client.md` and `orchestrator-mode.md` updated in
  the same change (task in tasks.md; enforced by `check-user-guide-updated.sh`).
- [x] **VIII. Reusable UI**: screens compose existing shared components (`RelativeTime`,
  `IconAction`, the dialog used by `EnrollmentTokens`); a copy-once link field and a confirm dialog
  become shared components with typed props if absent (R9), not feature-private.

No violation; Complexity Tracking is empty.

## Requirement mapping

| FR | Where |
|---|---|
| FR-001 | `ListUsers`, `AuthStore::identities` (R5, data-model) |
| FR-002 | `ListInvites`, `AuthStore::invites` |
| FR-003 | `ListAudit` over `AuditStore::recent` |
| FR-004 | `ListBrowsers`, `SignOutBrowser`, `refresh_chains`, `sid`, `AuthEvent::SignedOut` (R2-R4) |
| FR-005 | `Users.tsx` |
| FR-006, FR-016 | `Invites.tsx` (email or unaddressed link; no GitHub-login addressing) |
| FR-007 | `LinkedIdentities.tsx` + `list_identities` (own, any role) + `/auth/link/start` (R7) |
| FR-007a | `IdentityUnlink` moves from `Access::SettingsWrite` to `Access::Write`; handler checks own identity (R6) |
| FR-008 | `AuditLog.tsx`, actor names from the users read |
| FR-009, FR-017 | `SignedInBrowsers.tsx`, times only |
| FR-010, FR-018 | `claude_auth` daemon module, link messages, `DaemonDetail.claude`, `DaemonConnections.tsx` (R8) |
| FR-011 | role gates in `ws.rs` + section filtering in `SettingsPage.tsx` |
| FR-012 | generated types, `api.ts`, `RealOrchestratorApi.ts`, `mock/index.ts` |
| FR-013 | audit `browser_signout`; existing actions; token/email scans in tests |
| FR-014 | `en.json`, `pl.json`, `errorKeyOf` keys |
| FR-015 | existing `AuthEvent` plus `SignedOut` |

## Project Structure

### Documentation

```text
specs/1953-web-users-admin/
├── spec.md  plan.md  research.md  data-model.md  quickstart.md
├── contracts/client-api.md
└── tasks.md            # next unit
```

### Source code (existing paths; new files marked *new*)

```text
crates/micold-core/src/
├── client_api/messages.rs        # requests, replies, rows, ClaudeAuth, DaemonDetail.claude
├── client_api/classify.rs        # access class of each new request
├── orchestrator/auth.rs          # AuthStore reads; MemoryAuthStore impl
├── orchestrator/token.rs         # Claims.sid
├── orchestrator/signin.rs        # issue sid; rotation keeps family
├── orchestrator/users.rs         # sign_out_browser (audited)
├── protocol/messages.rs          # DaemonMsg::ClaudeAuth, ClientMsg::ClaudeAuthRefresh
└── protocol/version.rs           # 109 -> 110
crates/micold-daemon/src/
├── claude_auth.rs                # new: run `claude auth status`, detect configured credential
├── server.rs                     # send on connect, answer refresh
├── orchestrator/authn.rs         # Principal.family, AuthEvent::SignedOut
├── orchestrator/ws.rs            # handlers, role gates, socket close on SignedOut
├── orchestrator/user_ops.rs      # list_*, sign_out_browser, own-scope unlink
├── orchestrator/db/auth.rs       # SqlAuthStore reads (sqlite + postgres)
└── orchestrator/directory.rs     # claude state in details, refresh request
crates/micold-daemon/tests/orchestrator/ws_admin.rs   # new
packages/protocol/src/            # api.ts, real/RealOrchestratorApi.ts, mock/*, generated/*
packages/protocol/schema/client-api.schema.json       # regenerated
apps/client/src/features/settings/
├── Users.tsx  Invites.tsx  AuditLog.tsx  SignedInBrowsers.tsx  LinkedIdentities.tsx   # new
├── SettingsPage.tsx              # sections `users`, `audit`; account gains browsers, identities
└── DaemonConnections.tsx         # Claude row and refresh
apps/client/src/i18n/{en,pl}.json
docs/user-guide/{web-client,orchestrator-mode}.md
```

**Structure decision**: extend the existing socket API and the `features/settings` style; one
component per screen over `useRequest`, no new package.

## Test strategy (layer per requirement)

| Layer | Covers |
|---|---|
| Core unit (`micold-core`, `mise run test-core`) | `refresh_chains` (families, rotation, revoked, expired), `sid` claim round trip and absence, `sign_out_browser` audit and unknown browser, audit cursor paging (SC-006), `ClaudeAuth` serde, FR-018 (`claude auth status` on connect and on refresh), protocol vectors, classify table completeness |
| Orchestrator integration (`tests/orchestrator/ws_admin.rs`, both store backends where the suite already runs both) | FR-001..004, FR-007a, FR-011, FR-013, FR-015, SC-003 (socket closes), SC-004 (token scan), SC-005 per operation, FR-017 (no device label stored), last-owner race |
| Daemon unit | `claude_auth`: signed in, not signed in, timeout, missing binary, configured credential, never prints a value; link message on connect and on refresh |
| Protocol jest | types, mock/real parity (`mockContract`), vectors, "not available" mapping |
| Client jest (per screen, mock API) | FR-005..010, FR-014, FR-016 (email or unaddressed, no login addressing), FR-017 (times only) (pseudo-locale and catalog parity), empty states, refusals in words, owner-only hiding, copy fallback, card layout class |
| Geometry/visual gates | existing Playwright smoke and screenshot specs extended for the new sections at 360 and 1280 px |
| Stack e2e (Chromium, Firefox, WebKit) | quickstart B: invite round trip, sign-out of another browser, link and unlink, SC-001, SC-002 interaction counts |
| Quickstart B | visual pass and clipboard denial |

## Risks and open points (resolved in tasks, none blocks planning)

- **R-B**: pre-`sid` tokens: current not marked until next rotation; their sockets close within one
  token lifetime rather than at once (R2, R4). Acceptable; documented.
- **R-C** (settled in tasks): refresh rows are never pruned (`db/auth.rs` has no `DELETE FROM
  refresh_tokens`), so a chain's `issued_at` is the min over its rows and stays exact. If pruning
  is added later it must keep the oldest row of a live family.
- **R-D** (settled in tasks): `/auth/link/start` needs no change. The callback already redirects
  with `linked=1` or `error=<owned_by_another|cancelled|failed|rate_limited|refused>`; the client
  maps each to a sentence. A dropped session cookie reads as `refused`/`failed`.
- **R-F** (settled in tasks): `daemon_offline` is a new refusal reason (the directory has none;
  only `StreamEndReason::DaemonOffline` exists on streams); `refresh_claude_auth` adds it.
- **R-E**: tasks must be split to one working day each (Task-size gate): store reads, token/`sid`,
  ws operations, daemon Claude state, protocol/mock, then one task per screen, docs, e2e.

## Complexity Tracking

None.
