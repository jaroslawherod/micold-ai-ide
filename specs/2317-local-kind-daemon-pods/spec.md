# Feature Specification: Local kind stack runs 2 daemons with bounded resources (interim step)

**Feature Branch**: `feat/2317_local-kind-stack-run-2-daemons-each-in-its-own-pod`

**Created**: 2026-12-09

**Status**: Closed 2026-12-13 — shipped in PRs #2320, #2356, #2362, #2489, #2495

**Input**: Issue #2317: "Local kind stack: run 2 daemons, each in its own pod separate from the
orchestrator." Scope narrowed by the issue's owner (latest issue comment) to an interim step:
separate daemon pods are not possible yet, because the chart has no enrollment support and the
daemons dial the orchestrator over a local socket on a volume the orchestrator pod shares. This
feature keeps the daemons as containers of the orchestrator pod, runs 2 of them by default
(`MICOLD_LOCAL_DAEMONS`, chart `daemons.count`), and bounds each daemon container's CPU and memory
(a limit of 4 CPUs and 8 GiB per daemon container, chart `daemons.resources`). Separate daemon pods
come later from the orchestrator itself (#1957), not the chart: see *Follow-up / Out of Scope*.

## Clarifications

### Session 2026-12-09

- Round 1: coverage scan found no critical ambiguities; no questions asked, no spec change.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Two daemons by default (Priority: P1)

A developer runs `mise run local-stack`. The stack comes up with two daemons, each a separate
container in the orchestrator pod with its own data, and both show as online in the web client.

**Why this priority**: The issue's core ask: the local stack exercises more than one daemon, so
multi-daemon views and placement can be tried locally.

**Independent Test**: Run the local stack with default settings; check that the orchestrator pod has
two daemon containers and that the web client lists two online daemons.

**Acceptance Scenarios**:

1. **Given** no local stack is running, **When** the developer runs `mise run local-stack` with
   default settings, **Then** the orchestrator pod runs two daemon containers, `daemon-0` and
   `daemon-1`.
2. **Given** the stack is up, **When** the developer opens the web client, **Then** two daemons,
   `local-0` and `local-1`, are listed as online.
3. **Given** the stack is up, **When** the developer looks at the host data directory and the
   rendered pod, **Then** each daemon has its own directory, `daemon-0/` and `daemon-1/`, and each
   daemon container mounts only its own `daemon-<i>` directory, with its home and data paths inside
   it.
4. **Given** the stack ran before with one daemon, **When** the developer runs `mise run local-stack`
   again, **Then** `local-0` comes back online with its earlier data and Claude sign-in, and
   `local-1` starts with a fresh data directory of its own.

---

### User Story 2 - Choose how many daemons run (Priority: P2)

A developer who wants more or fewer daemons sets `MICOLD_LOCAL_DAEMONS` before running the stack,
and gets that many daemon containers.

**Why this priority**: Two is a good default; other counts help testing. It builds on Story 1.

**Independent Test**: Run the stack with `MICOLD_LOCAL_DAEMONS=3`; three daemon containers run and
three daemons are online.

**Acceptance Scenarios**:

1. **Given** `MICOLD_LOCAL_DAEMONS=3`, **When** the stack starts, **Then** three daemon containers
   run and three daemons are online.
2. **Given** `MICOLD_LOCAL_DAEMONS=1`, **When** the stack starts, **Then** one daemon container runs
   and one daemon is online.
3. **Given** `MICOLD_LOCAL_DAEMONS` is not a whole number from 1 to 8, **When** the stack starts,
   **Then** it stops before changing the cluster and says what values are accepted.

---

### User Story 3 - Each daemon has bounded resources (Priority: P1)

A developer runs the local stack on a laptop. Each daemon container asks for a modest share of the
machine and can never use more than 4 CPUs and 8 GiB of memory, so one busy daemon (a large build, a
runaway session) cannot starve the orchestrator, the other daemons or the developer's desktop.

**Why this priority**: With several daemons on one machine, unbounded containers compete for the
same CPUs and memory. Required by the issue's owner for this feature.

**Independent Test**: Render the chart and read each daemon container's resource requests and
limits.

**Acceptance Scenarios**:

1. **Given** the chart's default values and any daemon count, **When** the chart is rendered,
   **Then** every daemon container has a CPU limit of `4` and a memory limit of `8Gi`, and a CPU and
   a memory request no larger than those limits.
2. **Given** an operator sets other values in `daemons.resources`, **When** the chart is rendered,
   **Then** every daemon container carries exactly those values.
3. **Given** the stack is running, **When** the developer inspects the orchestrator pod in the
   cluster, **Then** each daemon container shows the same requests and limits as the rendered
   chart.
4. **Given** the default values, **When** the chart is rendered, **Then** the orchestrator container
   and the other non-daemon containers of the pod are unchanged by `daemons.resources`.

---

### User Story 4 - Sign-in hints and doctor cover every daemon (Priority: P2)

Each daemon keeps its own Claude sign-in. When the stack comes up, it prints how to sign in to
Claude in each daemon container. `mise run doctor` checks every daemon (Claude installed, writable
home, signed in, recent warnings and errors) and reports each one by name.

**Why this priority**: With two daemons, a hint for only the first leaves the second unsigned, and
the developer cannot tell which daemon needs attention.

**Independent Test**: Bring the stack up with two daemons, sign in on only one, run doctor: it
reports the signed-in daemon as fine and names the other as not signed in.

**Acceptance Scenarios**:

1. **Given** the stack has started with N daemons, **When** its start-up summary is printed,
   **Then** it shows one sign-in command per daemon container, each naming that container.
2. **Given** one daemon is signed in and another is not, **When** the developer runs
   `mise run doctor`, **Then** it reports each daemon separately and names the one that needs
   signing in.
3. **Given** a daemon was signed in to Claude, **When** the pod restarts or the stack is started
   again, **Then** that daemon is still signed in.

---

### User Story 5 - Existing chart users and suites keep working (Priority: P2)

The other users of the chart, the e2e suites, keep working, including the `tokens` suite with its
three daemon containers.

**Why this priority**: The change must not break suites that pass today.

**Independent Test**: Run `scripts/tests/chart-local.test.sh`, `scripts/tests/local-stack-kind.test.sh`
and the `e2e-kind` suites; all pass.

**Acceptance Scenarios**:

1. **Given** `ci/tokens.yaml`, **When** the chart is rendered, **Then** it has three daemon
   containers, as before, each with the default daemon resources.
2. **Given** the change is in place, **When** the existing chart, local-stack and e2e suites run,
   **Then** they pass.

---

### Edge Cases

- A stack data directory from before this change holds only `daemon-0/`: `daemon-0` keeps using it
  (sign-in and catalog carry over) and `daemon-1/` is created for the new daemon.
- The count is lowered (from 3 to 2): the third container is removed, its `daemon-2/` data stays on
  disk, and the third daemon shows as offline in the web client; nothing is deleted.
- The node has fewer free resources than the daemons' combined requests: the pod stays pending and
  the stack's wait for the release fails, as it does today for an unschedulable pod.
- A daemon container reaches its memory limit: the cluster restarts that container and the daemon
  comes back online; the other daemons and the orchestrator keep running.
- `MICOLD_LOCAL_DAEMONS` is empty: treated as unset, so the default of 2 applies.
- Both daemons start at the same time: both link to the orchestrator and come online; neither is
  refused because the other already holds its local endpoint (each daemon container has its own
  temporary directory).
- Sessions run at the same time on `local-0` and `local-1` (Principle II): each streams its own
  output in the web client, and neither session's worktree or output appears on the other daemon.
- One daemon fails to start or keeps crashing: the other daemon stays online, and doctor names the
  failing daemon.
- Browser differences (Principle VI) do not apply: the only web-client effect is one more row in the
  daemon list, which the web client already shows for any number of daemons.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The local kind stack MUST run 2 daemons by default.
- **FR-002**: The number of daemons MUST be configurable through `MICOLD_LOCAL_DAEMONS`, which sets
  the chart's `daemons.count`. It MUST be a whole number from 1 to 8, written without sign or leading zero (8 is the chart's existing
  `daemons.count` maximum); any other non-empty value MUST stop the stack before it changes the
  cluster, with a message naming the accepted values.
- **FR-003**: The daemons MUST stay containers of the orchestrator pod, one container `daemon-<i>`
  per daemon, linked to the orchestrator as today.
- **FR-004**: Each daemon MUST have its own data directory, `daemon-<i>` under the stack's host data
  directory, holding its catalog, clones and Claude sign-in; the stack MUST create it when it is
  missing, and no two daemons share one.
- **FR-005**: Each daemon MUST keep a stable name, `local-<i>`, across pod and stack restarts, so
  projects attached to it stay attached.
- **FR-006**: The seeded catalog MUST be prepared for each daemon as it is for daemon 0 today. The
  demo project (tests only, when asked for) stays on daemon 0 alone: its two sessions have fixed
  ids, and session ids are unique across all daemons of an orchestrator.
- **FR-007**: The chart MUST define CPU and memory requests and limits for the daemon containers in
  its values, `daemons.resources`, and MUST render them into every daemon container and no other
  container.
- **FR-008**: The default `daemons.resources` MUST set a CPU limit of `"4"` and a memory limit of
  `8Gi`, a CPU request of `500m` and a memory request of `512Mi`.
- **FR-009**: The chart's values schema MUST accept `daemons.resources` in the shape the cluster
  accepts for container resources.
- **FR-010**: The chart tests MUST assert that every rendered daemon container has a CPU limit of `4`
  and a memory limit of `8Gi` (and the default requests of FR-008) by default, for the local stack's values and for `ci/tokens.yaml`'s
  three daemons, and that values given for `daemons.resources` replace the defaults.
- **FR-011**: The stack's start-up summary MUST print, for each daemon, the command that signs in to
  Claude in that daemon's container.
- **FR-012**: `mise run doctor` MUST run its per-daemon checks (Claude installed, writable home,
  signed in, recent warnings and errors) in every daemon container and report each by name.
- **FR-013**: The existing suites MUST keep passing: `scripts/tests/chart-local.test.sh`,
  `scripts/tests/local-stack-kind.test.sh`, the `tokens` suite's three daemons (`ci/tokens.yaml`),
  `mise run doctor` and `e2e-kind`.
- **FR-014**: The docs MUST describe the daemon count setting and its default, the resource defaults
  and how to change them, and per-daemon sign-in: `docs/development/kube-e2e.md`, the chart README
  and the user guide.

### Key Entities

- **Daemon container**: one daemon in the orchestrator pod: its index `i`, its container name
  `daemon-<i>`, its daemon name `local-<i>`, its data directory `daemon-<i>`, its resource requests
  and limits.
- **Daemon resources**: the chart value holding the CPU and memory requests and limits applied to
  every daemon container.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: With default settings, one `mise run local-stack` brings up two daemons, and both are
  shown online in the web client, with no manual step beyond the command (and each daemon's one-time
  Claude sign-in for sessions).
- **SC-002**: With `MICOLD_LOCAL_DAEMONS=N` (N from 1 to 3 tried), exactly N daemon containers run
  and N daemons are online.
- **SC-003**: Every daemon container, rendered or running, has a CPU limit of 4 CPUs and a memory
  limit of 8 GiB by default (#2420); the chart tests check both.
- **SC-004**: The start-up summary shows one sign-in command per daemon, and doctor reports every
  daemon by name, flagging each one that is not signed in.
- **SC-005**: After a pod restart or a stack restart, every daemon is online again with its earlier
  name, projects and Claude sign-in.
- **SC-006**: All suites named in FR-013 pass.

## Assumptions

- The default requests (500m CPU, 512Mi memory per daemon container, FR-008) are enough to start on
  a laptop while leaving room for several daemons.
- `daemons.resources` defaults live in the chart's values, so every chart user (local stack and e2e
  suites) gets the bounded daemons; a values file may override them.
- The orchestrator container's own resources are not part of this change.
- The local stack runs on a single kind node with enough free capacity for the default requests of
  2 daemons; limits may add up to more than the node has, as limits are a ceiling, not a reservation.

## Follow-up / Out of Scope

- Running each daemon in its own pod, separate from the orchestrator pod. Daemon pods will be
  created by the orchestrator acting as an operator, not by the chart: the Provisioner (#1957) with
  its resource settings (#2142), part of #1740. When #1957 lands, the orchestrator creates the 2
  daemon pods with the same limits (4 CPUs, 8 GiB), and the daemon sidecars and `daemons.count` are
  removed from the chart.
- The chart gets no daemon StatefulSets or Deployments, no enrollment Service, no `--enroll-listen`
  exposure and no enrollment tokens. It deploys only the orchestrator (the RBAC the orchestrator
  will need to create pods comes with #1957, not here).
- Any change to enrollment, the orchestrator's link listener, or how a daemon dials the
  orchestrator.
