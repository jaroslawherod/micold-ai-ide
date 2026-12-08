# Tasks: Web client owner screens for users, invites, audit and signed-in browsers (#1953)

**Input**: `specs/1953-web-users-admin/` (spec, plan, research, data-model, contracts/client-api.md, quickstart)

**Tests**: mandatory (Constitution I): in every phase the test tasks come first and must fail before the code task that follows them. **Docs**: each story ends with its user-guide task (Constitution VII).

**Format**: `[ID] [P?] [Story] Description with path`. Each task is about one working day. `[P]` tasks touch disjoint files.

**Paths**: core `crates/micold-core/src`, orchestrator `crates/micold-daemon/src/orchestrator` (`ws.rs`, `user_ops.rs`, `db/auth.rs`, `directory.rs`, `authn.rs`), tests `crates/micold-daemon/tests/orchestrator/ws_admin.rs`, protocol `packages/protocol/src`, client `apps/client/src/features/settings`, `apps/client/tests/settings`.

Each new request follows the same recipe: type in `client_api/messages.rs`, access class in `client_api/classify.rs`, handler in `ws.rs` + `user_ops.rs`, regenerate `packages/protocol/schema/client-api.schema.json` and `generated/*` with `mise run api-types`, then `api.ts`, `real/RealOrchestratorApi.ts` (an `unknown request type` error maps to "not available on this orchestrator"), `mock/index.ts`.

## Phase 1: Foundational shared UI

- [ ] T001 [P] Jest tests for a shared `ConfirmDialog` (title, named target, confirm, cancel, fits a 360 px viewport) in `apps/client/tests/components/ConfirmDialog.test.tsx`
- [ ] T002 Implement `ConfirmDialog` with typed props in `apps/client/src/components/ConfirmDialog.tsx`, reusing `apps/client/src/components/AppDialog.tsx`, the dialog `features/settings/EnrollmentTokens.tsx` uses (R9)

## Phase 2: User Story 1 - See and manage users (P1) 🎯 MVP

**Goal**: an owner lists active users with identities, changes roles, removes users. **Independent test**: owner changes one role and removes another, reload shows both; viewer gets `forbidden` and no entry.

- [ ] T003 [P] [US1] Core tests: `MemoryAuthStore::identities` (active users only, email, verified), `ListUsers`/`UserRow`/`IdentityRow` serde round trip, classify table is owner-only for `list_users`, in `crates/micold-core/src/orchestrator/auth.rs` and `client_api/messages.rs` tests
- [ ] T004 [US1] `AuthStore::identities`: trait and `MemoryAuthStore` in `orchestrator/auth.rs`, `SqlAuthStore` sqlite and postgres in `db/auth.rs`
- [ ] T005 [US1] `ListUsers`, `UserRow`, `IdentityRow` in `client_api/messages.rs`; owner-only class in `client_api/classify.rs`
- [ ] T006 [P] [US1] Orchestrator tests in `ws_admin.rs` (new; register `mod ws_admin;` in `crates/micold-daemon/tests/orchestrator/main.rs`): `list_users` as owner/operator/viewer (`forbidden` before any read), removed user absent, `subject` only on the asker's own rows, role change applies on next message, last-owner refusal, two owners demoting each other at once leave exactly one success and one `last_owner`, removal closes sockets and fails refresh (US1 scenarios 1-5, FR-011, FR-015, SC-005)
- [ ] T007 [US1] `list_users` handler in `orchestrator/ws.rs` and `user_ops.rs`, dropping the subject of other users' identities
- [ ] T008 [P] [US1] Protocol jest in `packages/protocol/tests`: `listUsers` typed, mock/real parity (`mockContract`), "not available" mapping for an old orchestrator
- [ ] T009 [US1] `mise run api-types`; `listUsers` in `api.ts`, `real/RealOrchestratorApi.ts`, `mock/index.ts`
- [ ] T010 [P] [US1] Client tests in `apps/client/tests/settings/Users.test.tsx`: rows, role change, remove through `ConfirmDialog` naming the user, last-owner sentence, `unknown_user` refresh, empty state, card layout below 600 px, owner-only entry hidden, deep link shows the not-allowed state
- [ ] T011 [US1] `Users.tsx`; sections `users` in `SettingsPage.tsx` (owner-only filtering); `en.json`/`pl.json` strings and refusal keys in `errorKeyOf`
- [ ] T012 [US1] User guide: users screen in `docs/user-guide/web-client.md`

**Checkpoint**: M1 deliverable works end to end against the mock and the orchestrator.

## Phase 3: User Story 2 - Invite a user (P1)

The link is shown with the existing `apps/client/src/components/CopyField.tsx` (copy control, clipboard-denied fallback, value shown only while mounted); no new shared component.

**Goal**: an owner creates an invite, sees its link once, and lists invites. **Independent test**: invite `a@example.com`, copy the link, reload: listed open without the token.

- [ ] T013 [P] [US2] Core tests: `MemoryAuthStore::invites` newest first, `InviteRow` derives `expired`/`redeemed` and has no token or hash, serde round trip, class owner-only
- [ ] T014 [US2] `AuthStore::invites` (`auth.rs`, `db/auth.rs`); `ListInvites`, `InviteRow` in `messages.rs`; class in `classify.rs`
- [ ] T015 [P] [US2] `ws_admin.rs`: `list_invites` refusals and shape; after `invite_create`, no token or invitee email in any reply, log capture or audit row (SC-004, FR-013); an unaddressed invite lists as "any verified identity"; invalid email and TTL outside 60 s to 30 days refused (US2.3)
- [ ] T016 [US2] `list_invites` handler in `ws.rs`/`user_ops.rs`
- [ ] T017 [P] [US2] Protocol jest: `listInvites` typed, parity, vectors, old-orchestrator "not available" mapping
- [ ] T018 [US2] `mise run api-types`; `listInvites` in `api.ts`, `real/`, `mock/`
- [ ] T019 [P] [US2] Client tests `Invites.test.tsx`: form (role, email, lifetime default one week, unaddressed link option so the email is optional, no GitHub-login field), link shown once through `CopyField` and gone after the dialog closes, no logger receives the link (SC-004), list with open/redeemed/expired and no copy on expired, refusal sentences
- [ ] T020 [US2] `Invites.tsx` in `SettingsPage.tsx` (owner-only), i18n
- [ ] T021 [US2] User guide: invites in `docs/user-guide/web-client.md`

## Phase 4: User Story 3 - Link a second identity (P2)

**Goal**: any user links GitHub or Google and unlinks their own identities. **Independent test**: link Google, unlink GitHub, last unlink refused.

- [ ] T022 [P] [US3] Tests: classify moves `identity_unlink` to `Access::Write` and puts `list_identities` in `Access::Read` (`classify.rs` tests); `ws_admin.rs`: operator and viewer unlink an own identity, another user's subject gives `unknown_identity`, last gives `last_identity`, `list_identities` returns own rows with `subject` (SC-005, FR-007a)
- [ ] T023 [US3] `ListIdentities` in `messages.rs`; classify changes; replace the owner gate in the `identity_unlink` handler with the own-identity check (`ws.rs`, `user_ops.rs`)
- [ ] T024 [P] [US3] Protocol jest: `listIdentities`, `unlinkIdentity` for non-owners, parity, old-orchestrator "not available" mapping
- [ ] T025 [US3] `mise run api-types`; `listIdentities` in `api.ts`, `real/`, `mock/`
- [ ] T026 [P] [US3] Client tests `LinkedIdentities.test.tsx`: list, "Link GitHub/Google" navigates to `/auth/link/start`, return `linked=1` (identity audited `identity_link` by the existing flow) and `error=owned_by_another|cancelled|failed|rate_limited|refused` each shown as a sentence while staying signed in, including a return that lost its session cookie, unlink with `last_identity` and `unknown_identity` sentences
- [ ] T027 [US3] `LinkedIdentities.tsx`; account section in `SettingsPage.tsx`; return-query handling in the app's auth return code; i18n
- [ ] T028 [US3] User guide: linking in `docs/user-guide/web-client.md`

## Phase 5: User Story 4 - Read the audit log (P2)

**Goal**: an owner pages through the audit trail. **Independent test**: invite, role change, remove: three entries, newest first, no token or typed text.

- [ ] T029 [P] [US4] Core and orchestrator tests: `list_audit` pages of 50 over 10,000 rows without repeat or gap (SC-006), `limit` clamped 1..=50, `next_before` only on a full page, empty trail, `forbidden` for non-owners, no email, token or typed text in `detail` (`ws_admin.rs`, `client_api/messages.rs` tests)
- [ ] T030 [US4] `ListAudit`, `AuditRow` in `messages.rs`; class owner-only; handler over `AuditStore::recent` in `ws.rs`/`user_ops.rs`
- [ ] T031 [P] [US4] Protocol jest: `listAudit` typed, cursor, parity, old-orchestrator "not available" mapping
- [ ] T032 [US4] `mise run api-types`; `listAudit` in `api.ts`, `real/`, `mock/`
- [ ] T033 [P] [US4] Client tests `AuditLog.test.tsx`: newest first, readable action names (catalog parity, pseudo-locale), actor shown as user name when known, "older" paging, empty state
- [ ] T034 [US4] `AuditLog.tsx`; section `audit` in `SettingsPage.tsx` (owner-only); i18n
- [ ] T035 [US4] User guide: audit log in `docs/user-guide/web-client.md`

## Phase 6: User Story 5 - Signed-in browsers (P2)

**Goal**: list and sign out browsers; the signed-out browser's sockets close. **Independent test**: two browsers; the first signs the second out; the second's refresh fails and its socket closes.

- [ ] T036 [P] [US5] Core tests: `Claims.sid` round trip and absence of the field when `None`; sign-in issues `sid` and rotation keeps the family (`orchestrator/token.rs`, `signin.rs`); `refresh_chains` families, rotation, revoked, expired (`auth.rs`); `sign_out_browser` audit `browser_signout` and `unknown_browser` (`users.rs`)
- [ ] T037 [US5] `Claims.sid` (`token.rs`); `signin.rs` issues it and rotation keeps the family
- [ ] T038 [US5] `AuthStore::refresh_chains` (memory in `auth.rs`, sqlite and postgres in `db/auth.rs`, one grouped query); `sign_out_browser` in `users.rs`
- [ ] T039 [P] [US5] `ws_admin.rs`: `list_browsers` for self, owner for another user, non-owner for another user `forbidden`, current marked by `sid`, pre-`sid` token marks none and its sockets end within one token lifetime (spec SC-003 qualified); `sign_out_browser` revokes the family, refresh fails, sockets close within 5 s (SC-003), the current one may be signed out, no device label stored (FR-017), `unknown_browser`
- [ ] T040 [US5] `ListBrowsers`, `SignOutBrowser`, `BrowserRow` in `messages.rs`; classes `Read` and `Write` in `classify.rs`; `Principal.family` and `AuthEvent::SignedOut` in `authn.rs`
- [ ] T041 [US5] `list_browsers` and `sign_out_browser` handlers in `ws.rs`/`user_ops.rs`; sockets of the family close on `SignedOut`; for a pre-`sid` token (no family) the sockets of that user's sessions end within one access-token lifetime
- [ ] T042 [P] [US5] Protocol jest: `listBrowsers`, `signOutBrowser`, parity, old-orchestrator "not available" mapping
- [ ] T043 [US5] `mise run api-types`; both calls in `api.ts`, `real/`, `mock/`
- [ ] T044 [P] [US5] Client tests `SignedInBrowsers.test.tsx`: times only, current marked, sign out, signing out the current returns to sign-in, owner views another user's browsers, empty state
- [ ] T045 [US5] `SignedInBrowsers.tsx` in the account section and an owner per-user entry from `Users.tsx`; i18n
- [ ] T046 [US5] User guide: signed-in browsers in `docs/user-guide/web-client.md`

## Phase 7: User Story 6, orchestrator and daemon side (P3)

**Goal**: the orchestrator knows each daemon's Claude Code sign-in state. **Independent test**: `list_daemon_details` rows carry `claude`; an offline daemon reads unknown.

- [ ] T047 [P] [US6] Daemon unit tests in `crates/micold-daemon/src/claude_auth.rs` (new): signed in, not signed in, timeout, missing binary, configured API key or provider credential, never prints or returns a credential value
- [ ] T048 [US6] `claude_auth` module: run `claude auth status`, detect a configured credential from configuration
- [ ] T049 [P] [US6] Core tests: `ClaudeAuth` serde, classify owner-only for `refresh_claude_auth`, `DaemonMsg::ClaudeAuth`/`ClientMsg::ClaudeAuthRefresh` round trip in `protocol/messages.rs` tests, `PROTOCOL_VERSION` 110, old-daemon vector in `packages/protocol/tests/vectors`
- [ ] T050 [US6] `ClaudeAuth`, `DaemonDetail.claude` and `RequestBody::RefreshClaudeAuth { daemon }` in `client_api/messages.rs`; owner-only class in `classify.rs`; `mise run api-types` regenerates `client-api.schema.json` and `generated/*` so the schema test stays green on `main`
- [ ] T051 [US6] `DaemonMsg::ClaudeAuth`/`ClientMsg::ClaudeAuthRefresh` gated on the `claude-auth/1` announcement (`protocol/messages.rs`), `PROTOCOL_VERSION` 109 to 110 (`protocol/version.rs`), vector file
- [ ] T052 [P] [US6] Link tests in `crates/micold-daemon/tests/orchestrator/link.rs`: daemon sends its state after `Welcome` and on refresh; a daemon without `claude-auth/1` is never sent the refresh; state drops to unknown when the link closes; `ws_admin.rs`: `refresh_claude_auth` owner-only, `daemon_offline` for an offline daemon, `timeout` after 15 s
- [ ] T053 [US6] `crates/micold-daemon/src/server.rs` sends the state on connect and answers refresh
- [ ] T054 [US6] `orchestrator/directory.rs` keeps the state map and fills `DaemonDetail.claude`; `refresh_claude_auth` handler (owner-only, not audited: it changes no state) adds the new refusal reason `daemon_offline` (`ws.rs`)

## Phase 8: User Story 6, client side (P3)

- [ ] T055 [P] [US6] Protocol jest: `refreshClaudeAuth`, `claude` on daemon details, absent reads as unknown, parity, old-orchestrator "not available" mapping
- [ ] T056 [US6] `refreshClaudeAuth` in `api.ts`, `real/`, `mock/` (types already generated in T050)
- [ ] T057 [P] [US6] Client tests: `DaemonConnections` shows signed in, not signed in (sign-in is done on that daemon), API key / provider credential, unknown; "Refresh" re-asks; `daemon_offline` sentence
- [ ] T058 [US6] Claude row and refresh in `DaemonConnections.tsx`; i18n
- [ ] T059 [US6] User guide: Claude state in `docs/user-guide/orchestrator-mode.md` and `web-client.md`

## Phase 9: Cross-cutting browser verification

- [ ] T060 [P] Playwright smoke and screenshot specs for the new sections at 360 and 1280 px (existing `mise` e2e tasks)
- [ ] T061 Stack e2e (Chromium, Firefox, WebKit), invite flow: quickstart B steps 2-3 (invite round trip, redeem in a second context, role change, removal closes the socket within 5 s), SC-001 timing
- [ ] T062 Stack e2e, sign-in flows: quickstart B steps 4-5 (sign out another browser, link and unlink through the fake IdP, last-identity refusal, a provider return that lost its cookie)
- [ ] T063 Stack e2e, read screens: quickstart B steps 6, 7, 9 (audit paging over 120 seeded rows, Claude states with a stubbed `claude`, viewer deep link) and the SC-002 interaction counts

## Dependencies and order

- T001-T002 first (used by T011 and later screens). Within a story: tests, then code, then client, then docs.
- US1 and US2 are P1. US3, US4, US5 each need only M1 (`SettingsPage` sections, `ConfirmDialog`) and are independent of each other. US5 follows US4 only by milestone order. US6 orchestrator side needs nothing from the screens; its client side needs T050-T054.
- Polish (quickstart section B results, task ticks) is left to the close unit.

## Implementation Strategy

MVP first: M1 ships the users screen against the new `list_users`. Each later milestone adds one story as a vertical slice (types, store, handler, protocol, screen, docs) so `main` stays green and observable after every merge.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Users screen 🎯 MVP

- **Tasks**: T001–T012
- **Deliverable**: an owner opens Settings > Users, sees active users with roles and identities, changes a role and removes a user; operators and viewers get `forbidden` and no entry.
- **Satisfies**: US1 acceptance scenarios 1–5; FR-001, FR-005, FR-011, FR-012, FR-014, FR-015
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_admin`; `pnpm --filter @micold/client test settings/Users`; `pnpm --filter @micold/protocol test`
- **Depends on**: —
- **Tier**: full

### M2 — Invites

- **Tasks**: T013–T021
- **Deliverable**: an owner creates an invite, sees its link once with a copy control, and lists open, redeemed and expired invites without any token.
- **Satisfies**: US2 acceptance scenarios 1–4; FR-002, FR-006, FR-013 (invite part), FR-016; SC-004
- **Verify**: `ws_admin` invite tests; `pnpm --filter @micold/client test settings/Invites`
- **Depends on**: M1
- **Tier**: full

### M3 — Link and unlink identities

- **Tasks**: T022–T028
- **Deliverable**: any signed-in user links a second provider, sees their identities and unlinks their own, with each refusal in words; operators and viewers can unlink their own.
- **Satisfies**: US3 acceptance scenarios 1–4; FR-007, FR-007a
- **Verify**: `ws_admin` unlink tests; `pnpm --filter @micold/client test settings/LinkedIdentities`
- **Depends on**: M1
- **Tier**: full

### M4 — Audit log

- **Tasks**: T029–T035
- **Deliverable**: an owner reads the audit trail newest first and pages back 50 at a time with names for known actors.
- **Satisfies**: US4 acceptance scenarios 1–4; FR-003, FR-008; SC-006
- **Verify**: `ws_admin` audit paging test; `pnpm --filter @micold/client test settings/AuditLog`
- **Depends on**: M1
- **Tier**: full

### M5 — Signed-in browsers

- **Tasks**: T036–T046
- **Deliverable**: a user lists their signed-in browsers (an owner anyone's) and signs one out; that browser's refresh fails and its sockets close within 5 s.
- **Satisfies**: US5 acceptance scenarios 1–4; FR-004, FR-009, FR-013, FR-017; SC-003
- **Verify**: `ws_admin` browser tests; `pnpm --filter @micold/client test settings/SignedInBrowsers`
- **Depends on**: M1
- **Tier**: full

### M6 — Daemon Claude state on the orchestrator

- **Tasks**: T047–T054
- **Deliverable**: each daemon reports its Claude Code sign-in state over the link (protocol 110) and `list_daemon_details` carries it; the owner can ask for a refresh; no UI yet (the row ships in M7).
- **Satisfies**: US6 acceptance scenarios 1–4 (data side); FR-010, FR-018
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon claude_auth`; `... --test orchestrator ws_admin claude`; `mise run test-core`
- **Depends on**: —
- **Tier**: full

### M7 — Claude state in the daemons list

- **Tasks**: T055–T059
- **Deliverable**: the daemons list shows "Claude: signed in / not signed in / API key / provider credential / unknown" per daemon with a Refresh control.
- **Satisfies**: US6 acceptance scenarios 1–4; FR-010
- **Verify**: `pnpm --filter @micold/client test settings/DaemonConnections`; `pnpm --filter @micold/protocol test`
- **Depends on**: M6
- **Tier**: full

### M8 — Browser verification

- **Tasks**: T060–T063
- **Deliverable**: Playwright geometry and stack e2e cover every new screen on Chromium, Firefox and WebKit at 360 and 1280 px.
- **Satisfies**: SC-001, SC-002; quickstart B steps 2–9; spec edge cases on narrow screens and clipboard denial
- **Verify**: `mise run client-e2e` (T060) and `mise run client-e2e-stack` (T061–T063)
- **Depends on**: M2, M3, M4, M5, M7
- **Tier**: full
