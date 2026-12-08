# Feature Specification: Web client owner screens for users, invites, roles, identities, audit log and signed-in browsers

**Feature Branch**: `feat/1953_triage-web-users-daemons`

**Created**: 2026-12-08

**Status**: Clarified

**Input**: Issue #1953 (part of #1722, M4b; depends on #1734, #1735; covers FR-032 and FR-036 of `specs/1722-rn-client-k8s/spec.md`): owner screens in the web client (`apps/client`) to invite a user, change roles, remove users, link a second sign-in identity, read the audit log, list signed-in browsers and sign one out, and show each daemon's Claude Code sign-in state; with the orchestrator client API and protocol types these screens need.

## Clarifications

### Session 2026-12-08

- Q: Invite by GitHub login? → A: No; email verified at either provider, or an unaddressed shared link. _(agent-resolved: specs/1722-rn-client-k8s/spec.md#FR-032, crates/micold-core/src/orchestrator/users.rs)_
- Q: Label or user agent for signed-in browsers? → A: No; times only, current browser marked. _(agent-resolved: spec.md#Assumptions, no fingerprinting)_
- Q: Source of the Claude sign-in state, and does an API key count? → A: Daemon runs `claude auth status` on connect and on demand; a configured credential is its own state. _(agent-resolved: specs/1722-rn-client-k8s/spec.md#FR-043, issues.md#N10)_

## Already built (out of scope)

- Enrollment-token create, list and revoke (`EnrollmentTokens.tsx`) and the daemon list with certificate state and revoke (`DaemonConnections.tsx`), from #1729, #2061 and #2198.
- Socket operations `invite_create`, `user_set_role`, `user_remove`, `identity_unlink` (owner only today), their `RealOrchestratorApi` methods (`createInvite`, `setUserRole`, `removeUser`, `unlinkIdentity`) and the audited store operations in `crates/micold-core/src/orchestrator/users.rs`. No screen calls them yet.
- The HTTP `/auth/link/start` route that starts linking a second provider while signed in.

What is missing: the **read** side (who the users are, their identities, open invites, the audit trail, the signed-in browsers), the "sign one browser out" operation, the Claude Code sign-in state on a daemon, and every screen.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - See and manage users (Priority: P1)

An owner opens the users screen and sees every active user with display name, role and linked identities (provider and, when known, email). They change a user's role or remove a user. Operators and viewers do not see the screen.

**Why this priority**: Without a list of users, the existing role and removal operations cannot be used from the web; this is the core of FR-032.

**Independent Test**: Sign in as owner against an orchestrator with three users; change one user's role and remove another; reload and see the result. Sign in as viewer and find no users screen and a `forbidden` refusal for the read.

**Acceptance Scenarios**:

1. **Given** an owner and users of each role, **When** the owner opens the users screen, **Then** each active user shows name, role and identities, and removed users are absent.
2. **Given** a listed operator, **When** the owner changes the role to viewer, **Then** the row shows viewer and that user's next message is authorized as viewer.
3. **Given** the only owner, **When** the owner tries to demote or remove themselves, **Then** the screen shows the refusal "the last owner cannot be changed" and nothing changes.
4. **Given** a listed user, **When** the owner confirms removal, **Then** the row disappears, that user's open sockets close and their refresh fails.
5. **Given** an operator or viewer, **When** they ask for the user list, **Then** the orchestrator refuses `forbidden` and the navigation shows no users entry.

---

### User Story 2 - Invite a user (Priority: P1)

An owner invites someone with a role and an email (the invited person signs in with GitHub or Google whose verified email matches), and sees the invite link once. The owner sees open invites (role, address, who created, expiry, redeemed or not).

**Why this priority**: Only invited identities may sign in (FR-032); inviting is the way in.

**Independent Test**: Create an invite for `a@example.com` as operator; copy the link; see it listed as open; open the link in a second browser, sign in, and see it listed as redeemed.

**Acceptance Scenarios**:

1. **Given** an owner, **When** they submit role and email, **Then** the invite link is shown once with a copy control and is never shown again after leaving the dialog.
2. **Given** a created invite, **When** the owner reopens the invites list, **Then** the invite shows as open with role, address and expiry, and without its token.
3. **Given** an invalid email or a lifetime outside 60 s to 30 days, **When** submitted, **Then** the form shows the refusal and no invite exists.
4. **Given** an expired or redeemed invite, **When** listed, **Then** it is marked so and cannot be copied.

---

### User Story 3 - Link a second identity (Priority: P2)

A signed-in user links a second provider (GitHub or Google) to their own account and unlinks one, always keeping at least one.

**Why this priority**: Prevents lock-out when one provider account is lost; FR-018 of #1733.

**Independent Test**: As a user with a GitHub identity, link a Google identity; sign out and in with Google as the same user; unlink GitHub; try to unlink Google and be refused.

**Acceptance Scenarios**:

1. **Given** a signed-in user, **When** they choose "Link Google", **Then** they go through the provider and return with the identity listed on their account.
2. **Given** an identity already linked to another active user, **When** linking, **Then** the screen shows it is owned by another account and links nothing.
3. **Given** a user with one identity, **When** they unlink it, **Then** it is refused `last_identity`.
4. **Given** an operator or viewer with two identities, **When** they unlink one of their own, **Then** it is unlinked; **When** they try an identity not on their own account, **Then** it is refused `unknown_identity`.

---

### User Story 4 - Read the audit log (Priority: P2)

An owner reads the append-only audit trail, newest first, with time, actor (shown as a user's name when known), action, target and detail, paging back to older entries.

**Why this priority**: FR-020 requires the trail; owners need to see it without database access.

**Independent Test**: Perform an invite, a role change and a removal; open the log and find three entries in order, with no token or typed text in any detail.

**Acceptance Scenarios**:

1. **Given** recorded actions, **When** the owner opens the log, **Then** the newest entries show first with action names rendered readably.
2. **Given** more entries than one page, **When** the owner asks for older ones, **Then** the next page continues strictly after the last shown entry without repeats.
3. **Given** an empty trail, **When** opened, **Then** an explicit empty state shows.
4. **Given** a non-owner, **When** they ask for the log, **Then** it is refused `forbidden`.

---

### User Story 5 - Signed-in browsers (Priority: P2)

An owner sees which browsers are signed in (per user: when each sign-in began, last rotated, expires, the current one marked) and signs one out, which revokes that sign-in chain and closes its sockets. Any user sees and signs out their own browsers.

**Why this priority**: A lost laptop must be cut off without removing the user.

**Independent Test**: Sign in from two browsers; from the first, sign out the second; the second's next refresh fails and its socket closes while the first stays signed in.

**Acceptance Scenarios**:

1. **Given** a user signed in from two browsers, **When** they open the list, **Then** two entries show with the current one marked.
2. **Given** another browser's entry, **When** it is signed out, **Then** the entry disappears and that browser is returned to sign-in on its next request.
3. **Given** the owner viewing another user's browsers, **When** they sign one out, **Then** only that sign-in chain is revoked.
4. **Given** a non-owner, **When** they target another user's browser, **Then** it is refused `forbidden`.

---

### User Story 6 - Daemon Claude Code sign-in state (Priority: P3)

The daemons list shows, beside certificate state, whether Claude Code on each daemon is signed in, not signed in, using a configured API key or provider credential, or unknown (daemon offline or too old to say). Micold never collects Claude credentials (FR-043).

**Why this priority**: FR-043 requires it, but the daemon-side state may need a small new report; lowest user risk.

**Independent Test**: With one daemon signed in and one not, the list shows each state; an offline daemon shows unknown.

**Acceptance Scenarios**:

1. **Given** a connected daemon whose Claude Code is signed in, **When** the owner opens the daemons list, **Then** the row shows "Claude: signed in".
2. **Given** one whose CLI answered not signed in, **When** the owner opens the list, **Then** the row shows "Claude: not signed in" with the sign-in done on that daemon.
3. **Given** an offline or older daemon, **When** the owner opens the list, **Then** the row shows "Claude: unknown".
4. **Given** a daemon configured with an API key or cloud-provider credential, **When** the owner opens the list, **Then** the row shows "Claude: API key / provider credential" and never the credential.

### Edge Cases

- Empty lists (no other users, no invites, empty audit trail, one browser): each has an explicit empty state, not a blank.
- Two owners demote or remove each other at once: exactly one succeeds, the other sees `last_owner`; the screen re-reads rather than trusting its local state.
- A user removed while the owner views the list: acting on that row shows `unknown_user` and the list refreshes.
- A role change or removal by another owner in another tab: the list is stale until reload or an explicit refresh; every action re-checks on the orchestrator.
- The owner signs out their own current browser: the app returns to the sign-in screen.
- An invite token must not appear in a list reply, a log line, or the audit trail; emails in the audit are not shown (the trail records "addressed" only).
- Narrow screens (below 600 px): lists stack as cards; dialogs fit the viewport (FR-035). Clipboard copy may be unavailable (non-secure context or a browser refusing): show the link selected for manual copy.
- Linking an identity and signing out the current browser behave the same on Chromium, Firefox and Safari, including a provider return that loses session state (for example a cookie dropped on the cross-site return: the user stays signed in, sees the reason, nothing is linked).
- A daemon too old to report Claude state, or an orchestrator too old for the new reads: the screen shows "not available on this orchestrator" rather than failing.
- A viewer or operator deep-linking to an owner screen: refused with a not-allowed state, not a crash.
- Provider return from linking fails or is cancelled: the user stays signed in and sees the reason; nothing is linked.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The orchestrator MUST let an owner read the list of active users with id, display name, role, creation time and each linked identity (provider, email when the provider reported one, and whether it is verified); it MUST return a provider subject only for the asking user's own identities (needed to unlink one) and never any secret.
- **FR-002**: The orchestrator MUST let an owner read the invites with id, role, address, creator, creation, expiry and redeemed state, never the token or its hash.
- **FR-003**: The orchestrator MUST let an owner read the audit trail, newest first, in pages of a bounded size with a "before" cursor, and MUST refuse the read to every other role.
- **FR-004**: The orchestrator MUST let a signed-in user list their own signed-in browsers (one per live sign-in chain: issued, last rotated, expires, current marked), and an owner list any user's; and MUST let a user sign out one of their own and an owner one of anyone's, revoking that chain and closing its sockets. The action MUST be audited.
- **FR-005**: The web client MUST offer an owner a users screen: list, change role, remove (with a confirmation naming the user), with the last-owner refusal shown in words.
- **FR-006**: The web client MUST offer an owner an invite form (role, optional email, lifetime default one week), show the link once with a copy control, and list invites with open, redeemed and expired states.
- **FR-007**: The web client MUST let a signed-in user link GitHub or Google to their account through the provider, show the result, show linked identities, and unlink one with `last_identity` and ownership refusals in words.
- **FR-007a**: Any signed-in user MUST be able to unlink their own identities (today `identity_unlink` goes through the owner-only user-operations gate and MUST be widened to the caller's own identity). Unlinking another user's identity is out of scope.
- **FR-008**: The web client MUST offer an owner the audit log with paging and readable action names, and MUST show actor ids as display names when the user list knows them.
- **FR-009**: The web client MUST offer a signed-in browsers list with sign-out per entry; signing out the current one MUST return to sign-in.
- **FR-010**: The daemons list MUST show each daemon's Claude Code sign-in state (signed in, not signed in, configured credential, unknown) next to its certificate state, and the daemon MUST report it without any Claude credential leaving it.
- **FR-011**: All new screens and navigation entries for owner-only data MUST be hidden from, and refused to, operators and viewers; the orchestrator is the authority and the client hiding is a convenience.
- **FR-012**: The protocol package MUST type every new request and reply; the mock and real orchestrator clients MUST implement them so the screens are testable without an orchestrator.
- **FR-013**: Every mutating action here MUST appear in the audit trail with actor and target and without secrets, tokens, emails of invitees, or typed text.
- **FR-014**: Every new string MUST go through the client's message catalog and every refusal reason MUST map to a sentence, never a raw code.
- **FR-015**: Role changes, removals and sign-outs MUST take effect as FR-032 of #1722 requires: a removed user's sockets close; a role change applies on the user's next message.
- **FR-016**: Invites stay addressed by email (verified at either provider) or unaddressed, a link the owner shares; the invite screen offers both and adds no GitHub-login addressing. A person without a verified email uses an unaddressed link.
- **FR-017**: Each signed-in browser is listed by its issued, last-rotated and expiry times, with the current browser marked; the sign-in records no device label or user agent.
- **FR-018**: Claude Code sign-in state comes from the daemon, which runs `claude auth status` on connect and when the owner asks to refresh (a refusal `daemon_offline` when the daemon is not connected, `timeout` when it does not answer in 15 s), and reports one of: signed in, not signed in, using a configured API key or provider credential (a state of its own, from the daemon's configuration, never its value), or unknown (offline or too old to report). It is not inferred from session outcomes.

### Key Entities

- **User**: person with a role (owner, operator, viewer), display name, one or more identities; soft-removed users are hidden.
- **Identity**: a provider (GitHub, Google) subject linked to one user, with the email the provider reported.
- **Invite**: one-time, expiring grant of a role, addressed to an email in this feature's form (the store allows none; an unaddressed invite, e.g. made by CLI, lists as "any verified identity"); token shown once at creation.
- **Audit entry**: sequence number, time, actor, action, target, bounded detail; append-only.
- **Signed-in browser**: one sign-in chain of a user with issued, last-rotated and expiry times.
- **Claude sign-in state**: per daemon: signed in, not signed in, configured credential, or unknown.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: An owner can invite a user, and that user can sign in with the link, in under 2 minutes on a fresh orchestrator, with no command line.
- **SC-002**: Every operation of the issue (invite, change role, remove, link, unlink, read audit, list and sign out browsers) is reachable from the web client in at most 3 interactions from the settings screen.
- **SC-003**: After an owner removes a user or signs out a browser, that sign-in is refused within one refresh attempt and its sockets are closed within 5 seconds (a socket opened with an access token issued before this feature has no sign-in chain to match and closes within one access-token lifetime).
- **SC-004**: 100% of the actions of this feature appear in the audit log, and a scan of the log, list replies and client logs for a created invite token finds none.
- **SC-005**: A non-owner is refused 100% of owner-only reads and writes, tested per operation.
- **SC-006**: The audit log shows 50 entries per page and pages through 10,000 entries without a repeat or a gap.

## Assumptions

- The owner screens live in Settings beside the existing enrollment tokens and daemon connections, in the established `features/settings` style.
- The new reads and the sign-out travel over the existing authenticated client socket as new request and reply messages (the pattern of `invite_create`), not new HTTP routes.
- Linking a second identity reuses the existing `/auth/link/start` provider flow.
- The roles remain global (owner, operator, viewer); per-project roles are out of scope (#1734).
- Out of scope: password or email sending (invites are links the owner shares), SSO provider configuration, per-project permissions, and the Claude.ai sign-in itself (FR-043: Micold never offers it).
- A "browser" is a refresh-token family; no device fingerprinting beyond what FR-017 settles.
