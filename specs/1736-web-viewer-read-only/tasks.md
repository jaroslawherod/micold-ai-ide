---

description: "Task list for #1736: web client transcript read-only for viewers"
---

# Tasks: Web client - transcript read-only for viewers

**Input**: Design documents from `specs/1736-web-viewer-read-only/`

**Prerequisites**: plan.md, spec.md, research.md (R1-R7), data-model.md, contracts/viewer-access.md,
quickstart.md

**Tests**: Constitution Principle I: every test task comes before the implementation it covers, and
must be seen failing first.

**Documentation**: Constitution Principle VII: each user-facing milestone updates the user guide in
the same PR.

**Organization**: Phases follow the order of work. The server refusal (US2) ships first: it is the
security property and needs nothing from the client. The client's read-only UI (US1) builds on the
role push from Phase 2. The browser test (US3) grows in each milestone.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an unfinished task)
- **[Story]**: US1, US2, US3 of spec.md

## Path Conventions

- Rust: `crates/micold-core/src/client_api/`, `crates/micold-daemon/src/orchestrator/`,
  `crates/micold-daemon/tests/orchestrator/`
- TypeScript: `packages/protocol/`, `apps/client/src/`, `apps/client/tests/`, `apps/client/e2e/stack/`

---

## Phase 1: Setup

No setup: no new crate, package or dependency (plan *Technical Context*).

---

## Phase 2: Foundational - the role on the socket (FR-001 server side, SC-004 server side)

**Purpose**: the server tells each connection its role on connect and whenever it changes (R2).
US1's client depends on it; US2 does not, but it ships in the same milestone so the client never
sees a half protocol.

- [x] T001 [P] Write failing core unit tests in the `mod tests` of `crates/micold-core/src/client_api/messages.rs`: `ServerBody::AuthOk` serialises to `{"type":"auth_ok","user":{"id":"u1","name":"Ada","role":"viewer"}}` and `ServerBody::RoleChanged` to `{"type":"role_changed","role":"operator"}` (no `id` field on either: both are unsolicited), and both round-trip through `ServerMessage` deserialisation.
- [x] T002 [P] Create `crates/micold-daemon/tests/orchestrator/ws_viewer.rs` and add `mod ws_viewer;` to `crates/micold-daemon/tests/orchestrator/main.rs`. Write failing ws integration tests: (a) `auth_ok.user.role` is the signed-in user's role for each of owner, operator, viewer; (b) event path: `StaticAuthenticator::set_role` (publishes `AuthEvent::Changed`) on an idle viewer connection yields `{"type":"role_changed","role":"operator"}` within 5 s with no client frame sent; (c) tick path: a `TokenAuthenticator` over a `MemoryAuthStore` whose role is changed with `store.set_role` and no `publish` yields `role_changed` within 5 s (R7: about 2 s worst case through `SNAPSHOT_TTL` plus the 1 s tick); (d) request path: after a role change, the next request's reply is preceded by `role_changed`; (e) `role_changed` is sent once per change, not on every tick. Reuse the helpers in `crates/micold-daemon/tests/orchestrator/support.rs` and the sign-in pattern of `ws_auth.rs`; add no copy of them.
- [x] T003 Add `ServerBody::AuthOk { user }` (fields `id: String`, `name: String`, `role: UserRole`, wire shape unchanged from today's hand-built frame) and `ServerBody::RoleChanged { role: UserRole }` in `crates/micold-core/src/client_api/messages.rs`, with doc comments naming when each is sent (contract *Unsolicited messages*). T001 passes.
- [x] T004 In `crates/micold-daemon/src/orchestrator/ws.rs` `serve`, replace the hand-built `json!({"type": "auth_ok", ...})` frame with the typed `ServerBody::AuthOk`. `crates/micold-daemon/tests/orchestrator/ws_auth.rs` passes unmodified.
- [x] T005 In `crates/micold-daemon/src/orchestrator/ws.rs`, change `Connection::revalidate` (today `Result<(), End>`) to also report the refreshed role when it differs from the role held for the connection, store the new role, and have the `serve` loop send `ServerBody::RoleChanged` on all three paths: the 1 s ticker, the user's `AuthEvent::Changed`, and before the reply on the per-request path (R2). T002 passes.
- [x] T006 Regenerate the wire types with `mise run api-types`: `packages/protocol/schema/client-api.schema.json` and `packages/protocol/src/generated/client-api.ts` gain `auth_ok` and `role_changed`; `mise run api-types -- --check` is clean (Principle V). The client ignores `role_changed` until T020.

**Checkpoint**: a connection is told its role on connect and within 5 s of a change.

---

## Phase 3: User Story 2 - The orchestrator refuses a viewer's changing requests (Priority: P1) 🎯 MVP

**Goal**: a viewer bypassing the UI is refused every changing request with `forbidden`; reads and the
five `Follow` kinds are served; owner and operator are unchanged (FR-006..FR-009, SC-002).

**Independent Test**: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_viewer`.

### Tests for User Story 2 (Constitution Principle I)

- [x] T007 [P] [US2] Write failing tests in the `mod tests` of `crates/micold-core/src/client_api/classify.rs`: the set of kinds `classify` marks `Access::Follow` is exactly `open_transcript`, `close_transcript`, `close_terminal`, `close_setup`, `report_view` (FR-006's one list); `open_terminal`, `terminal_input`, `terminal_resize`, `open_setup`, `get_startup_script` and `dismiss_env_notice` stay `Access::Write`.
- [x] T008 [P] [US2] Write failing unit tests in the `mod tests` of `crates/micold-daemon/src/orchestrator/authz.rs`: `may_change(Role::Owner)` and `may_change(Role::Operator)` are true, `may_change(Role::Viewer)` is false.
- [x] T009 [US2] Add failing table-driven tests to `crates/micold-daemon/tests/orchestrator/ws_viewer.rs`, iterating `KINDS` with a minimal valid request per kind and its `classify` result, so a new kind is covered without editing the test: (a) every `Write` kind from a viewer gets `{"type":"error","code":"forbidden","message":"a viewer may not change sessions"}` and nothing runs (no daemon request is made, and the daemon list is not read); (b) the same kinds from an operator and an owner are not refused `forbidden` (they reach `refuse_drive` as today); (c) every `Read` and `Follow` kind from a viewer is not refused `forbidden`; (d) `SettingsWrite` kinds keep today's owner-only refusal; (e) FR-008: a viewer-demoted operator's next `Write` is refused `forbidden` with no reconnect.
- [x] T010 [P] [US2] Move `invite(role)` and `asIdentity(...)` from `apps/client/e2e/stack/signin.spec.ts` into `apps/client/e2e/stack/fixtures.ts`, import them back in `signin.spec.ts` (behaviour unchanged), and add `setRole(userId, role)` beside them, posting to `${CONTROL}/users/<id>/role` (the stack's control hook in `crates/micold-daemon/src/orchestrator/auth_cli.rs`, which stores the role and publishes `AuthEvent::Changed`, R7).
- [x] T011 [US2] Write a failing end-to-end test (Constitution I, real path) in new `apps/client/e2e/stack/viewer.spec.ts`: the owner signs in by the local link and starts a structured session; a second browser context signs in as an invited viewer (`invite("viewer")`, `asIdentity`) and opens it; the viewer sends a prompt through the composer (still mounted before M2): the client's existing error surface shows the refusal, and the owner's transcript shows no new user turn.

### Implementation for User Story 2

- [x] T012 [US2] Add `Access::Follow` to `crates/micold-core/src/client_api/classify.rs` and move the five kinds of T007 to it; `classify` stays an exhaustive match with no wildcard. Update every other `match` on `Access` in the workspace (find them with LSP `findReferences` on `Access`). T007 passes.
- [x] T013 [US2] Add `pub fn may_change(role: Role) -> bool` beside `may_write_settings` in `crates/micold-daemon/src/orchestrator/authz.rs`, and revise decision D1 in its module doc: every visible daemon may be driven by every signed-in owner or operator; a viewer may only read and follow (contract *Requests*). T008 passes.
- [x] T014 [US2] In `crates/micold-daemon/src/orchestrator/ws.rs` `Connection::request`, refuse `Access::Write` for a role where `authz::may_change` is false with `error {code: "forbidden", message: "a viewer may not change sessions"}` **before** `refuse_drive`; run only `refuse_drive` for `Access::Follow` (R1). The role used is the one `revalidate` just refreshed (FR-008). T009 and T011 pass.
- [x] T015 [US2] Update `docs/user-guide/orchestrator-mode.md` *Manage people*: what a viewer may do (read sessions, follow transcripts) and that the orchestrator refuses a viewer's changing requests; owner and operator unchanged.

**Checkpoint**: the security property holds on `main` whatever the client does. A viewer's current
client still shows controls; using one shows the existing error surface (spec *Edge Cases*).

---

## Phase 4: User Story 1 - A viewer reads a session and cannot change it (Priority: P1)

**Goal**: a viewer's web client offers no composer and no changing control; an owner's and
operator's is unchanged; a role change shows within 5 s without a reload (FR-001..FR-005, SC-003,
SC-004).

**Independent Test**: `pnpm --filter @micold/protocol test -- caller`,
`pnpm --filter @micold/client test -- readOnly`, and `viewer.spec.ts` on the e2e stack.

### Session view (acceptance scenarios 1-5)

#### Tests

- [x] T016 [P] [US1] Write failing protocol tests in new `packages/protocol/tests/real/caller.test.ts` against `RealOrchestratorApi` (use the fakes of `packages/protocol/tests/real/RealOrchestratorApi.test.ts` / `packages/protocol/tests/fakes.ts`): `caller.get()` is `"unknown"` before `auth_ok`; follows `auth_ok.user.role`; follows `role_changed.role` and notifies subscribers; an unrecognised role string, or an `auth_ok` without a role, gives `"unknown"`; the role is kept across a socket drop and reconnect until the next `auth_ok`; a new API instance starts at `"unknown"`; `mayChange` is true only for `"owner"` and `"operator"` (data-model *Caller role*).
- [x] T017 [P] [US1] Write failing tests in `packages/protocol/tests/mock.test.ts`: `createMockApi().orchestrator.caller.get()` is `"owner"`; `MockControl.setRole("viewer")` changes it and notifies subscribers (R4).
- [x] T018 [P] [US1] Write failing component tests in new `apps/client/tests/transcript/readOnly.test.tsx` on the mock with `control.setRole`: `WhenMayChange` renders its children for owner and operator and its `fallback` (default nothing) for viewer and unknown; for a viewer the transcript view mounts no composer, effort chip or mode chip, the permission card shows its text with no allow/deny buttons, the session view has no end or rename trigger, and the terminal pane (also when the session is opened straight on its terminal route) shows `ReadOnlyNotice` and records no `openTerminal` call; for owner and operator all are present; `setRole("operator")` on a mounted viewer view shows the composer without a remount, and `setRole("viewer")` hides it again. Existing composer, transcript and session tests are not modified (SC-003).
- [x] T019 [US1] Replace T011's test in `apps/client/e2e/stack/viewer.spec.ts` with failing session-view tests (the refusal stays covered by `ws_viewer.rs`): the owner sends a prompt and the viewer sees it appear (live transcript); the viewer's view has 0 composer inputs and no effort, mode, interrupt, model, end or rename control; a permission prompt (the owner's "ask permission first" prompt, as in `structured.spec.ts` US3-2) shows on the viewer's card with no allow/deny; the viewer's terminal pane shows the read-only notice; the owner's view has the composer and actions. Then `setRole(viewer, "operator")`: the viewer's composer appears within 5 s with no reload; `setRole(viewer, "viewer")`: it vanishes (US1-5, SC-004). Existing `composer*.spec.ts` and `structured.spec.ts` are not modified (SC-003).

#### Implementation

- [x] T020 [US1] Add `CallerRole = UserRole | "unknown"`, `caller: { get(): CallerRole; subscribe(cb): Unsubscribe }` on `OrchestratorApi`, and `export function mayChange(role: CallerRole): boolean` in `packages/protocol/src/api.ts`; set `caller` in `packages/protocol/src/real/RealOrchestratorApi.ts` `handleMessage` from `auth_ok` and `role_changed` per data-model *Caller role* (use the generated types from T006, no hand-written wire type). Add `caller` to the one hand-built `OrchestratorApi` literal, in `packages/protocol/tests/api.test.ts`. T016 passes.
- [x] T021 [US1] In `packages/protocol/src/mock/index.ts`, have `createMockApi` report `"owner"` by default and add `setRole(role: CallerRole)` to `MockControl`, notifying `caller` subscribers. T017 passes.
- [x] T022 [US1] Add `useMayChange(): boolean` in new `apps/client/src/api/useMayChange.ts` (subscribes to `useApi().orchestrator.caller`, returns `mayChange(role)`), and the shared components `apps/client/src/components/WhenMayChange.tsx` (`children`, optional `fallback`) and `apps/client/src/components/ReadOnlyNotice.tsx` (`reason` prop, one wording surface; strings through the client's i18n) with typed props (Principle VIII).
- [x] T023 [US1] Gate the session view with `WhenMayChange`: do not mount `Composer` in `apps/client/src/features/transcript/TranscriptView.tsx`; do not mount the allow/deny buttons in `apps/client/src/features/transcript/PermissionCard.tsx`; do not mount the end and rename triggers or their dialogs in `apps/client/src/features/session/SessionContent.tsx`; mount `ReadOnlyNotice` instead of `TerminalView` in `apps/client/src/features/session/TerminalPanes.tsx` so no `open_terminal` is sent. T018 and T019 pass.
- [x] T024 [US1] Update `docs/user-guide/web-client.md`: a viewer's session view is read only (transcript live, no composer, actions or terminal), and a role change shows within 5 s without a reload. Link it from the viewer paragraph of `docs/user-guide/orchestrator-mode.md`.

**Checkpoint**: a viewer's session view is read only; the rest of the app still offers entry points
the server refuses.

### App-wide entry points (FR-004 remainder)

#### Tests

- [x] T025 [P] [US1] Write failing component tests in new `apps/client/tests/sidebar/readOnly.test.tsx` on the mock with `control.setRole("viewer")`, each with an owner contrast: the sidebar mounts no `SetupTag` and records no `openSetup` call (via `apps/client/src/components/LocationRow.tsx` and `apps/client/src/features/sidebar/Sidebar.tsx`), and offers no new worktree, add/forget project or project setup entry; no new-session entry point (`NewSessionFab`, `AppShell`, `useShellDrawer`); the `newSession` shortcut sends no request; the changes view shows diffs and no review send, set-reviewed, review drawer or in-diff line-comment control; the Settings page shows `ReadOnlyNotice` in place of its sections, so no restart-task, dismiss-env-notice, forget/reconnect-daemon or other settings control is mounted.
- [x] T026 [US1] Add failing app-wide tests to `apps/client/e2e/stack/viewer.spec.ts`, each with an owner contrast: the viewer's sidebar offers no new session, worktree, project or setup action; Alt+N opens nothing; the changes view shows the diff with no review controls; opening the Settings route directly shows the read-only notice.

#### Implementation

- [x] T027 [US1] Do not mount `SetupTag` for a viewer in `apps/client/src/components/LocationRow.tsx` and `apps/client/src/features/sidebar/Sidebar.tsx`, and wrap the sidebar's new worktree, add/forget project and project setup menu entries and dialogs in `WhenMayChange`.
- [x] T028 [US1] Hide the new-session entry points for a viewer in `apps/client/src/components/NewSessionFab.tsx`, `apps/client/src/features/shell/AppShell.tsx` and `apps/client/src/features/shell/useShellDrawer.tsx`; make the `newSession: onNewSession` shortcut binding in `apps/client/src/features/shell/AppShell.tsx` do nothing when `mayChange` is false (`apps/client/src/features/navigation/shortcuts.ts` only holds the shortcut table).
- [x] T029 [P] [US1] Wrap the review controls in `WhenMayChange` where `apps/client/src/features/changes/ChangesView.tsx` mounts them: `ReviewBar` (send), `MarkToggle` (set reviewed), `ReviewDrawer`, and the line-comment trigger inside the diff (components under `apps/client/src/features/review/`); diffs stay readable.
- [x] T030 [P] [US1] Render `ReadOnlyNotice` in place of the sections of `apps/client/src/features/settings/SettingsPage.tsx` for a viewer (R5, decision D3). This covers restart task (`InterruptedTasks.tsx` via `DaemonSettingsSection.tsx`), dismiss env notice and daemon forget/reconnect (`DaemonConnections.tsx`): check with `grep -rn` that none of them is mounted outside `SettingsPage.tsx`. T025 and T026 pass.
- [x] T031 [US1] Update `docs/user-guide/web-client.md`: a viewer sees no new session, worktree, project or setup action, no review controls, and a read-only notice in Settings.

**Checkpoint**: a viewer's web client offers no control FR-006 refuses.

---

## Phase 5: User Story 3 - Viewer behaviour is covered by a browser test (Priority: P2)

US3 has no tasks of its own. Constitution I requires every milestone to ship an end-to-end test
through the real path, so `apps/client/e2e/stack/viewer.spec.ts` is built up in the milestone whose
behaviour it proves: T010 and T011 (M1), T019 (M2), T026 (M3). Together they satisfy US3 scenarios
1-2, FR-010 and SC-001.

---

## Phase 6: Polish & Cross-Cutting Concerns

No code. Left to the close unit (milestones.md rule 4):

- [ ] T032 (§A recorded, §B manual three-browser pass left open: see quickstart.md Results) Run quickstart.md §A and the manual pass of §B in Chromium, Firefox and Safari (WebKit) (Principle VI), and record the results in `specs/1736-web-viewer-read-only/quickstart.md`.

---

## Dependencies & Execution Order

### Phase Dependencies

- **Phase 2 (Foundational)**: none. **Phase 3 (US2)**: none on Phase 2 in code, shipped with it.
- **Phase 4 (US1)**: needs T006 (generated `auth_ok`/`role_changed` types) and T010 (fixtures). The
  app-wide part (T025-T031) needs T022 (`WhenMayChange`, `ReadOnlyNotice`, `useMayChange`).
- **Phase 6**: after everything.

### Within each phase

- Tests first and failing: T001/T002 before T003-T005; T007-T011 before T012-T014; T016-T019
  before T020-T023; T025/T026 before T027-T030.
- T003 before T004, T005 and T006 (typed messages; T006 generates from them).
- T010 before T011 (fixtures); T012 and T013 before T014.
- T020 before T021 and T022 (`CallerRole`, `mayChange`).

### Parallel Opportunities

- T001 and T002; T007, T008 and T010; T016, T017 and T018; T029 and T030.

## Parallel Example: User Story 2

```bash
Task: "Failing classify tests for the Follow set in crates/micold-core/src/client_api/classify.rs"
Task: "Failing may_change tests in crates/micold-daemon/src/orchestrator/authz.rs"
Task: "Move invite/asIdentity into apps/client/e2e/stack/fixtures.ts"
```

---

## Implementation Strategy

### MVP first

Phase 2 + Phase 3: the orchestrator tells each connection its role and refuses a viewer's writes.
That is the security property, and it stands alone on `main`.

### Incremental delivery

1. Server: role push and refusal (M1).
2. Client session view read only, role change live (M2).
3. Client app-wide entry points (M3).
4. Close: quickstart results (T032).

---

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Server refuses viewer writes and pushes the role 🎯 MVP

- **Tasks**: T001–T015
- **Deliverable**: on `main` the orchestrator refuses every changing request from a viewer with `forbidden` (seen in the browser as the existing error surface), serves reads and the five follow kinds, sends `auth_ok` typed and `role_changed` within 5 s of a role change, and the user guide says what a viewer may do.
- **Satisfies**: US2 acceptance scenarios 1–3; FR-001 (server side), FR-006, FR-007, FR-008, FR-009, SC-002, SC-004 (server side)
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_viewer`; `mise run test-core`; `scripts/build-lock.sh cargo test -p micold-daemon authz`; `mise run api-types -- --check`; `pnpm --filter @micold/client exec playwright test -c playwright.stack.config.ts viewer signin` (chromium, firefox and webkit projects)
- **Depends on**: —
- **Tier**: full

### M2 — Viewer's session view is read only

- **Tasks**: T016–T024
- **Deliverable**: a viewer opening a session in the web client sees the live transcript with no composer, chips, permission buttons, end/rename or terminal; owner and operator see it as before; a role change shows or hides the controls within 5 s without a reload.
- **Satisfies**: US1 acceptance scenarios 1–5; US3 acceptance scenarios 1–2 (session view); FR-001 (client side), FR-002, FR-003, FR-004 (session view), FR-005, FR-010, SC-001 (session view), SC-003, SC-004
- **Verify**: `pnpm --filter @micold/protocol test -- caller mock`; `pnpm --filter @micold/client test -- transcript/readOnly`; `pnpm --filter @micold/client exec playwright test -c playwright.stack.config.ts viewer` (all three projects)
- **Depends on**: M1
- **Tier**: full

### M3 — Viewer sees no app-wide changing entry point

- **Tasks**: T025–T031
- **Deliverable**: a viewer's sidebar, shell, shortcuts, changes view and Settings page offer no control the orchestrator would refuse, and no `open_setup` is sent for them.
- **Satisfies**: FR-004 (app-wide entry points: sidebar, new session, setup, review, settings), FR-005, SC-001 (app-wide), US3 acceptance scenarios 1–2 (app-wide)
- **Verify**: `pnpm --filter @micold/client test -- sidebar/readOnly`; `pnpm --filter @micold/client exec playwright test -c playwright.stack.config.ts viewer` (all three projects)
- **Depends on**: M2
- **Tier**: full

Notes: US1 (16 tasks) is split along its acceptance scenarios: M2 holds scenarios 1–5 on the
session view, M3 the remaining FR-004 entry points. US3 has no milestone of its own: its browser
test travels with each milestone (Constitution I). T032 has no code and is left to the close unit.

---

## Phase 7: TDD remediation (from `tdd/verification.md`, verdict FAIL)

The feature is not done until T033 is cleared (finding 1, blocking). T034-T037 are non-blocking.

- [x] T033 [US1] (finding 1, HIGH) Recover the missing M2 red: with `apps/client/src` and `packages/protocol/src` reverted to the pre-M2 base and the M2 tests (`packages/protocol/tests/real/caller.test.ts`, `packages/protocol/tests/mock.test.ts`, `apps/client/tests/transcript/readOnly.test.tsx`) kept, run them and record the failing names in `tdd/cycle-log.md` under M2, replacing "not observed". Prove it with `pnpm --filter @micold/protocol test -- caller mock && pnpm --filter @micold/client test -- transcript/readOnly` red on the reverted tree and green on `main`; restore the tree and confirm `git status` is clean.
- [x] T034 (gate deleted, no mutant possible) [US1] (finding 2, MED) Either add a jest case in `apps/client/tests/sidebar/readOnly.test.tsx` that fails when `apps/client/src/features/changes/ChangesView.tsx:236` loses `!mayChange ||` (the `control` editor gate, reachable by a viewer), or delete the redundant gate with a comment. Prove it with the mutant (drop `!mayChange || `, run `pnpm --filter @micold/client test -- sidebar/readOnly`, expect a failure, restore).
- [x] T035 [US2] (finding 3, MED) In `crates/micold-daemon/tests/orchestrator/ws_viewer.rs` (the `every_kind` tests, ~L128-166) assert the Write set is non-empty and, for the Read/Follow arm, assert a positive outcome (a specific reply type or non-error) rather than `code != "forbidden"`. Prove it with `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_viewer`.
- [ ] T036 (left as follow-up: needs a production hook) [US2] (finding 4, MED) Replace the fixed 2500 ms sleep in `ws_viewer.rs::a_role_change_is_pushed_once_not_on_every_tick` with a wait on a condition (for example, tick the revalidation by an explicit request and assert the next frame is `pong`). Prove it with `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_viewer`.
- [ ] T037 (left as follow-up: needs CI e2e) [US3] (findings 5, 6, LOW) Split `apps/client/e2e/stack/viewer.spec.ts` into independent tests if invites can be minted per test, and add the changes view's `review-mark` and `diff-comment-line` to the owner contrast. Prove it with `pnpm --filter @micold/client exec playwright test -c playwright.stack.config.ts viewer` (CI).
