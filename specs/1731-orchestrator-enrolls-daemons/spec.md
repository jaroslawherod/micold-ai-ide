# Feature Specification: The orchestrator enrolls the daemons it manages

**Feature Branch**: `feat/1731_triage-app-enrolls-daemons`

**Created**: 2026-12-08

**Status**: Draft

**Input**: User description: "#1731 feat: the app enrolls the daemons it manages (private key unreadable by sessions)", rewritten after triage on 2026-12-07 to the remaining scope. Part of epic #1722 (`specs/orchestrator/`, FR-016, SC-004). Labels at entry: `effort:high`, `flow:feature`.

## Background (verified against the code, 2026-12-08)

The issue body says "the app" renders `[orchestrator]` and delivers the token. The desktop app was
retired (#1959); the web client (#2061, #2198) and the orchestrator replaced it. What exists, and
what does not:

- **Exists.** Built-in CA, one-time enrollment tokens, CSR signing, renewal and revocation (#1729:
  `crates/micold-core/src/orchestrator/{ca,enroll,token}.rs`, `crates/micold-daemon/src/orchestrator/enroll_api.rs`);
  mTLS link listener (#1730); `micold-daemon enroll` writes key (0600), certificate and CA from one
  token (`crates/micold-daemon/src/enroll.rs`); the `[orchestrator]` section with `url`, `ca_file`,
  `cert_file`, `key_file`, `enrollment_token_file`, `ca_sha256`, `enroll_url`, and the rule that
  `key_file` and `enrollment_token_file` are secrets, by path only
  (`crates/micold-core/src/daemon_config/{mod,files,validate}.rs`); a token create reply that
  already carries the `[orchestrator]` lines and the command to run by hand
  (`enroll_api.rs::command`, `config_line`); Settings → Daemons shows certificate state per daemon,
  revokes it, and creates, lists and revokes tokens (`DaemonConnections.tsx`, `EnrollmentTokens.tsx`).
- **Does not exist.** Nothing in the running orchestrator or web client renders a managed daemon's
  `daemon.toml` or delivers it, with a token, to a host, an SSH host, a container or a pod. The
  code that did (`micold-client`'s `daemon.rs`, which drove `micold_core::provision`, `::kube` and
  `::ssh::provision`) was removed with the desktop app; the delivery and start entry points of those core libraries
  (container provisioning, `kube::start`, `ssh::provision`) remain with no caller in
  `crates/micold-daemon` or `apps/client`. The "existing config/secret delivery" #1526-#1528
  built is therefore a set of library functions, not a working path.
- **Does not exist.** A daemon does not enroll from the `enrollment_token_file` its config names:
  no daemon code reads that key at start-up (`grep enrollment_token_file crates/micold-daemon/src`
  finds only a doc string and a `None`). The only way to enroll is the `micold-daemon enroll
  --token-file` subcommand, and it never removes the spent token file.
- **Does not exist.** No test shows that a container or pod agent session cannot read the daemon's
  `key_file` or enrollment token. `sandbox_real_no_user_credentials.rs` and `hostile_host.rs` cover
  only the user's SSH key and credentials.
- **Does not exist.** Settings → Daemons shows a certificate state only for an enrolled daemon; a
  daemon whose token is issued but not yet used has no row.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A managed daemon enrolls from one token and one config file (Priority: P1)

An Owner adds a managed daemon (host, SSH host, container or Kubernetes pod) from the web client.
The orchestrator mints a fresh enrollment token, renders the daemon's `daemon.toml` with the
`[orchestrator]` section (URL, enroll URL, CA pin, token file path), and delivers the file and the
token to that daemon's placement through the placement's existing delivery. The daemon starts,
enrolls with that token and nothing else, holds a certificate and links.

**Why this priority**: it is FR-016 and SC-004, the only reason the issue exists. Without it a
token is copied by hand into `micold-daemon enroll`.

**Independent Test**: against a fake placement for each kind (the core test doubles for
`provision`, `kube` and `ssh` exist), provision a daemon and assert the delivered `daemon.toml`
passes `micold-daemon config check`, names the token file and nothing else the daemon needs to
enroll, and that a daemon started from exactly that file and token reaches "enrolled" with no other
input.

**Acceptance Scenarios**:

1. **Given** an Owner and a managed host daemon with no identity, **When** they provision it,
   **Then** one token is created for that daemon id, `daemon.toml` and the token file are delivered
   to the host, and the daemon enrolls and links using only those two items.
2. **Given** an SSH, container or Kubernetes placement, **When** the same action runs, **Then** the
   file and token reach the placement's own channel (remote file copy, container file, config map
   plus secret) and the same enrollment succeeds.
3. **Given** a delivered token already used, expired or revoked, **When** the daemon starts,
   **Then** enrollment fails with the token's own refusal reason shown in Settings → Daemons and
   the Owner can provision again to get a new token (the old one stays unusable).
4. **Given** a viewer or operator, **When** they try to provision, **Then** it is refused as every
   other enrollment action is (`authz::may_manage_enrollment`).
5. **Given** the orchestrator has no enrollment address (`--enroll-listen` unset), **When** an Owner
   provisions, **Then** it is refused before anything is delivered, with the existing
   `enroll_not_configured` reason.

---

### User Story 2 - A session cannot read the daemon's key or token (Priority: P1)

Container and pod daemons run agent sessions. A session MUST NOT be able to read the daemon's
`key_file` or `enrollment_token_file`, even when the file sits in the same container or pod.

**Why this priority**: FR-016's second half; a session that reads the key can impersonate the
daemon on the link.

**Independent Test**: a sandbox hostile-host style test (`sandbox_real_*`, behind the existing
feature flag, plus a render-level test in the default suite): seed a marker in a key file and a
token file, start a session in a container and in a pod, and have the session try to read them
by path, through the environment, through `/proc` and through the session's mounts. Nothing
contains the marker.

**Acceptance Scenarios**:

1. **Given** a container daemon with its key and token delivered, **When** a session runs `cat`
   on the key path, the token path and their parent directory, **Then** each read fails and no
   marker appears in the session's environment, mounts, working directory or output.
2. **Given** a Kubernetes pod daemon, **When** the same probe runs in a session, **Then** the key
   and token are not readable by the session's process (separate volume, file mode or user), and
   the pod manifest mounts them only for the daemon process.
3. **Given** a host or SSH daemon, **When** the key is written, **Then** its mode is 0600 and it is
   owned by the daemon's user (the existing `enroll` guarantee); the test asserts the delivered
   token file has the same mode.
4. **Given** enrollment has finished, **When** the token file is inspected, **Then** it is removed
   (a spent token is not left behind).

---

### User Story 3 - Settings → Daemons shows enrollment state while provisioning (Priority: P2)

An Owner watching a daemon come up sees its enrollment state move: token issued (pending),
enrolled, or failed (expired, revoked, refused), not only the certificate state of a finished
daemon.

**Why this priority**: it makes the provisioning visible but US1 and US2 work without it.

**Independent Test**: component tests against the mock client (as `DaemonConnections` has) for each
state, plus an orchestrator test that the daemon list detail carries the state.

**Acceptance Scenarios**:

1. **Given** a token issued for a daemon id that has not enrolled, **When** Settings → Daemons
   opens, **Then** a row for that daemon shows "pending enrollment" with the token's expiry.
2. **Given** that daemon enrolls, **When** the feed updates, **Then** the row changes to the
   certificate state without a reload.
3. **Given** the token expires or is revoked unused, **When** the list refreshes, **Then** the row
   shows "enrollment expired" or "enrollment revoked" and offers to provision again.
4. **Given** an Owner on a narrow viewport or with a screen reader, **Then** the state is text, not
   colour alone, and is announced (Principle VI).

---

### Edge Cases

- Provisioning the same daemon id twice: the second call is refused while an unexpired unused token
  exists only by revoking that unused token first (FR-011: the new provision revokes it, no separate choice); two
  concurrent provisions of one id yield exactly one live token.
- Delivery fails half way (file copied, token not): nothing usable is left; the Owner sees the
  failing step, and a retry replaces both files.
- The placement is unreachable (SSH down, no container runtime, cluster refuses): the attempt is
  reported as failed in the row; no token is left pending for it beyond its expiry, and an
  expired token is not shown as pending.
- A daemon already enrolled: provisioning again is a re-enrollment and requires revoking or
  replacing the identity first; it never silently overwrites a live key.
- Browser differences: the new row and action work in the three supported browsers and with
  keyboard only.
- The token or key appears in a log, an audit entry, a client API reply or the Settings page: it
  MUST NOT. Only the file path and the token's id and expiry are shown.
- Several orchestrator operators provision different daemons at once: tokens and files are per
  daemon id and never cross.

## Clarifications

### Session 2026-12-08

- Q: Does the orchestrator also start the container or pod and install the binary (FR-010)? → A: No;
  it only renders and delivers config and token to a prepared placement. _(agent-resolved:
  specs/orchestrator/spec.md#Out of scope (future work))_
- Q: What happens when an already enrolled daemon is provisioned again (FR-011)? → A: Refused with
  `daemon_enrolled` until the Owner revokes it. _(agent-resolved:
  crates/micold-daemon/src/orchestrator/enroll_api.rs, specs/1729-enrollment-ca/contracts/client-api.md)_
- Q: Where does the managed-daemon definition live (FR-012)? → A: In the request only; nothing is
  stored beyond the token and audit entry, and enrollment state is derived from the token store and
  the delivery attempt. _(agent-resolved: specs/1731-orchestrator-enrolls-daemons/spec.md#Key Entities,
  FR-006)_

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: An Owner MUST be able, from the web client, to provision a managed daemon of kind
  host, SSH, container or Kubernetes pod, and the orchestrator MUST render that daemon's
  `[orchestrator]` section (`url`, `enroll_url`, `ca_sha256`, `enrollment_token_file`) into its
  `daemon.toml`, validated by the same rules as `micold-daemon config check`.
- **FR-002**: Provisioning MUST create one fresh enrollment token for that daemon id and deliver
  it, as a file the config names, through the placement's own channel; no step other than the
  delivered config file and token is needed for the daemon to enroll (SC-004).
- **FR-013**: A daemon with no identity and an `[orchestrator].enrollment_token_file` MUST enroll
  from it at start-up, with no subcommand, and then remove the spent token file only after success (a spent token is
  not left behind). With an identity already present the token file is ignored; on a refused or
  unreachable enroll the daemon keeps running unenrolled and reports the reason.
- **FR-003**: The enrollment token and key MUST be handled as secrets: never in the config file's
  text, a log line, an audit entry, a client API reply (beyond the one-time reveal the token-create
  reply already has) or the web page.
- **FR-004**: In a container or pod, the daemon's `key_file` and `enrollment_token_file` MUST NOT be
  readable by the agent sessions the daemon starts, and a test MUST fail when they become readable.
- **FR-005**: The delivered token file and the key file the daemon writes MUST be mode 0600 and
  owned by the daemon process's user on every placement where ownership is observable (host,
  SSH, container file owner, pod Secret `defaultMode` with the pod's `runAsUser`/`fsGroup`).
- **FR-006**: Settings → Daemons MUST show, for a daemon being provisioned, an enrollment state
  (pending with expiry, enrolled, expired, revoked, refused with the reason, delivery failed) and, for an unspent token,
  how to provision again (for expired, revoked, refused and delivery-failed rows; never for pending or enrolled).
- **FR-007**: Provisioning MUST be refused for any role below Owner, when the orchestrator has no
  enrollment address, when the id is already enrolled, when the placement is invalid
  (`invalid_placement`: unknown kind, missing field, an SSH target or namespace the Owner's own
  settings do not allow) and when delivery fails (`delivery_failed`), each with a stable error reason.
- **FR-008**: Provisioning MUST be recorded in the audit log naming the actor, the daemon id, the
  placement kind and the outcome, never the token.
- **FR-009**: A failed or partial delivery MUST leave no usable token; a retry MUST replace what
  the failed attempt delivered.
- **FR-010**: The orchestrator MUST drive each placement's delivery through the existing core
  libraries (`micold_core::provision`, `::kube`, `::ssh`) rather than a second implementation.
  The orchestrator only renders and delivers the config and token to a placement the Owner already
  prepared (a running container, a reachable SSH host, an existing namespace); it does not start a
  container or pod or install the daemon binary.
- **FR-011**: Re-provisioning a daemon whose previous token is unused MUST revoke that token first;
  provisioning an id that is already enrolled is refused with `daemon_enrolled` until the Owner
  revokes the daemon in Settings → Daemons, as the token API does today (no "replace identity").
- **FR-012**: The web client MUST offer the provisioning action in Settings → Daemons.
  The action takes the placement (kind: host = the orchestrator's own machine, ssh, container, pod; SSH target, container runtime and name, cluster context, namespace and pod name) in the
  request and the orchestrator stores nothing beyond the token and the audit entry; it keeps no
  managed-daemon list.

### Key Entities

- **Managed daemon**: a daemon id with a placement kind (host, SSH, container, pod) and the
  placement's address, supplied per request and not stored. Becomes an enrolled daemon (existing registry record) after enrollment.
- **Enrollment token**: existing; one use, with an expiry, optionally bound to a daemon id (several
  live tokens may exist today). This feature requires at most one live token per provisioned daemon
  id, and gives it a visible state, "pending", in the daemon list.
- **Delivered configuration**: the rendered `daemon.toml` and token file at the placement; secrets
  by path only.
- **Enrollment state**: pending, enrolled, expired, revoked, refused (reason), delivery failed; derived from the token
  store and the delivery attempt, shown in Settings → Daemons.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001** (= `specs/orchestrator` SC-004): for each of the four placement kinds, a daemon
  provisioned by one Owner action enrolls and links with only the delivered config file and token;
  verified by an automated test per kind, zero manual steps.
- **SC-002**: in a container and in a pod, a session's attempts to read the key and token by path,
  environment, mount and process inspection yield zero bytes of either; the test fails when a mount
  or mode is loosened.
- **SC-003**: a secret scan over the logs, audit log, client API replies and rendered
  `daemon.toml` of a full provisioning run finds no token or key material.
- **SC-004**: the daemon's enrollment state in Settings → Daemons is correct (delivery failed only until the orchestrator restarts; the token store then still shows pending or expired) for every state in
  FR-006 within one feed update (no page reload), and each state is available as text to assistive
  technology.
- **SC-005**: no existing enrollment, link or sandbox test changes behaviour; the default test
  suite needs no container runtime or cluster.

## Assumptions

- The enrollment protocol, CA, token store, revoke and the `[orchestrator]` schema are done and are
  not changed, except to expose token state in the daemon list, to record a refused enroll attempt
  against its daemon id, and for the daemon-side start-up enrollment of FR-013.
- The core placement libraries still work as their tests show and can be called from the
  orchestrator process; reviving a removed client is not part of this feature.
- Delivery to the placement uses credentials the orchestrator already has (an SSH identity, a
  container runtime, a kubeconfig); configuring those is out of scope.
- The key never leaves the daemon: `micold-daemon enroll` generates it on the placement, so only the
  token travels (this is what makes FR-004 about the token and the placed key, not about
  transporting a key).

## Out of Scope

- Changes to the CA, the token format, certificate lifetime, renewal or revocation (#1729).
- The TLS link itself (#1730) and the orchestrator-to-daemon routing.
- Installing, upgrading or starting daemons beyond delivering config and token to a prepared placement (FR-010).
- Editing the rest of a daemon's `daemon.toml` from the web client (#1525's settings form was
  retired with the app).
- A terminal view, multi-tenancy, end-to-end encryption (epic out-of-scope list).
