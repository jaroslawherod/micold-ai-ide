# Feature Specification: Local mode (orchestrator serves the web client on loopback)

**Feature Branch**: `feat/1951_triage-local-mode`

**Created**: 2026-12-07

**Status**: Draft

**Input**: Issue #1951 (part of #1722, milestone M4a; depends on #1733 and #1735; covers FR-021R
and FR-033R of `specs/1722-rn-client-k8s/spec.md`): "`micold-daemon orchestrator --serve-web`
binds 127.0.0.1, serves the web bundle from the API's origin, prints a one-time access link, and
exchanges it for an owner session cookie. A systemd user unit starts it on login. Stores on SQLite
through #1948's traits."

## Context and ownership

Today the orchestrator's client API (`/api/ws`, #1732) has no sign-in: every connection acts as the
owner, guarded only by an Origin allow-list, and the web client is served by a separate static
server. FR-033R requires that every API request be authenticated, also on a laptop, because any
local process or user can reach a loopback port.

**Dependencies.**

- **#1733** (merged) owns the always-authenticated access model: GitHub and Google sign-in,
  invites, the first-owner bootstrap code, the session credentials (short-lived access tokens held
  in memory and sent in the API connection's first frame, never the URL; rotating, hashed refresh
  tokens in a script-unreadable cookie; 30 days), revocation that closes a removed user's
  connections, `/auth/*` rate limiting, and the rule that a non-loopback bind without a provider is
  refused. It also built the local access link's credential: creating a one-time link token valid
  10 minutes and stored only as a hash, redeeming it once at `POST /auth/local` (loopback only; the
  first redemption creates the local owner), the refresh cookie without `Secure` on plain-http
  loopback, and the client's redemption of a `?link=` on its sign-in page. This feature reuses all
  of that and does not define its own credentials.
- **#1735** (done) built the web client, including its route guard and its provider sign-in screen
  (`apps/client/app/sign-in.tsx`). This feature changes what that screen shows in local mode
  (FR-016).
- **#1948** (done) provides the SQLite store and its traits.

**This feature owns**: the `--serve-web` local mode; binding the client API to loopback only;
serving the web client from the API's own origin; issuing and printing the one-time local access
link at start and on demand (through #1733's link functions), superseding earlier unused links and
discarding them at restart; protecting #1733's owner credentials from other servers on the same
loopback host; getting a fresh link from, and revoking
local sessions of, a running orchestrator; the systemd user unit and the command that installs it;
SQLite storage of the local mode's state.

**Out of scope**: provider sign-in, invites, roles other than owner, the bootstrap code, the
access/refresh token mechanics themselves (#1733); the network-mode bind rule (#1733); the
Kubernetes static image that serves the bundle there; any change to how daemons dial the
orchestrator.

## Clarifications

### Session 2026-12-07

- Q: Under the systemd user unit, standard output goes to the user's journal, which keeps the link
  after it is spent. May the link be printed there, or must it go only to an owner-only file plus
  the link command? → A: Neither the journal nor a file. The link is printed at start only when
  standard output is a terminal; otherwise the orchestrator prints a line naming the link command
  and the user gets a link from that command (FR-008). _(agent-resolved:
  specs/1951-local-mode/spec.md#FR-009 and #SC-004: no secret in any log line or stored record; the
  journal is a kept log and a file is a stored secret, and under the unit nobody watches stdout, so
  printing there buys no usability over the link command)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Open Micold in the browser on my own machine (Priority: P1)

A developer runs `micold-daemon orchestrator --serve-web` on their Linux machine. The orchestrator
starts, listens on the loopback interface only, and prints one access link. The developer opens the
link in their browser and lands in the Micold web client, signed in as the owner, with their
projects, daemons and sessions visible. They did not install or run any other server, database or
identity provider.

**Why this priority**: This is local mode: without it a single developer cannot use the web client
without a cluster or a hand-run static server, and FR-021R (the orchestrator serves the bundle in
local mode) is unmet.

**Independent Test**: Start the orchestrator with `--serve-web` on a machine with no network
service. For each of the Chromium, Firefox and WebKit engines, get a fresh link with the link
command (FR-011), open it, and confirm the client loads from the same origin as the API and works as
the owner.

**Acceptance Scenarios**:

1. **Given** no orchestrator running, **When** the developer starts it with `--serve-web`, **Then**
   it listens on a loopback address only and prints exactly one access link that names that
   address.
2. **Given** the printed link, **When** the developer opens it in a browser, **Then** the browser
   is signed in as the owner, the link's secret is removed from the address bar, and the client's
   home view loads with data from the orchestrator.
3. **Given** a signed-in browser, **When** the developer reloads the page or opens the client root
   in a new tab of the same browser profile, **Then** they stay signed in without a new link.
4. **Given** the orchestrator started with `--serve-web`, **When** the client loads, **Then** every
   asset and every API call goes to the orchestrator's own origin, and no extra allowed origin had
   to be configured.

---

### User Story 2 - Nobody else on the machine gets in (Priority: P1)

Another local user, a browser tab from another site, another server on the same machine, or a stray
process reaches the loopback port. None of them can read or change anything: the API refuses every
request without valid owner credentials, the access link works only once, and the credentials a
browser holds are useless to any other server on the host that receives that browser's cookies.

**Why this priority**: FR-033R. A loopback port is reachable by every local process; an open owner
API on it would hand the developer's code, sessions and credentials to any of them.

**Independent Test**: With the orchestrator in local mode, make API requests with no credentials,
with forged, expired or revoked credentials, with an already used link, from a foreign origin, and
by replaying every cookie the signed-in browser sends to a different server on the same loopback
host; each is refused and changes nothing.

**Acceptance Scenarios**:

1. **Given** local mode, **When** a client opens the API without valid credentials, **Then** the
   request is refused before any data is exchanged.
2. **Given** a link that was already exchanged, has expired, or never existed, **When** anyone opens
   it, **Then** nothing is granted and the same "this link is not valid" page explains how to get a
   new one; the exact reason is recorded only in the audit log.
3. **Given** local mode, **When** a page from a foreign origin tries to open the API, **Then** the
   request is refused.
4. **Given** a signed-in browser that also visits another server on `127.0.0.1` (another port),
   **When** that server replays every cookie it received, with any Origin header it chooses,
   **Then** the orchestrator grants it nothing.
5. **Given** `--serve-web` together with a non-loopback listen address, **When** the orchestrator
   starts, **Then** it refuses to start and names the conflict.

---

### User Story 3 - It is there when I log in, and I control who stays signed in (Priority: P2)

The developer installs and enables the systemd user unit once with one command. From then on the
orchestrator starts in local mode when they log in, without a terminal. When they want to open the
client in another browser, or the old link is spent, they ask the running orchestrator for a fresh
link. When they want every browser signed out, they reset local access.

**Why this priority**: Local mode is meant to be always available, like a desktop app; starting it
by hand in a terminal each login is the gap the unit closes. It depends on Stories 1 and 2.

**Independent Test**: Install and enable the unit under a user service manager, start a login
session, confirm the orchestrator runs in local mode, obtain and use a fresh link with the link
command, then reset and confirm the browser is signed out.

**Acceptance Scenarios**:

1. **Given** the unit is installed and enabled, **When** the user logs in, **Then** the
   orchestrator runs in local mode on the loopback address, as that user.
2. **Given** a running local-mode orchestrator, **When** the user runs the link command, **Then** it
   prints a new one-time link, and any earlier unused link stops working.
3. **Given** Micold is installed, **When** the user has not run the unit install command, **Then**
   no unit file exists and nothing starts on login.
4. **Given** the orchestrator stops (logout, crash, restart by the service manager), **When** it
   starts again, **Then** browsers with unexpired owner sessions are still signed in, and the
   registry, the owner sessions and the audit log are intact; a link that was unused at the stop no
   longer works.
5. **Given** a signed-in browser with the client open, **When** the user resets local access,
   **Then** within 5 seconds its API connection closes, and on reload it shows the local-access page.
6. **Given** the orchestrator started by the unit, **When** the user reads its journal, **Then** it
   holds no access link, only a line naming the link command.

---

### Edge Cases

- The loopback port is already taken: the orchestrator refuses to start and names the address.
- The web client bundle is missing or unreadable: the orchestrator refuses to start in local mode
  and says where it looked; it never starts with an API but no client.
- A request for an unknown client route (a deep link such as `/projects/x`): the client's entry page
  is served, so the client's router handles it; an unknown API path is still a 404.
- The link is opened in two browsers, or two tabs, at the same moment: exactly one is signed in; the
  other sees the "this link is not valid" page.
- Several tabs of one signed-in browser use the API at once: each works as the owner, and a reset
  signs all of them out.
- The link command or reset runs while no local-mode orchestrator is running: it says so and exits
  non-zero.
- The browser's cookies are cleared or the session expires: the client shows the local-access page,
  never the provider sign-in screen with no providers.
- Another server on `127.0.0.1` (a dev server on another port) receives the browser's cookies for
  the host, because browsers do not separate cookies by port: replaying them grants nothing
  (US2-4).
- Plain `http` on loopback: Chromium, Firefox and WebKit each keep the owner session over
  `http://127.0.0.1:<port>` (no TLS in local mode); a cookie attribute that one engine rejects on
  plain-http loopback is not used. WebKit is exercised on Linux through its Linux build (the same
  engine Safari uses), against the Linux loopback orchestrator.
- A local process floods the API with refused requests: the audit log records refusals coalesced
  (one entry per refusal reason and minute, with a count), not one row per request.
- Two orchestrators started for the same data directory: the second refuses to start (existing
  single-instance rule).
- The link appears in output that others may read (a shared terminal): it is single use and
  short-lived, so a link that was already exchanged or has expired is worthless. Output that is kept
  (the journal under the unit, a redirect to a file) never receives a link at start (FR-008).

## Requirements *(mandatory)*

### Functional Requirements

**Starting local mode**

- **FR-001**: `micold-daemon orchestrator` MUST accept a `--serve-web` option that turns on local
  mode.
- **FR-002**: In local mode the client API MUST listen on a loopback address only. When no listen
  address is given it MUST use a fixed default loopback address and port, so links and bookmarks
  stay stable across restarts. A non-loopback listen address together with `--serve-web` MUST be
  refused at start with a message naming both.
- **FR-003**: In local mode the orchestrator MUST store its state in SQLite in its data directory,
  through the store traits #1948 introduced, and MUST NOT need any separately installed database,
  network service or identity provider (Constitution IV).

**Serving the client**

- **FR-004**: In local mode the orchestrator MUST serve the web client bundle from the same origin
  as the client API (FR-021R). Requests for paths that are not API, auth or bundle files MUST
  receive the client's entry page, so client-side routes load directly.
- **FR-005**: In local mode the orchestrator MUST accept exactly its own origin (scheme, host and
  port) on the API and auth endpoints without it being configured; any other origin MUST be refused
  unless explicitly allowed.
- **FR-006**: The orchestrator MUST refuse to start in local mode when it cannot find a readable
  web client bundle, and MUST name the location it looked in.
- **FR-007**: Static bundle files MAY be served without credentials and MUST NOT contain application
  data; every API and auth request other than the link exchange itself MUST require credentials.

**The one-time access link**

- **FR-008**: At each start in local mode whose standard output is a terminal, the orchestrator
  MUST create one access link containing an unguessable secret (at least 128 bits of randomness) and
  print it once to that terminal. When standard output is not a terminal (the systemd user unit,
  whose output goes to the user's journal, or any redirect to a file or pipe), it MUST NOT create or
  print a link at start; it MUST instead print one line saying that local mode is ready and naming
  the link command (FR-011) that issues one. The link is never written to a file.
- **FR-009**: The orchestrator MUST store only a hash of the link's secret, never the secret itself,
  and MUST NOT write the secret to any log line, error text or audit entry other than the one print
  of FR-008 or the link command's own output.
- **FR-010**: A link MUST be exchangeable exactly once and MUST expire 10 minutes after it was
  created; a link unused when the orchestrator stops MUST NOT work after it starts again. An
  expired, used, superseded or unknown link MUST grant nothing and MUST show one and the same "this
  link is not valid" page with how to get a new link; the specific reason MUST go only to the audit
  log.
- **FR-011**: The orchestrator MUST offer, to the same OS user only, through its owner-only local
  control channel: (a) a link command that makes a running local-mode orchestrator issue and print a
  new link, invalidating any earlier unused link; and (b) a reset command that revokes every local
  owner session. Both MUST fail with a clear message and a non-zero exit when no local-mode
  orchestrator is running.

**The owner session**

- **FR-012**: Exchanging a valid link MUST sign the browser in as the owner using #1733's session
  credentials (its refresh credential in a script-unreadable cookie, its access token held in
  memory and presented in the API connection's first frame), then redirect to the client's root
  with the secret removed from the address.
- **FR-013**: Because browsers send a loopback host's cookies to every port on that host, a cookie
  alone MUST NOT be enough to obtain or use owner access in local mode: obtaining an access token
  MUST also require proof that only a page of the orchestrator's own origin can present, so that a
  different server on the same host that replays every cookie it received, with any Origin header,
  is refused.
- **FR-014**: In local mode every API request, including opening the client API connection, MUST be
  refused unless it carries valid owner credentials, before any API data is exchanged (FR-033R).
- **FR-015**: An owner session MUST follow #1733's lifetimes (refresh credential valid 30 days,
  rotating on use), MUST survive orchestrator restarts, and MUST be stored only as a hash. When a
  session is revoked (FR-011 b) or its access token expires, every API connection opened with it
  MUST close within 5 seconds.
- **FR-016**: Every link creation, successful exchange, refused exchange (with its reason), reset
  and refused API request MUST be written to the audit log without any secret (FR-020 of
  `specs/1722-rn-client-k8s/spec.md`); repeated refusals with the same reason MUST be coalesced into one
  entry per reason and minute, with a count.
- **FR-017**: The client MUST, when it has no valid session in local mode, show a local-access page
  that explains how to get a link (the link command, or the orchestrator's output), instead of
  #1735's provider sign-in screen.

**Starting on login**

- **FR-018**: The orchestrator MUST offer a command that installs, for the current user only, a
  systemd user unit that starts it in local mode on login and restarts it after a failure, and a
  command that removes that unit. Installing Micold itself MUST NOT write or enable any unit.
- **FR-019**: `docs/daemon.md`'s packaging statement MUST be updated to say that installing Micold
  still leaves no service-manager artefact, and that the orchestrator's local-mode unit exists only
  when the user runs the install command; the rule that the app is the only starter of the session
  daemon is unchanged.

**Documentation**

- **FR-020**: The user documentation MUST describe local mode: starting it, opening the link,
  getting a new link, resetting access, installing and removing the unit, and why loopback still
  requires a link.

### Key Entities

- **Local access link**: a one-time grant of owner access. Holds the hash of its secret, when it was
  created, and whether it was used or superseded. At most one is unused at any time, and none
  survives a restart.
- **Owner session**: #1733's refresh credential, issued to a browser through a link. Holds its hash,
  creation and expiry, rotation and revocation state.
- **Audit entry**: the existing append-only record, extended with link, reset and coalesced refusal
  events.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: From a fresh install with no other service, a developer reaches the client's home view
  as the owner in under one minute: one command to start, one click on the printed link (printed at start on a terminal, or by the
  link command).
- **SC-002**: 100% of requests without valid owner credentials are refused in local mode, in an
  automated test that covers no credentials, forged, expired and revoked credentials, a foreign
  origin, and a replay of the browser's cookies by another server on the same host.
- **SC-003**: A link grants access at most once: of any number of concurrent exchanges of one link,
  exactly one succeeds.
- **SC-004**: No secret (link, refresh credential or access token) appears in any log line, error
  text or stored record, apart from the printed link (at start on a terminal, or from the link
  command), verified by tests.
- **SC-005**: The client signs in through a link and works in local mode on the Chromium, Firefox and
  WebKit engines.
- **SC-006**: After an orchestrator restart, a browser with an unexpired session reaches the home
  view without a new link.
- **SC-007**: After a reset, or when a connection's access token expires, that client connection
  closes within 5 seconds.

## Assumptions

- #1733 is merged; the plan builds on its credentials, link functions and endpoints.
- The orchestrator's existing data directory, single-instance lock and owner-only local control
  socket are reused; local mode adds no new place to keep state.
- The bundle ships beside the orchestrator binary in a release, and a development build can point
  the orchestrator at a locally built bundle; where exactly is a plan decision.
- Only the owner role exists in local mode: one person, one machine.
- Loopback means IPv4 `127.0.0.1` by default; also accepting `::1` is a plan decision.
- Daemons keep dialling the orchestrator as they do today; local mode changes only the client side.
- The default port is a plan decision, documented and overridable with the existing listen option.
