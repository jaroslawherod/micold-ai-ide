# Feature Specification: Always-authenticated access — GitHub and Google sign-in, invites, bootstrap code, local access link

**Feature Branch**: `1733-always-authenticated-access`

**Created**: 2026-12-07

**Status**: Closed 2026-12-08 — shipped in PRs #2262, #2265, #2267, #2268, #2269

**Input**: GitHub issue #1733 (child of epic #1722, milestone M3; depends on #1732 and #1948). Covers FR-018R, FR-031, FR-032, FR-033R, FR-037R of `specs/1722-rn-client-k8s/spec.md` and its SC-013.

## Context

Groundwork already on main, which this feature builds on and does not duplicate:

- `AuthStore` (core trait, in-memory and SQL implementations) already holds users, identities, invites, the bootstrap code hash and refresh-token hashes with rotation and per-user revocation (#1948).
- Roles and the per-message authorization check exist (`authz.rs`), but `/api/ws` gives every socket `Role::Owner` because nothing signs a user in. That gap is what this feature closes.
- The web client has a sign-in screen, a session provider and a route guard that talk to a mock or a local provider; no real network sign-in backs them.
- The local access link is split with #1951: this feature owns the credential (create one-time expiring link token, store only its hash, redeem once for the owner's tokens through the shared token-issuing path). #1951 owns local mode: printing the link at `--serve-web` start, serving the page and exchanging the link for the session cookie in the client.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Nothing works without a token (Priority: P1)

An operator exposes the orchestrator's client API. Every request and every WebSocket must prove who is calling; an anonymous caller gets nothing but a refusal and, where meaningful, the list of configured sign-in providers.

**Why this priority**: it closes the open gap (every socket is an owner) and is the precondition for every other story and for SC-013.

**Independent Test**: start the orchestrator with auth enabled, open `/api/ws` and call each HTTP endpoint with no token, an expired token, a token signed by an unknown key and a malformed token; all are refused and no data is returned.

**Acceptance Scenarios**:

1. **Given** a running orchestrator, **When** a client opens `/api/ws` and sends any frame other than a valid token as its first frame, **Then** the socket is closed with an authentication refusal and no daemon, project or session data is sent.
2. **Given** a valid access token, **When** the client sends it as the socket's first frame, **Then** the socket acts with that user's current role and the token never appears in the URL.
3. **Given** a connected socket, **When** its access token expires, **Then** the socket closes, and a client that refreshes and reconnects resumes by sequence.
4. **Given** a connected socket, **When** the owner changes that user's role, **Then** the very next message from that socket is authorized under the new role.

---

### User Story 2 - Sign in with GitHub or Google (Priority: P1)

An invited person opens the web client, picks GitHub or Google, approves at the provider and lands signed in. Only providers the owner configured appear.

**Why this priority**: it is the only way a person gets a token on a network deployment.

**Independent Test**: run the sign-in flow end to end in the e2e suite against a fake OAuth/OIDC provider (no real provider is contacted): the browser is redirected to the fake provider, returns with a code, and ends signed in as the invited user.

**Acceptance Scenarios**:

1. **Given** GitHub and Google are configured, **When** the sign-in screen loads, **Then** it offers exactly those two buttons, and with only one configured, only that one.
2. **Given** a valid invite redeemed with an invited GitHub identity, **When** the person completes GitHub sign-in (authorization code with PKCE from the client, with a state value the orchestrator checks), **Then** the client receives an access token in memory and a refresh cookie scoped to `/auth`, and the audit log records the sign-in.
3. **Given** an invite addressed to an email and presented with its invite token, **When** the person signs in with Google and the provider reports `email_verified` true and the same email, **Then** the invite is redeemed and a user is created; **When** `email_verified` is false or the email differs, **Then** the invite is not redeemed and sign-in is refused.
4. **Given** a redirect URI not on the allow-list, **When** `/auth/start` is called, **Then** it is refused before any redirect to a provider.
5. **Given** a tampered, replayed or expired state, code or code verifier, **When** the callback or token exchange runs, **Then** it is refused and nothing is issued.
6. **Given** the person cancels at the provider or the provider errors, **Then** the client shows a readable, translated message with a retry and no token exists.

---

### User Story 3 - Invites and refusal of strangers (Priority: P1)

The owner creates invites with a role, addressed to an email or left open, and the invited person redeems one by its token. A person who was not invited cannot sign in and leaves no trace beyond an audit entry.

**Why this priority**: "only invited identities sign in" is the access policy; without it provider sign-in would admit anyone with a GitHub account.

**Independent Test**: sign in with an identity that has no invite and no user; the refusal is shown, no user, identity or token row exists afterwards, and the audit log has a refusal entry.

**Acceptance Scenarios**:

1. **Given** no valid invite token and no existing user, **When** an identity signs in, **Then** it is refused, nothing is stored about it except an audit entry, and the response does not reveal whether the identity exists.
2. **Given** an unexpired, unredeemed invite, **When** a person presents its invite token while signing in (and passes the invite's identity check, if it has one), **Then** the invite is redeemed once, atomically, the user is created with the invited role (viewer by default) and the identity is linked.
3. **Given** a redeemed or expired invite, **When** it is used again, **Then** it is refused.
4. **Given** two people sign in concurrently on one invite, **Then** exactly one succeeds.
5. **Given** an existing user, **When** the same identity signs in again, **Then** it signs in as that user without needing an invite.
6. **Given** the owner removes a user, **Then** their refresh tokens are revoked, their open sockets close, and their next sign-in is refused.

---

### User Story 4 - Bootstrap the first owner (Priority: P1)

On a fresh deployment nobody is invited yet. The operator binds the first owner with a one-time bootstrap code.

**Why this priority**: without it a fresh network deployment can never gain an owner.

**Independent Test**: start with no users; sign in with a provider identity plus the bootstrap code and become owner; try the same code again and it fails.

**Acceptance Scenarios**:

1. **Given** a pre-created Secret holding the code, **When** the orchestrator starts, **Then** it stores only the code's hash and uses it.
2. **Given** no Secret, **When** it starts with no owner, **Then** it generates a code, logs it once and stores only its hash (24 h expiry).
3. **Given** a valid code, **When** a provider identity signs in with it, **Then** that identity becomes the owner and the code is consumed; a second use, or use after 24 h, is refused.
4. **Given** an owner already exists, **When** the orchestrator starts, **Then** no code is generated or logged.
5. **Given** the operator runs `bootstrap-code --reset` as an offline command against the store, **Then** it is allowed only while no owner exists, including when a previous code was consumed or expired without an owner being bound (the case the store refuses today, which this feature relaxes for the reset path only), a new code with a fresh 24 h expiry replaces the old one, which no longer works. With an owner present, `--reset` is refused and changes nothing; recovering a lost owner is out of scope.

---

### User Story 5 - Refresh, rotation and revocation (Priority: P2)

A signed-in person stays signed in for 30 days without re-authenticating; a removed person is cut off quickly.

**Why this priority**: usability and containment of a leaked token, after the core sign-in works.

**Independent Test**: refresh twice; the first cookie value no longer works. Remove the user; their refresh fails and their sockets close.

**Acceptance Scenarios**:

1. **Given** a valid refresh cookie and an allowed `Origin`, **When** `/auth/refresh` is called, **Then** a new access token is issued and the refresh token rotates.
2. **Given** a rotated-out refresh token is presented, **Then** it is refused and that token's family (the one sign-in chain it belongs to) is revoked immediately, with no grace window; the user's other sign-ins are unaffected (replay detection).
3. **Given** a removed user, **When** they refresh, **Then** it fails and their sockets are already closed.
4. **Given** a refresh request with a missing or foreign `Origin`, **Then** it is refused.
5. **Given** a signing-key rotation (a new key added beside the old), **Then** tokens signed by the old key verify until they expire and new tokens use the new key.

---

### User Story 6 - Loopback orchestrator: one-time local access link (Priority: P2)

A person running the orchestrator on their own machine opens the link created for local mode and is signed in as owner, with no provider.

**Why this priority**: keeps the local, single-user mode usable without weakening "every request is authenticated".

**Independent Test**: on loopback with no provider, create a link; redeeming it signs in once; reusing it fails; a request without a token still fails.

**Acceptance Scenarios**:

1. **Given** a loopback-only bind, **When** a local access link is created (by the start-up of #1951's local mode), **Then** every endpoint still requires a token.
2. **Given** the link, **When** it is redeemed once, **Then** it yields the same refresh cookie and access token as a provider sign-in for the owner; **When** redeemed again or after it expires, **Then** it is refused.
3. **Given** a non-loopback bind address and no configured provider, **When** the orchestrator starts, **Then** it refuses to start with an error naming the missing provider.

---

### User Story 7 - Operator validates configuration (Priority: P3)

**Why this priority**: catches misconfiguration before users hit it.

**Independent Test**: run `config check` against good and bad configurations.

**Acceptance Scenarios**:

1. **Given** a configuration, **When** `config check` runs, **Then** it validates provider ids and that each client-secret file exists and is readable, redirect URIs (absolute, allow-listed scheme, https unless loopback), the signing-key file, and the bind rule (non-loopback needs a provider), and reports each problem with its key.
2. **Given** a valid configuration, **Then** it exits successfully and prints no secret.

### Edge Cases

- Empty input: empty or missing token, empty code, empty redirect URI, empty `Origin`: all refused with the same shape as other refusals.
- Provider failures: provider down, slow (timeout), returns malformed JSON, or returns no usable identity (GitHub user without a numeric id; Google token without `sub`): sign-in fails with a translated retryable message; nothing is stored.
- Concurrency (Principle II, multi-session): the same person signing in from two browsers at once gets two independent refresh families; rotation of one does not revoke the other; two simultaneous refreshes with the same cookie yield exactly one success, and the loser is refused and, as with any replay, its family is revoked (FR-014); one invite or bootstrap code redeemed concurrently succeeds once.
- Role change or removal while sockets are open (including several sockets for one user): all of them reflect it on the next message or close.
- Clock skew: access-token validation allows a small leeway; bootstrap, invite and local-link expiry use the server clock only.
- Browser differences (Principle VI): the refresh cookie is `HttpOnly`, `Secure`, `SameSite=Strict`, `Path=/auth`; behaviour on loopback `http://localhost`/`http://127.0.0.1` is covered (Chromium and Firefox accept `Secure` cookies there; WebKit/Safari does not exempt loopback, so the cookie drops `Secure` for plain http on a loopback listener, see FR-007); third-party-cookie blocking does not matter because the cookie is same-site; the sign-in redirect works without popups.
- Provider denial: a GitHub account that changed its login name still matches by numeric id; an email change at Google does not break a linked `sub`.
- The last owner: the owner cannot remove or demote themselves when they are the only owner.
- Multiple providers for one person: see FR-018.
- Rate limiting: bursts against `/auth/*` are throttled per client address and per account key (see FR-017), without locking out other users.
- Secrets: provider client secrets, bootstrap code, refresh tokens, authorization codes and signing keys never appear in logs, errors, `Debug` output, audit entries or the database in clear text.

## Clarifications

### Session 2026-12-07

- Q: A second provider signs in with a verified email matching an existing user: auto-link, explicit link, or new uninvited identity? → A: explicit link by a signed-in user; otherwise the identity is uninvited and refused. Auto-linking on email would let anyone controlling a matching address at a lax provider take over an account, and the access policy is invite-only (User Story 3). _(agent-resolved: specs/1733-always-authenticated-access/spec.md#User Story 3 - Invites and refusal of strangers)_

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001** (FR-033R): Every API request, HTTP and WebSocket, MUST carry valid authentication, except the provider list and the sign-in endpoints themselves, the health endpoints, and the redemption of the local access link. A request without it MUST be refused and return no data.
- **FR-002**: A WebSocket MUST authenticate with the access token in its first frame; the token MUST NOT be accepted in the URL, and a socket that does not send a valid first frame within 10 seconds (configurable) MUST be closed. The role a socket acts under MUST come from the signed-in user, never from a default. (Replaces the `Role::Owner` default in `/api/ws`.)
- **FR-003** (FR-032): A socket MUST close when its access token expires or its user is removed, and MUST authorize each message under the user's role at that moment.
- **FR-004** (FR-018R): On a network deployment the orchestrator MUST broker sign-in with GitHub (OAuth 2.0, identity keyed on the numeric user id) and Google (OIDC, identity keyed on `sub`). The client MUST use authorization code with PKCE against the orchestrator; the orchestrator MUST hold the provider client secrets, read from mounted files, and the client MUST never see them.
- **FR-005**: The sign-in endpoints MUST allow only redirect URIs on a configured allow-list, bind each flow to an unguessable single-use state, and expire unfinished flows after 10 minutes (configurable).
- **FR-006**: The orchestrator MUST issue its own EdDSA-signed access tokens (default 15 minutes) carrying a key id, verify them against a configured key set, and keep verifying tokens of an older key until they expire after a new key is added.
- **FR-007** (FR-037R): The refresh token MUST be delivered in an `HttpOnly`, `Secure`, `SameSite=Strict` cookie with `Path=/auth`, `Secure` except when the API listener is loopback-bound, no sign-in provider is configured (local mode) and the request is plain http (see contracts/auth-http.md); the access token MUST live only in client memory and MUST NOT be written to browser storage or a URL.
- **FR-008**: Refresh tokens MUST be random, stored only as hashes, valid 30 days by default, rotated on every use, and revocable; presenting a rotated-out token MUST revoke that token's family only, immediately, and be audited. `/auth/refresh` MUST also check `Origin`.
- **FR-009** (FR-032): Only invited identities MAY sign in. An identity with no user and no matching invite MUST be refused and MUST NOT be stored (no user, identity or token row).
- **FR-010**: An invite MUST be redeemed by presenting its invite token (a random value shown once at creation, usable as a link, stored only as the hash the store already keeps), so the existing store and its redeem-by-hash operation are unchanged. The invite's optional email is an extra check: when set, the provider MUST report that email verified and equal (case-insensitive) to it. Invites are never matched by GitHub login (logins change hands); the identity that redeems is recorded by provider and numeric id or `sub`.
- **FR-011**: An invite MUST be redeemable once, atomically, before it expires, and MUST create the user with the invited role (viewer when none is given) and link the redeeming identity (provider and numeric id or `sub`).
- **FR-012**: The owner MUST be able to invite, change a user's role and remove a user; removing a user MUST revoke their refresh tokens and close their sockets. The only remaining owner MUST NOT be removable or demotable. (User-management screens and the audit viewer belong to #1734; this feature provides the operations and their audit entries.)
- **FR-013** (FR-031): The first owner MUST be bound by a one-time bootstrap code valid 24 hours. The code MUST come from a pre-created Secret file, or be generated, shown once in the log and stored hashed. It MUST be consumable once and MUST NOT be generated or logged once an owner exists. `bootstrap-code --reset` is an offline operator command that MUST replace the code with a new one only while no owner exists (see User Story 4-5), and MUST refuse when an owner exists.
- **FR-014**: Two refreshes presenting the same token concurrently MUST resolve deterministically: exactly one succeeds and the other is refused as a replay, revoking that family. There is no grace window (the existing rotation does not have one and this feature does not add one); a client that loses the race signs in again.
- **FR-015** (FR-033R): A loopback-only orchestrator MUST grant access only through a one-time local access link (expiring after 10 minutes, stored only as a hash). This feature provides creating it and redeeming it once for the owner's tokens through the same cookie and token shape as provider sign-in. On a fresh loopback install (no owner, no identity provider) the first local-link redemption creates a local owner with no identity; this applies on a loopback bind only. Printing it at `--serve-web` start, serving the page and the client-side exchange are #1951.
- **FR-016** (FR-033R): An orchestrator bound to any non-loopback address MUST refuse to start when no sign-in provider is configured.
- **FR-017**: `/auth/*` MUST be rate limited per client address and per account key (the provider and subject, or the email being tried, of the request), defaulting to 10 attempts per minute per key, returning a retry-after indication, and MUST NOT let one abuser block other users.
- **FR-018**: A sign-in with a provider identity that is not linked to any user MUST NOT be linked automatically, even when the provider reports a verified email equal to an existing user's email; it is an uninvited identity and is refused as in FR-009 (invite-only). A signed-in user MAY link an additional identity to their own user through an explicit, authenticated link flow (the user starts it while signed in, completes the second provider's sign-in, and that identity is then linked to the same user); a linked identity MUST NOT already belong to another user. Linking and unlinking write audit entries, and a user MUST keep at least one linked identity.
- **FR-019**: `config check` MUST validate the providers, redirect URIs, key files and bind rule (User Story 7), exiting non-zero with the offending key named, and MUST NOT print a secret.
- **FR-020**: No secret (provider client secret, bootstrap code, refresh token, authorization code, signing key, code verifier) MAY appear in logs, error text, `Debug` output, the audit log or the database in clear text, except the one generated-code line of FR-013 (marker BOOTSTRAP-CODE-ONCE).
- **FR-021** (FR-020 of the epic): Every sign-in, refusal, refresh replay, invite, role change, removal and bootstrap use MUST add an entry to the audit log; entries MUST NOT contain secrets.
- **FR-022**: The web client MUST offer only the configured providers, show a translated message for refusal, cancellation and failure with a retry, restore the route the person asked for after sign-in, and refresh silently before expiry. All user-visible text MUST come from the message catalog in every supported language.
- **FR-023**: The web client's mock auth implementation MUST cover the same outcomes as the real one (signed in, refused, cancelled, expired token, removed user) so client behaviour is testable offline, with jest tests for each.
- **FR-024**: A fake OAuth/OIDC provider MUST exist for tests (GitHub-shaped authorize, token and user endpoints; Google-shaped discovery, token and JWKS), selectable by configuring the provider's endpoint URLs, so that sign-in is exercised end to end with no real provider and no real secret.

### Key Entities

- **User / Identity**: a person with a role and one or more provider identities (provider, subject).
- **Invite**: a pending right to sign in, bound to a role, an identity or verified email, and an expiry; redeemed once.
- **Bootstrap code**: a hashed, expiring, single-use credential binding the first owner.
- **Access token**: short-lived signed credential with a key id, held in client memory.
- **Refresh token**: hashed, rotating, revocable credential in a path-scoped cookie.
- **Local access link**: a one-time, expiring credential for the loopback owner.
- **Sign-in flow**: a short-lived record of state, PKCE challenge and redirect URI between start and callback.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: 100% of API endpoints and socket operations refuse an unauthenticated caller, shown by a test that enumerates every route (SC-013 of the epic).
- **SC-002**: An invited person completes sign-in against the fake provider end to end in the browser e2e suite, for GitHub and for Google.
- **SC-003**: An uninvited identity leaves zero user, identity or token rows (checked in the store) and exactly one audit refusal.
- **SC-004**: A bootstrap code succeeds exactly once across 20 concurrent attempts, and an invite likewise.
- **SC-005**: After a user is removed, their sockets are closed and their refresh fails within 2 seconds.
- **SC-006**: A role change applies to the next message on already-open sockets with no reconnect.
- **SC-007**: After the e2e run, searching everything the system recorded or displayed (logs, error messages, audit entries, stored data) for each secret value the run used finds none.
- **SC-008**: `config check` reports every seeded misconfiguration with its key, and a non-loopback bind without a provider fails to start.
- **SC-009**: Every milestone of this feature ships with an e2e test that fails on the pre-milestone code and passes after (the owner's rule).

## Assumptions

- Storage, roles (`Role`), the audit table and the client API socket exist (#1948, #1732, #1734's check); this feature wires sign-in into them. The only store changes are: invites redeemed by token hash keep working as is; the redeeming identity is linked on redeem; a signed-in user can link a further identity to their own user (FR-018); the local access link token store (hash, expiry, redeemed flag; FR-015), whose first redemption on a fresh loopback install creates a local owner with no identity; the bootstrap reset path (FR-013) may re-arm over a consumed code; family revocation is unchanged.
- TLS termination and `Secure` cookies behave as in the epic's deployment plan; on loopback HTTP, Chromium and Firefox treat loopback as secure but WebKit does not, hence the FR-007 exception.
- The access token lifetime (15 min), refresh lifetime (30 days), bootstrap lifetime (24 h) and rate limits are configurable defaults.
- Provider setup (a GitHub OAuth App, a Google client) is done by the owner; either may be absent.
- A native app and its private-use redirect scheme are later; only the web origin is allow-listed now.
- Password sign-in and Claude.ai sign-in are never offered (FR-043 of the epic).

## Out of Scope

- Printing the local access link, serving its page and the local-mode bundle, and the client-side exchange (#1951).
- User and invite management screens, audit viewer, finer role rules (#1734).
- Health, readiness, metrics and per-socket rate limits (#1742); only `/auth/*` limits are here.
- Helm values for the OAuth secrets (#1740) and Postgres provisioning (#1948).
- Provider-side setup, SAML/LDAP, passwords, MFA, native-app sign-in.
