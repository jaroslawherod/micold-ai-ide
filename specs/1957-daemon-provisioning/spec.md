# Feature Specification: Daemon provisioning in the orchestrator

**Feature Branch**: `feat/1957_triage-daemon-provisioning`

**Created**: 2026-12-08

**Status**: Draft

**Input**: User description: "Issue #1957 (part of #1722, M7, FR-044 of `specs/1722-rn-client-k8s`): move daemon provisioning (`micold_core::provision`, feature 806, and the Kubernetes runtime of feature 686) behind a `Provisioner` trait in the orchestrator, with three kinds: local container, SSH host, Kubernetes pod. Owner-only add, start, stop and remove in the web client. The pod provisioner uses a ServiceAccount with a namespaced Role in one sessions namespace and is off by default in the chart."

## Background: what exists today

- The web client lists daemons and can only **forget an offline daemon** or reconnect/revoke one
  (`packages/protocol/src/api.ts`: `listDaemonDetails`, `forgetDaemon`, `reconnectDaemon`). It cannot
  create a daemon, start one or stop one.
- Provisioning code still lives in the client-side library (`crates/micold-core/src/{provision,kube,ssh}`):
  reach a container, SSH host or pod, copy the daemon in, start it, check its version, report
  progress and failures. The orchestrator never provisions; the only way to get a container, SSH or
  pod daemon today is to run that code from a client, and the iced desktop app that did so was
  retired in #1959 (replaced by the web client, #2061 and #2198).
- A daemon that is started links to the orchestrator itself and appears in the daemon list, with an
  enrollment token and a certificate (`specs/orchestrator`, issues #1726 and #1734).

## Clarifications

### Session 2026-12-08

- Q: Where is this feature in the parity plan? -> A: It is the "daemon provisioning" v2 row of the
  parity matrix (`specs/1722-rn-client-k8s`, FR-044) and reverses the base orchestrator spec's "out
  of scope: the orchestrator provisioning daemons".
- Q: How is an SSH host's first key trusted (FR-013)? -> A: Pin after the owner confirms the shown
  fingerprint in the web client; unknown or changed keys are refused until then. An owner-supplied
  known-hosts entry is not needed. _(agent-resolved: specs/489-ssh-remote-daemon/spec.md#FR-010 forbids
  auto-accepting or recording a key on the user's behalf; an explicit owner confirmation is not that)_
- Q: Do credential shares and AI CLI sign-ins carry over (FR-016)? -> A: Yes, with the same
  explicit-allow semantics; #1958 is now the Kubernetes live view and the secret settings were delivered
  by #2061, #2126 and #2175. _(agent-resolved: specs/806-container-daemon-ssh-provisioning/spec.md#FR-013,
  specs/686-kubernetes-daemon-runtime/spec.md#FR-008)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Add and start a container or SSH-host daemon from the web client (Priority: P1)

The owner opens the daemons view in the web client, chooses to add a daemon, picks **container** or
**SSH host**, fills in the form (image or host, resources, AI CLI selection) and saves. The
orchestrator records the daemon, and on **Start** provisions it: reaches the target, copies in the
daemon build for the target's platform, starts it, checks its version. The daemon then links to the
orchestrator and shows online, with live progress and a named reason if a step fails.

**Why this priority**: Without it the web client has no way to create a daemon at all, which blocks
retiring the desktop app and leaves a new deployment with no daemons.

**Independent Test**: Against a real container runtime (and an SSH test host), add a daemon through
the owner's API, start it, and observe it online in the daemon list; no other story is needed.

**Acceptance Scenarios**:

1. **Given** the owner is signed in, **When** they add a container daemon with the basic image and
   start it, **Then** the orchestrator provisions it, progress steps are visible while it runs, and
   the daemon appears online within the bounded start time.
2. **Given** a reachable SSH host with a key the orchestrator holds, **When** the owner adds and
   starts an SSH-host daemon whose host key the owner has confirmed, **Then** the daemon is copied to
   the host, started, and appears online.
2a. **Given** an SSH host whose key the owner has not yet confirmed, **When** the owner starts its
   daemon, **Then** the start is refused and the fingerprint the host offers is shown; **When** the
   owner confirms it and starts again, **Then** the start goes ahead.
2b. **Given** a pinned SSH host whose key has since changed, **When** the owner starts its daemon,
   **Then** the start is refused with the pinned and the offered fingerprints shown, until the owner
   explicitly confirms the new one.
3. **Given** a start step fails (target unreachable, copy refused, version mismatch, step timeout),
   **When** the owner looks at the daemon, **Then** it shows the failed step and its cause, and no
   container or process created in that attempt is left behind.
4. **Given** a stopped provisioned daemon, **When** the owner edits its settings and saves, **Then**
   the new settings are stored and applied on the next start, not to a running one.
5. **Given** a running provisioned daemon whose version differs from the orchestrator's, **When** the
   owner tries to start a session on it, **Then** it is refused naming both versions, and the daemon's
   existing sessions keep running.
6. **Given** a non-owner user (member or viewer), **When** they try to add, start, stop or remove a
   provisioned daemon, **Then** the orchestrator refuses with a permission error and nothing changes.

---

### User Story 2 - Stop and remove a provisioned daemon (Priority: P1)

The owner stops a running provisioned daemon (it goes offline, its target resources stay where the
kind keeps them) and later removes it entirely (the orchestrator deletes what it created, forgets the
daemon and revokes its credentials).

**Why this priority**: Completes the lifecycle: without stop and remove, provisioned daemons leak
resources and credentials.

**Independent Test**: Provision a container daemon, stop it, confirm offline and not running on the
target, remove it, confirm the target resource and the registry record are gone.

**Acceptance Scenarios**:

1. **Given** a running provisioned daemon with active sessions, **When** the owner chooses stop,
   **Then** the web client asks for confirmation naming the sessions, and after confirming the daemon
   goes offline.
2. **Given** a stopped provisioned daemon, **When** the owner removes it after confirming, **Then**
   the orchestrator deletes the resources it created for it, revokes its certificate, and the daemon
   disappears from the list for every client.
3. **Given** a provisioned daemon whose target is no longer reachable, **When** the owner removes it,
   **Then** the record is still removed and the leftovers on the target are reported by name.

---

### User Story 3 - Add a Kubernetes pod daemon (Priority: P2)

On a deployment where the pod provisioner is switched on, the owner adds a **Kubernetes pod** daemon
from the web client. The orchestrator creates the pod and its persistent volume in one sessions
namespace through a ServiceAccount whose Role is limited to that namespace, and the pod's daemon
links to the orchestrator inside the cluster.

**Why this priority**: The Kubernetes deployment is the P2 audience of #1722; the container and SSH
paths unblock everyone else first.

**Independent Test**: Install the chart with the pod provisioner enabled in a throwaway cluster, add a
pod daemon, see it online; with it disabled, the kind is not offered and no Role exists.

**Acceptance Scenarios**:

1. **Given** the chart installed with the pod provisioner enabled, **When** the owner adds and starts
   a pod daemon, **Then** a pod with a persistent volume is created in the sessions namespace and the
   daemon appears online.
2. **Given** the default chart values, **When** the chart is rendered, **Then** no provisioner
   ServiceAccount, Role or RoleBinding exists and the web client does not offer the pod kind.
3. **Given** the pod provisioner is enabled, **When** it is denied by the cluster (RBAC, quota,
   missing storage class), **Then** the failure names the cause.
4. **Given** the provisioner's credentials, **When** they are used to touch anything outside the
   sessions namespace, **Then** the cluster refuses.

---

### User Story 4 - Existing standing daemons are unaffected (Priority: P3)

A daemon the owner started by hand, or the chart's example StatefulSet, keeps working with no change.
Provisioned and standing daemons sit in one list; only provisioned ones have start, stop and remove.

**Why this priority**: Protects what works today.

**Independent Test**: Enroll a daemon by token, add a provisioned one, confirm the list shows both and
the lifecycle actions appear only on the provisioned one.

**Acceptance Scenarios**:

1. **Given** a daemon enrolled by token, **When** the owner views it, **Then** it offers forget/revoke
   as today and no start, stop or remove-resources actions.
2. **Given** the orchestrator restarts, **When** it comes back, **Then** provisioned daemons are still
   listed with their last known state and, if they were started, they re-link by themselves.

### Edge Cases

- **Empty input**: an add with no name, an unknown kind, an empty image or host, or resource values
  that are zero or not numbers is rejected with a field-level reason; nothing is stored.
- **Concurrent starts**: two starts of one daemon (from one or two browsers, or
  during a restart) result in one container, process or pod; the second reports "already starting".
- **Concurrency across daemons**: starting or failing one daemon never changes the state or
  responsiveness of another daemon, a session or any client (Principle II).
- **Two owners' browsers**: a change by one owner (add, remove, state change) appears in the other's
  daemon list without a reload.
- **Orchestrator restart mid-start**: an interrupted start is shown failed with reason "interrupted"
  and its partial resources are cleaned up on the next start or remove.
- **Unavailable kind**: when the orchestrator's environment cannot offer a kind (no container runtime
  on its host, in-cluster with the pod provisioner off), that kind is not offered, and an API request
  for it is refused with the reason.
- **Version mismatch**: after an orchestrator upgrade, a running provisioned daemon of an older version
  keeps running and shows both versions; no new session starts on it, its running sessions are not ended,
  and Replace is offered only when it has no sessions.
- **Stop during start**: a stop issued while a start runs cancels the start and leaves no half-started
  container, process or pod.
- **Changed host key**: an SSH host presenting a key other than the pinned one is refused at start
  and at any later connection until the owner re-confirms (FR-013).
- **Duplicate name**: an add whose name is already in use is refused, naming the existing daemon.
- **Target reachable but wrong platform**: no daemon build exists for the target's platform; the start
  fails naming it before copying anything.
- **Browser differences** (Principle VI): the add form, progress and confirmations work on current
  Chrome, Firefox and Safari and at widths below 600 px; progress does not depend on a long-lived
  connection that a mobile browser drops (it reads current state on return).
- **Secrets**: no private key, token or kubeconfig credential is ever returned by the API or written to
  logs, progress or errors.
- **Name clash with cluster resources** the orchestrator did not create: the pod provisioner refuses to
  adopt or modify them.

## Requirements *(mandatory)*

### Functional Requirements

**Provisioner abstraction**

- **FR-001**: The orchestrator MUST provision every kind of daemon through one provisioner contract
  with the operations create, start, stop, remove and report-state; the kinds local container, SSH
  host and Kubernetes pod are implementations of it, and the web client and orchestrator API are the
  same for all of them apart from each kind's own fields.
- **FR-002**: Every kind MUST behave the same for authorization, audit, progress display and state
  reporting: the same owner-only rule, the same audit record and the same progress and failure
  shape, whatever the kind.
- **FR-003**: The orchestrator MUST persist every provisioned daemon (kind, settings, desired state,
  last known state, last failure) in its store, and MUST restore them after a restart.

**Owner-only actions**

- **FR-004**: Only the owner MUST be able to add, edit, start, stop and remove a provisioned daemon;
  any other role MUST be refused, and every attempt, allowed or refused, MUST be recorded in the audit
  trail with the actor, daemon and action.
- **FR-005**: The web client MUST offer add, edit, start, stop and remove for provisioned daemons to the
  owner and MUST hide them from other roles.
- **FR-006**: Stop of a daemon with active sessions, and remove of any provisioned daemon, MUST
  require an explicit confirmation naming what will be stopped or deleted.

**Start, progress and failure**

- **FR-007**: Starting a container or SSH-host daemon MUST reach the target, copy the daemon build for
  the target's platform, start it, and check that its version equals the orchestrator-supported
  version, with each step bounded in time.
- **FR-007a**: A provisioned daemon that is running or re-linking with a version different from the
  orchestrator-supported one MUST be shown with both versions and an explanation, and MUST be
  replaceable by the owner only when it runs no sessions (feature 489 FR-011). The orchestrator MUST NOT start new sessions on a mismatched daemon and MUST NOT end its running sessions to resolve the mismatch.
- **FR-008**: Progress (current step, copy percentage, install output) MUST be visible in the web
  client while a start runs, and the current state MUST be readable after a page reload.
- **FR-009**: A failed start MUST report the failed step, its cause and the elapsed time, and MUST NOT
  leave a container, process, pod or secret that this attempt created.
- **FR-010**: Concurrent starts of one daemon MUST result in one container, process or pod.
- **FR-011**: Starting, provisioning or failing one daemon MUST NOT change the state of another
  daemon, any session or any connected client.

**Kinds**

- **FR-012**: A **local container** daemon MUST offer the same two image choices as feature 806 (the
  basic image, or the owner's own image given as a reference or as an archive uploaded in the web
  client) and per-daemon resource limits (CPU, memory, process count and storage) applied on every
  start; the released daemon image MUST NOT be offered or defaulted.
- **FR-013**: An **SSH host** daemon MUST authenticate with a key the orchestrator holds for it, and
  MUST refuse an unknown or changed host key (feature 489 FR-010; a key is never auto-accepted). The
  orchestrator generates the SSH key and shows the owner its public part to authorize on the host;
  the private part is never shown. The first key is trusted only by an explicit owner action: the
  orchestrator reads the key the host offers, shows its fingerprint in the web client, and pins it for
  that daemon only after the owner confirms it; nothing is pinned before. A key that differs from the
  pinned one is refused until the owner explicitly re-confirms the new fingerprint.
- **FR-014**: A **Kubernetes pod** daemon MUST run in the one configured sessions namespace as a
  non-root user with a read-only root filesystem, store its worktrees on a persistent volume, and be
  labeled so that every resource it created is attributable to that daemon.
- **FR-015**: A pod daemon in the cluster MUST reach the orchestrator through the cluster's internal
  address and MUST NOT require an external route.
- **FR-016**: Per-daemon AI CLI selection (which CLIs are installed on start and offered as session
  providers) MUST be carried over for container and pod daemons; credential sharing and AI CLI
  sign-ins MUST be carried over too, with unchanged semantics: they reach a container only through
  the credential shares the owner allows (feature 806 FR-013) and a pod only as Kubernetes secrets the
  owner explicitly allows (feature 686 FR-008); with none allowed, none is created or mounted. The
  orchestrator-owned secret settings (GitHub and Jira tokens, environment) stay out of scope.
- **FR-016a**: A pod daemon's project repository MUST be cloned into its volume on start, using a
  push/pull credential only when the owner allows one (feature 686 FR-007, FR-008); how credentials
  are supplied is per FR-016 (only the credentials the owner allowed).

**Kubernetes access control**

- **FR-017**: The pod provisioner MUST be **off by default**; with it off, the chart MUST create no
  ServiceAccount, Role or RoleBinding for provisioning, and the pod kind MUST NOT be offered.
- **FR-018**: With it on, the chart MUST create a ServiceAccount and a namespaced Role limited to the
  sessions namespace and to pods, persistent volume claims and secrets there; no ClusterRole and no
  rights outside that namespace.
- **FR-019**: Standing daemons from the chart's example StatefulSet MUST need no Kubernetes API access.

**Removal and lifecycle**

- **FR-020**: Stop of a container, SSH-host or pod daemon MUST end its running daemon process (or
  pod) and keep its stored worktrees. Remove of an SSH-host daemon MUST delete the daemon build and its
  state on the host. The owner authorizes the public key by hand (FR-013), so the orchestrator installs
  no key and removes none; Remove tells the owner to revoke the public key on the host and leaves the
  host's own files and user alone. Remove MUST also delete the orchestrator-held key pair and the
  pinned host key for that daemon. Remove of any kind MUST delete the target resources the orchestrator created, revoke the
  daemon's certificate and delete its registry record.
- **FR-021**: Remove MUST succeed in the registry even when the target is unreachable, and then list
  the leftovers by name.
- **FR-022**: A daemon the orchestrator provisioned MUST re-link by itself after an orchestrator
  restart, and the orchestrator MUST NOT re-provision it unless asked.

**Security and operations**

- **FR-023**: Private keys, tokens and cluster credentials used for provisioning MUST be stored
  encrypted or by reference to a secret, and MUST NOT appear in any API response, log, progress line
  or audit record.
- **FR-024**: The orchestrator MUST work with all three kinds absent (provisioning disabled) exactly as
  today, and MUST report in its capabilities which kinds this deployment offers.
- **FR-025**: No client build MUST contain provisioning behavior once this feature ships: the web
  client and any remaining client library only call the orchestrator. "Client build" means any client crate, binary or package (the web client, `packages/protocol`, remaining client library crates); none may depend on the provisioning modules, which only orchestrator crates may use.

### Key Entities

- **Provisioned daemon**: a daemon the orchestrator created and can start, stop and remove. Name, kind,
  kind-specific settings (image or host or namespace, resources, AI CLI selection), desired state,
  last known state, last failure, tenant, owner of the action.
- **Provisioner**: the contract one kind implements: create, start, stop, remove, report state, and a
  declaration of whether this deployment can offer it.
- **Start attempt**: one run of a start with its ordered steps, per-step state, timings and outcome.
- **Provisioning credential**: an SSH key, or the cluster ServiceAccount, used to reach a target;
  never readable back.
- **Sessions namespace**: the one Kubernetes namespace where pod daemons, their volumes and secrets live.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: An owner can go from an empty daemon list to an online container daemon using only the
  web client, in under 5 minutes on a warm image cache, with no step outside the web client.
- **SC-002**: 100% of add, start, stop and remove attempts by a non-owner are refused and appear in the
  audit trail.
- **SC-003**: In 100 repeated failed starts across all injected failure steps, zero containers,
  processes, pods or secrets remain from the failed attempts.
- **SC-004**: Rendering the chart with default values yields zero provisioning ServiceAccounts, Roles
  or RoleBindings; with the provisioner on, the Role grants nothing outside one namespace.
- **SC-005**: Starting any one daemon causes no more than a 10% change in the response time of
  operations on other daemons while it runs, measured as the median of at least 20 operations against a fake target with an injected delay, with and without the start.
- **SC-006**: Every row of the parity matrix's "daemon provisioning" entry has an end-to-end test on the
  web client, and the retirement issue (#1959) needs no client-side provisioning step.
- **SC-007**: After an orchestrator restart, 100% of daemons that were running re-link without any
  owner action within 60 seconds.

## Assumptions

- The orchestrator process (or its host) can reach a container runtime for the local-container kind;
  an orchestrator running inside a cluster without one simply does not offer that kind (FR-024).
- Daemon builds for each supported target platform ship with the orchestrator image, as the client
  carried them before.
- Provisioned daemons enroll with a single-use token the orchestrator mints at start; the existing
  enrollment and certificate flow (#1726, #1734) is reused, not changed.
- Daemons already provisioned by the retired desktop app are not migrated: they stay linked as standing
  daemons (forget and revoke only); the owner re-adds them as provisioned ones if wanted.
- Single tenant today; every record still carries the tenant id.
- The state of record is the orchestrator's own store: SQLite and local files in local mode, PostgreSQL
  in an opt-in network deployment (`specs/1722-rn-client-k8s`, storage decision). The container and
  SSH kinds work in local mode with no external service; the web client reads it through the existing daemon list feed.

## Out of scope

- Secret settings (GitHub and Jira tokens, environment): already delivered by #2061, #2126 and #2175.
- The Kubernetes live view and large editor of the v2 rows.
- Removing the iced crates: issue #1959.
- Editing a container's image in place while it runs; edits apply on the next start.
- Clusters other than the one the orchestrator is installed in, and several sessions namespaces.
- Autoscaling, scheduling or quota management of daemons.
