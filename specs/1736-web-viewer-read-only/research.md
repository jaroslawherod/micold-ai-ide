# Research: Web client - transcript read-only for viewers (#1736)

Each decision: what was chosen, why, and what was rejected. Code references are to `main` as of
2026-12-09.

## R1 - Where the viewer refusal lives on the server

**Decision**: Split today's `Access::Write` in `crates/micold-core/src/client_api/classify.rs` into
two variants: `Access::Follow` for the viewer-allowed set of FR-006 (`open_transcript`,
`close_transcript`, `close_terminal`, `close_setup`, `report_view`) and `Access::Write` for every
other changing kind. `ws.rs` `Connection::request` then refuses `Access::Write` for a viewer with
`error {code: "forbidden"}` through a new `authz::may_change(role)` (owner and operator: yes; viewer:
no), **before** the daemon-visibility check (`refuse_drive`), and runs only `refuse_drive` for
`Access::Follow`.

**Rationale**: `classify` is already the one exhaustive table (no wildcard) that every request kind
must pass to compile; putting the viewer set there keeps one list for US2, FR-006, FR-007 and SC-002,
and a new request kind cannot be added without being placed in or out of it. `authz.rs` is where the
role rules live (`may_write_settings`, `may_manage_users`), so the role predicate goes beside them.
Checking the role before `refuse_drive` means a viewer's write never triggers the daemon list read
and the refusal is the same whatever the daemon.

**Alternatives considered**:
- A `viewer_allowed(&RequestBody) -> bool` function beside `classify`: a second table that can drift
  from the first, and a wildcard arm would let a new kind slip through unclassified. Rejected.
- Checking the role inside every handler: dozens of call sites, easy to miss one. Rejected.
- Making the viewer-allowed kinds `Access::Read`: `open_transcript` and friends still need the
  daemon-visibility check that `Read` skips. Rejected.

## R2 - How a role change reaches the client (SC-004, FR-001)

**Decision**: Two typed unsolicited server messages, both added to `ServerBody` in
`crates/micold-core/src/client_api/messages.rs` so the TypeScript types are generated (Principle V):

- `auth_ok {user: {id, name, role}}` - the existing hand-built JSON frame in `ws.rs` `serve`,
  replaced by a typed `ServerBody::AuthOk` with the same wire shape (no behaviour change; the
  `ws_auth.rs` test that reads it keeps passing).
- `role_changed {role}` - new. Sent by the connection whenever the role it holds for the user
  changes, whatever detected it.

`Connection::revalidate` already refreshes the role from `Authenticator::current` on three paths:
the 1-second ticker, an `AuthEvent::Changed` for this user (published by `user_set_role`), and
before every request. It is changed to return the new role when it differs from the one held; the
`serve` loop then sends `role_changed` before anything else on that path (on the request path,
before the reply, so the client hides controls before it sees the `forbidden`). Worst-case latency
is the 1-second tick (another orchestrator replica changed the role) plus delivery; the same-process
event path is immediate. Both are well inside 5 s.

**Rationale**: the mechanism to notice a change already exists and runs every second; only the
notification is missing. Pushing on the open socket needs no new endpoint and no client polling.
Typing `auth_ok` fixes a gap where the client could not read the role without hand-written wire
types.

**Alternatives considered**:
- Client polls a `whoami` request every few seconds: a new Read kind, traffic on every idle socket,
  and latency bounded by the poll period. Rejected.
- Close the socket on a role change so the client reconnects and reads `auth_ok` again: drops every
  open transcript, terminal and subscription, visible as a reconnect banner. Rejected.
- Carry the role in the `changes` feed: the feed is shared by all users; a role is per connection.
  Rejected.

## R3 - What the client holds, and what it assumes before it knows

**Decision**: `OrchestratorApi` (`packages/protocol/src/api.ts`) gains a `caller` observable shaped
like `connection`: `caller: { get(): CallerRole; subscribe(cb): Unsubscribe }` with
`CallerRole = "owner" | "operator" | "viewer" | "unknown"`. `RealOrchestratorApi.handleMessage`
sets it from `auth_ok.user.role` and `role_changed.role`; any value it does not recognise maps to
`unknown`. A pure function `mayChange(role: CallerRole): boolean` (`true` only for `owner` and
`operator`) is the one rule the UI asks. The last known role is kept across a reconnect of the same
API instance and replaced by the next `auth_ok`; a new API instance (sign-in, sign-out) starts at
`unknown`.

**Rationale**: FR-002 fails closed: `unknown` is not `mayChange`. Keeping the last known role across
a transient drop avoids hiding and re-showing the composer on every network blip; a demotion during
the drop is still enforced by the server (FR-008) and reaches the UI with the next `auth_ok`. One
predicate keeps every control's rule identical.

**Alternatives considered**:
- Reset to `unknown` on every disconnect: correct but flickers the whole UI on each reconnect.
  Rejected.
- Reuse `UserRole` without `unknown`, defaulting to `"viewer"`: loses the difference between "told
  viewer" and "not told yet", which the UI may word differently. Rejected.
- Capabilities list sent by the server (`may: ["send_prompt", ...]`): more exact but a much bigger
  contract than three roles need. Rejected; can be added later without breaking this one.

## R4 - The mock API's default role

**Decision**: `createMockApi` (`packages/protocol/src/mock/index.ts`) reports `owner` by default and
`MockControl` gains `setRole(role: CallerRole)`, which notifies `caller` subscribers.

**Rationale**: SC-003 requires the existing composer and action tests to pass unmodified; they run
on the mock. Defaulting the mock to owner keeps them as they are, while the real client defaults to
`unknown` (fail closed). Component tests for the viewer call `control.setRole("viewer")`.

**Alternatives considered**: mock defaults to `unknown` like the real client: every existing test
would need a role set first, breaking SC-003. Rejected.

## R5 - How the UI hides controls

**Decision**: One hook and one shared component, both new:

- `useMayChange(): boolean` in `apps/client/src/api/` (beside `ApiProvider.tsx`'s `useApi`),
  subscribing to `orchestrator.caller` and returning `mayChange(role)`.
- `<WhenMayChange fallback?>{children}</WhenMayChange>` in `apps/client/src/components/`, which
  renders `children` only when the caller may change, else `fallback` (default: nothing). Controls
  are therefore absent from the tree, not hidden by style (spec *Edge Cases*: assistive tech).
- `<ReadOnlyNotice reason />` in `apps/client/src/components/`, the one wording surface for "you are
  a viewer" where a whole pane is replaced (terminal pane, setup pane, settings writes).

Call sites (from the client inventory, paths under `apps/client/src/`):

| Control (FR-004) | Where | Treatment |
|---|---|---|
| Composer, effort chip, mode chip | `features/transcript/TranscriptView.tsx` (mounts `Composer`) | not mounted for a viewer |
| Permission allow/deny | `features/transcript/PermissionCard.tsx` | card shown, buttons not mounted |
| End session, rename | `features/session/SessionContent.tsx` (mounts `EndSessionDialog`, `RenameDialog` and their triggers) | triggers not mounted |
| Setup tag (follows a location's setup run on mount: `open_setup`) | `components/LocationRow.tsx`, `features/sidebar/Sidebar.tsx` (mount `features/setup/SetupTag.tsx`, which calls `useSetupRun.ts` -> `follows.ts` `followSetup`) | `SetupTag` not mounted for a viewer, so no `open_setup` is sent, on mount or on reconnect |
| Terminal pane | `features/session/TerminalPanes.tsx` (mounts `TerminalView.web.tsx`) | `ReadOnlyNotice` in its place; no `open_terminal` sent |
| New session | `components/NewSessionFab.tsx`, `features/shell/AppShell.tsx`, `useShellDrawer.tsx`, shortcut `newSession` in `features/navigation/shortcuts.ts` | entry points not mounted; the shortcut handler does nothing for a viewer |
| New worktree, add/forget project, project setup (run/stop/edit, setup output) | `features/sidebar/Sidebar.tsx` | menu entries and dialogs not mounted |
| Review edit, set reviewed, send | `features/changes/ChangesView.tsx` via `features/review/useReview.ts` | controls not mounted; diffs stay readable |
| Settings writes, restart task, dismiss env notice, daemon forget/reconnect/revoke, startup script, tokens, projects | `features/settings/SettingsPage.tsx` | the page shows `ReadOnlyNotice` in place of its sections for a viewer |

Interrupt and model switch: the client has no such control and the API no such method today, so
there is nothing to hide; the browser test asserts their absence anyway (SC-001).

**Rationale**: one predicate and one wrapper give every control the same rule and keep the change at
each call site to one element (Principle VIII). Replacing the Settings page as a whole is the
smallest change that offers a viewer no settings write: nearly every section there writes, and
gating ~20 forms one by one would be a large diff for little reading value.

**Alternatives considered**:
- Disable controls with a tooltip instead of removing them: the spec allows it, but a disabled
  composer still invites typing and is announced by assistive tech. Rejected.
- Gate per settings form: possible follow-up if viewers need to read settings. Rejected for now.
- Pass `mayChange` down as props from the shell: threads a flag through many layers. Rejected.

## R6 - Test layers

**Decision**:

| Requirement | Layer | Where |
|---|---|---|
| FR-006, FR-007, FR-009, SC-002 | core unit: `classify` places every kind (`Follow` set exact); daemon unit: `authz::may_change` per role | `crates/micold-core/src/client_api/classify.rs` tests, `crates/micold-daemon/src/orchestrator/authz.rs` tests |
| FR-006, FR-007, FR-008, FR-009, SC-002 | orchestrator ws integration: every `Write` kind refused `forbidden` for a viewer and not for operator/owner; every `Read` and `Follow` kind not refused for a viewer; a demotion refuses the next write | new `crates/micold-daemon/tests/orchestrator/ws_viewer.rs` (`StaticAuthenticator`, `set_role`), table driven from `KINDS` + `classify` so a new kind is covered |
| FR-001, SC-004 (server) | ws integration: `auth_ok` carries the role; `StaticAuthenticator::set_role` (publishes `AuthEvent::Changed`) yields `role_changed` within 5 s with no client frame; tick path: `TokenAuthenticator` + `MemoryAuthStore`, `store.set_role` with no event, `role_changed` within 5 s | same file |
| FR-001, FR-002 (client) | protocol unit: `caller` is `unknown` before `auth_ok`, follows `auth_ok` and `role_changed`, maps an unknown string to `unknown`, survives a reconnect; mock defaults to owner | `packages/protocol/tests/real/caller.test.ts` (new), `packages/protocol/tests/mock.test.ts` |
| FR-003, FR-004, FR-005 | client component tests on the mock with `control.setRole`, including that a viewer's sidebar records no `openSetup` and its session no `openTerminal` call | new `apps/client/tests/transcript/readOnly.test.tsx` (`WhenMayChange`, transcript, permission card, session actions, terminal pane) and `apps/client/tests/sidebar/readOnly.test.tsx` (sidebar, new session, shortcut, changes, settings) |
| FR-010, SC-001, SC-003, US1-5 | Playwright on the e2e stack: viewer vs owner, live transcript still updates, role raised while open | new `apps/client/e2e/stack/viewer.spec.ts`, grown in each milestone (Constitution I: every milestone ships an end-to-end test); existing `composer*.spec.ts` unchanged |

**Rationale**: the server rule is the security property, so it gets the exhaustive table test; the
UI rule is one predicate, tested once, plus each call site's presence/absence.

## R7 - Signing in a viewer in the browser test

**Decision**: Move `invite(role)` and `asIdentity(...)` from `apps/client/e2e/stack/signin.spec.ts`
into `apps/client/e2e/stack/fixtures.ts` and reuse them in `viewer.spec.ts`: the owner signs in by
the local link and starts a structured session; a second browser context signs in as an invited
viewer through the fake provider. The role raise of US1-5 uses the stack's control hook
(`POST ${CONTROL}/users/<id>/role`, `crates/micold-daemon/src/orchestrator/auth_cli.rs`, which calls
`store.set_role`, then publishes `AuthEvent::Changed`) through a new fixture helper
`setRole(user, role)` beside `invite()`. So `viewer.spec.ts` exercises the `AuthEvent::Changed` path
of SC-004 end to end. The 1 s tick path (a role changed by another replica, so no event reaches this
one) is covered in `ws_viewer.rs` with a `TokenAuthenticator` over a `MemoryAuthStore` whose role is
changed by `store.set_role` without `publish` (as the `authn.rs` unit test at its `set_role` case
does), expecting `role_changed` within 5 s. `TokenAuthenticator` caches a user's snapshot for
`SNAPSHOT_TTL` (1 s), so on this path the change shows after the cache expires and the next 1 s
tick: about 2 s worst case, inside the 5 s bound.

**Rationale**: the helpers exist; duplicating them would fail `mise run duplication`.

**Alternatives considered**: a stack flag that signs everyone in as a viewer: cannot show owner and
viewer side by side (US3). Rejected.
