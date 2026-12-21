# Feature Specification: Daemon provisioning in the orchestrator

**Feature Branch**: `feat/1957_triage-daemon-provisioning`

**Created**: 2026-12-08

**Status**: Implemented 2026-12-18 (M1-M7; amended 2026-12-13: Kubernetes only, owner decision; see *Scope decision*)

**Input**: Issue #1957 (part of #1722, M7, FR-044 of `specs/1722-rn-client-k8s`): the orchestrator provisions daemons itself behind a `Provisioner` contract. Since the owner decision of 2026-12-13 the only kind is the **Kubernetes pod**: owner-only add, start, stop and remove in the web client; the pod provisioner uses a ServiceAccount with a namespaced Role in one sessions namespace and is off by default in the chart.

## Scope decision (2026-12-13)

Owner: "Kubernetes is the only runtime. No container sandbox, no SSH hosts, no sidecar mode, no desktop app. Trim #1957 to the Kubernetes pod provisioning path." #2492 removes the other runtimes (`sandbox/`, `ssh/`, `provision/`, `kube/` of `micold-core`) and #2491 retires the desktop app. This spec therefore keeps only the pod path and must not depend on any module #2492 removes: pod provisioning is new code in `micold_core::orchestrator::provisioning` (pure rules, neutral) and `crates/micold-daemon/src/orchestrator/provisioning/` (I/O), and never calls `micold_core::{provision,kube,ssh,sandbox}`. The earlier container and SSH-host kinds, the image-archive upload, host-key pinning and the SSH key handling are dropped; the list is in the ledger section "Dropped by the Kubernetes-only decision" and in the table at the end of this file.

## Background: what exists today

- The web client lists daemons and can only **forget an offline daemon** or reconnect/revoke one
  (`packages/protocol/src/api.ts`: `listDaemonDetails`, `forgetDaemon`, `reconnectDaemon`). It cannot
  create a daemon, start one or stop one.
- The orchestrator never provisions. The chart's example StatefulSet starts standing daemons; the
  client-side library that created pods (`crates/micold-core/src/kube`) has no caller since the desktop
  app was retired (#1959, #2048) and #2492 removes it.
- A daemon that is started links to the orchestrator itself and appears in the daemon list, with an
  enrollment token and a certificate (`specs/orchestrator`, issues #1726 and #1734). The chart's
  StatefulSet already shows the pattern: an `enroll` init container spends a single-use token
  (`micold-daemon enroll --token-file ... --enroll-url ... --ca-sha256 ... --out-dir ...`), then the
  daemon container starts with its certificate.

## Clarifications

### Session 2026-12-08

- Q: Where is this feature in the parity plan? -> A: It is the "daemon provisioning" v2 row of the
  parity matrix (`specs/1722-rn-client-k8s`, FR-044) and reverses the base orchestrator spec's "out
  of scope: the orchestrator provisioning daemons".
- Q: Do credential shares and AI CLI sign-ins carry over (FR-016)? -> A: Yes for the pod, with the same
  explicit-allow semantics (`specs/686-kubernetes-daemon-runtime/spec.md#FR-008`); the orchestrator-owned
  secret settings were delivered by #2061, #2126 and #2175. _(agent-resolved)_

### Session 2026-12-13

- Q: Which runtimes does the provisioner offer? -> A: Only the Kubernetes pod. _(decided by owner: "Kubernetes
  is the only runtime. No container sandbox, no SSH hosts, no sidecar mode, no desktop app"; #2492, #2491)_
- Q: How does a pod daemon get its build and start without SSH? -> A: The pod's image is the daemon image
  (chart `daemons.image` or the orchestrator's own image); an `enroll` init container spends the single-use
  token held in a Secret, the daemon container starts with the certificate, as in the chart's StatefulSet.
  Nothing is copied into the pod and nothing executes in it from the orchestrator. _(agent-resolved: the only
  way that needs neither `ssh/` nor `provision/`, both removed by #2492; plan D1)_
- Q: AI CLI selection per daemon? -> A: Dropped as a provisioning field: AI CLIs ship in the daemon image
  (the install-on-start step ran over SSH). AI CLI sign-ins still reach a pod only as Secrets the owner
  allows (FR-016). _(agent-resolved: `offered_clis` is removed by #2492)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Add and start a pod daemon from the web client (Priority: P1)

On a deployment where the pod provisioner is switched on, the owner opens the daemons view in the web
client, chooses to add a daemon, fills in the form (name, image, resources, storage size and class, optional
project repository, allowed secrets) and saves. The orchestrator records the daemon, and on **Start**
creates the pod and its persistent volume in the one sessions namespace through a ServiceAccount whose Role
is limited to that namespace. The pod's daemon links to the orchestrator inside the cluster and shows online,
with live progress and a named reason if a step fails.

**Why this priority**: Without it the web client has no way to create a daemon at all, which blocks a new
deployment from having daemons.

**Independent Test**: Install the chart with the pod provisioner enabled in a kind cluster, add a pod
daemon through the owner's API, start it, observe it online; the daemon integration tests prove the same
against a fake cluster.

**Acceptance Scenarios**:

1. **Given** the chart installed with the pod provisioner enabled and the owner signed in, **When** they add
   and start a pod daemon, **Then** a pod with a persistent volume is created in the sessions namespace,
   progress steps are visible while it runs, and the daemon appears online within the bounded start time.
2. **Given** the pod provisioner is enabled, **When** the cluster denies a step (RBAC, quota, missing
   storage class), **Then** the daemon shows the failed step and the named cause, and no pod, volume or
   Secret created in that attempt is left behind.
3. **Given** a stopped provisioned daemon, **When** the owner edits its settings and saves, **Then** the
   new settings are stored and applied on the next start, not to a running one.
4. **Given** a running provisioned daemon whose version differs from the orchestrator's, **When** the owner
   tries to start a session on it, **Then** it is refused naming both versions, and the daemon's existing
   sessions keep running.
5. **Given** a non-owner user (member or viewer), **When** they try to add, start, stop or remove a
   provisioned daemon, **Then** the orchestrator refuses with a permission error, nothing changes and the
   attempt is audited.
6. **Given** the default chart values, **When** the chart is rendered, **Then** no provisioner
   ServiceAccount, Role or RoleBinding exists and the web client does not offer the pod kind.
7. **Given** the provisioner's credentials, **When** they are used to touch anything outside the sessions
   namespace, **Then** the cluster refuses.

---

### User Story 2 - Stop and remove a pod daemon (Priority: P1)

The owner stops a running pod daemon (it goes offline, its volume stays) and later removes it entirely (the
orchestrator deletes the pod, volume and Secrets it created, forgets the daemon and revokes its credentials).

**Why this priority**: Completes the lifecycle: without stop and remove, provisioned daemons leak resources
and credentials.

**Independent Test**: Provision a pod daemon (fake cluster), stop it, confirm offline and no pod; remove it,
confirm pod, volume, Secrets and the registry record are gone.

**Acceptance Scenarios**:

1. **Given** a running pod daemon with active sessions, **When** the owner chooses stop, **Then** the web
   client asks for confirmation naming the sessions, and after confirming the daemon goes offline and its
   volume stays.
2. **Given** a stopped pod daemon, **When** the owner removes it after confirming, **Then** the orchestrator
   deletes the pod, volume and Secrets it created for it, revokes its certificate, and the daemon
   disappears from the list for every client.
3. **Given** a pod daemon whose cluster is no longer reachable, **When** the owner removes it, **Then** the
   record is still removed and the leftovers are reported by name.

---

### User Story 3 - Existing standing daemons are unaffected (Priority: P3)

A daemon the owner started by hand, or the chart's example StatefulSet, keeps working with no change.
Provisioned and standing daemons sit in one list; only provisioned ones have start, stop and remove.

**Why this priority**: Protects what works today.

**Independent Test**: Enroll a daemon by token, add a provisioned one, confirm the list shows both and the
lifecycle actions appear only on the provisioned one.

**Acceptance Scenarios**:

1. **Given** a daemon enrolled by token, **When** the owner views it, **Then** it offers forget/revoke as
   today and no start, stop or remove-resources actions.
2. **Given** the orchestrator restarts, **When** it comes back, **Then** provisioned daemons are still listed
   with their last known state and, if they were started, they re-link by themselves.

### Edge Cases

- **Empty input**: an add with no name, an unknown kind, an empty image, or resource values that are zero or
  not numbers is rejected with a field-level reason; nothing is stored.
- **Concurrent starts**: two starts of one daemon (from one or two browsers, or during a restart) result in
  one pod; the second reports "already starting".
- **Concurrency across daemons**: starting or failing one daemon never changes the state or responsiveness of
  another daemon, a session or any client (Principle II).
- **Two owners' browsers**: a change by one owner (add, remove, state change) appears in the other's daemon
  list without a reload.
- **Orchestrator restart mid-start**: an interrupted start is shown failed with reason "interrupted" and its
  partial resources are cleaned up on the next start or remove.
- **Unavailable kind**: with the pod provisioner off, no ServiceAccount token, or no SQL store, the pod kind
  is not offered, and an API request for it is refused with the reason.
- **Version mismatch**: after an orchestrator upgrade, a running provisioned daemon of an older version keeps
  running and shows both versions; no new session starts on it, its running sessions are not ended, and
  Replace is offered only when it has no sessions.
- **Stop during start**: a stop issued while a start runs cancels the start and leaves no half-started pod.
- **Duplicate name**: an add whose name is already in use is refused, naming the existing daemon.
- **Browser differences** (Principle VI): the add form, progress and confirmations work on current Chrome,
  Firefox and Safari and at widths below 600 px; progress does not depend on a long-lived connection that a
  mobile browser drops (it reads current state on return).
- **Secrets**: no token, Secret value or cluster credential is ever returned by the API or written to logs,
  progress or errors.
- **Name clash with cluster resources** the orchestrator did not create: the pod provisioner refuses to adopt
  or modify them.

## Requirements *(mandatory)*

Numbers are kept from the first version so commits and the ledger stay traceable; dropped ones are listed in
*Dropped requirements*.

### Functional Requirements

**Provisioner abstraction**

- **FR-001**: The orchestrator MUST provision daemons through a provisioner contract with the operations
  create, start, stop, remove and report-state. The Kubernetes pod is its only production implementation; a
  fake implements it in tests. The web client and orchestrator API carry no runtime choice.
- **FR-002**: Provisioning MUST have one authorization, audit, progress display and state-reporting path
  (the same owner-only rule, the same audit record and the same progress and failure shape).
- **FR-003**: The orchestrator MUST persist every provisioned daemon (settings, desired state, last known
  state, last failure) in its store, and MUST restore them after a restart.

**Owner-only actions**

- **FR-004**: Only the owner MUST be able to add, edit, start, stop and remove a provisioned daemon; any
  other role MUST be refused, and every attempt, allowed or refused, MUST be recorded in the audit trail
  with the actor, daemon and action.
- **FR-005**: The web client MUST offer add, edit, start, stop and remove for provisioned daemons to the
  owner and MUST hide them from other roles.
- **FR-006**: Stop of a daemon with active sessions, and remove of any provisioned daemon, MUST require an
  explicit confirmation naming what will be stopped or deleted.

**Start, progress and failure**

- **FR-007**: Starting a pod daemon MUST create its Secrets, volume and pod, wait for the pod to run, wait
  for the daemon to link, and check that its version equals the orchestrator-supported version, with each
  step bounded in time.
- **FR-007a**: A provisioned daemon that is running or re-linking with a version different from the
  orchestrator-supported one MUST be shown with both versions and an explanation, and MUST be replaceable by
  the owner only when it runs no sessions. The orchestrator MUST NOT start new sessions on a mismatched
  daemon and MUST NOT end its running sessions to resolve the mismatch.
- **FR-008**: Progress (current step) MUST be visible in the web client while a start runs, and the current
  state MUST be readable after a page reload.
- **FR-009**: A failed start MUST report the failed step, its cause and the elapsed time, and MUST NOT leave
  a pod, volume or Secret that this attempt created.
- **FR-010**: Concurrent starts of one daemon MUST result in one pod.
- **FR-011**: Starting, provisioning or failing one daemon MUST NOT change the state of another daemon, any
  session or any connected client.

**Kubernetes pod**

- **FR-014**: A pod daemon MUST run in the one configured sessions namespace as a non-root user with a
  read-only root filesystem, store its worktrees on a persistent volume, and be labeled so that every
  resource it created is attributable to that daemon.
- **FR-015**: A pod daemon MUST reach the orchestrator through the cluster's internal address and MUST NOT
  require an external route.
- **FR-016**: Credential sharing and AI CLI sign-ins MUST reach a pod only as Kubernetes Secrets the owner
  explicitly allows (feature 686 FR-008); with none allowed, none is created or mounted. The
  orchestrator-owned secret settings (GitHub and Jira tokens, environment) stay out of scope.
- **FR-016a**: A pod daemon's project repository MUST be cloned into its volume on start (by an init
  container of the pod), using a push/pull credential only when the owner allows one (feature 686 FR-007,
  FR-008).

**Kubernetes access control**

- **FR-017**: The pod provisioner MUST be **off by default**; with it off, the chart MUST create no
  ServiceAccount, Role or RoleBinding for provisioning, and the pod kind MUST NOT be offered.
- **FR-018**: With it on, the chart MUST create a ServiceAccount and a namespaced Role limited to the
  sessions namespace and to pods, persistent volume claims and secrets there; no ClusterRole and no rights
  outside that namespace.
- **FR-019**: Standing daemons from the chart's example StatefulSet MUST need no Kubernetes API access.

**Removal and lifecycle**

- **FR-020**: Stop of a pod daemon MUST delete its pod and keep its volume. Remove MUST delete the pod,
  volume and Secrets the orchestrator created, revoke the daemon's certificate and delete its registry
  record.
- **FR-021**: Remove MUST succeed in the registry even when the cluster is unreachable, and then list the
  leftovers by name.
- **FR-022**: A daemon the orchestrator provisioned MUST re-link by itself after an orchestrator restart, and
  the orchestrator MUST NOT re-provision it unless asked.

**Security and operations**

- **FR-023**: Tokens, Secret values and the ServiceAccount token used for provisioning MUST NOT appear in any
  API response, log, progress line or audit record.
- **FR-024**: The orchestrator MUST work with provisioning disabled exactly as today, and MUST report in its
  capabilities whether the pod kind is offered.
- **FR-025**: No client build MUST contain provisioning behavior: the web client, `packages/protocol` and any
  client crate only call the orchestrator; none may depend on the provisioning modules, which only
  orchestrator crates may use.
- **FR-026**: Pod provisioning MUST NOT depend on `micold_core::{sandbox, ssh, provision, kube}` (removed by
  #2492) or on a local container runtime, an SSH client, a sidecar or loopback mode.

### Dropped requirements (Kubernetes-only decision)

| Requirement | Was | Why |
|---|---|---|
| FR-007 container/SSH parts | reach, copy, install and start over SSH | no SSH, nothing is copied: the pod runs the daemon image |
| FR-012 | container kind: images, archive upload, limits | no container runtime |
| FR-013 | SSH host kind, host-key pinning | no SSH hosts |
| FR-016 container side, AI CLI install selection | per-daemon CLI install | install-on-start ran over SSH; CLIs ship in the image |
| FR-020 SSH parts | remove of SSH host, key pair and pinned key deletion, revoke notice | no SSH hosts, no orchestrator-held SSH key |
| FR-024 "all three kinds" | capabilities of three kinds | one kind |
| US1 scenarios 2, 2a, 2b | SSH start, host key confirm and change | no SSH hosts |

### Key Entities

- **Provisioned daemon**: a pod daemon the orchestrator created and can start, stop and remove. Name,
  settings (image, resources, storage, project repository, allowed secrets), desired state, last known
  state, last failure, tenant, owner of the action.
- **Provisioner**: the contract the pod kind implements: create, start, stop, remove, report state, and a
  declaration of whether this deployment can offer it.
- **Start attempt**: one run of a start with its ordered steps, per-step state, timings and outcome.
- **Provisioning credential**: the cluster ServiceAccount; never readable back.
- **Sessions namespace**: the one Kubernetes namespace where pod daemons, their volumes and Secrets live.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: An owner can go from an empty daemon list to an online pod daemon using only the web client,
  in under 5 minutes on a warm image cache, with no step outside the web client.
- **SC-002**: 100% of add, start, stop and remove attempts by a non-owner are refused and appear in the
  audit trail.
- **SC-003**: In 100 repeated failed starts across all injected failure steps, zero pods, volumes or
  Secrets remain from the failed attempts.
- **SC-004**: Rendering the chart with default values yields zero provisioning ServiceAccounts, Roles or
  RoleBindings; with the provisioner on, the Role grants nothing outside one namespace.
- **SC-005**: Starting any one daemon causes no more than a 10% change in the response time of operations on
  other daemons while it runs, measured as the median of at least 20 operations against a fake cluster with
  an injected delay, with and without the start.
- **SC-006**: Every row of the parity matrix's "daemon provisioning" entry has an end-to-end test on the web
  client.
- **SC-007**: After an orchestrator restart, 100% of daemons that were running re-link without any owner
  action within 60 seconds.

## Assumptions

- The orchestrator runs in the cluster it provisions into (the chart); a deployment outside a cluster
  simply does not offer the pod kind (FR-024).
- The daemon image the pods run ships with the orchestrator release (chart `daemons.image`).
- Provisioned daemons enroll with a single-use token the orchestrator mints at start; the existing
  enrollment and certificate flow (#1726, #1734) is reused, not changed.
- Daemons enrolled by hand stay standing daemons (forget and revoke only).
- Single tenant today; every record still carries the tenant id.
- The state of record is the orchestrator's SQL store (SQLite or PostgreSQL); the pod kind requires one.

## Out of scope

- Container, SSH-host, sidecar and loopback daemons, the desktop app, and image archive upload: removed by
  the owner decision, #2492 and #2491; do not re-add.
- Secret settings (GitHub and Jira tokens, environment): already delivered by #2061, #2126 and #2175.
- Editing a daemon's settings while it runs; edits apply on the next start.
- Clusters other than the one the orchestrator is installed in, and several sessions namespaces.
- Autoscaling, scheduling or quota management of daemons.
