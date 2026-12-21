# Feature Specification: Agents M1 — control site and customer edge

**Feature Branch**: `feat/2051_agents-m1-control-site-and-customer-edge`
**Issue**: #2051 (milestone 1 of epic #2046; parent spec `specs/2046-paperclip-kagent-vision/spec.md`)
**Created**: 2026-12-11
**Status**: Draft

**Input**: Issue #2051 "Agents M1: Control site and customer edge": a `micold-edge` Helm chart that runs only
MCP servers (Grafana; Kubernetes with a scoped read-only ServiceAccount) and optional runners; the edge
dials out to the control site over mTLS (reusing the daemon link of #1725); an `Edge` CRD on the control
site; edge MCP servers proxied to sessions on the control site; the CLI credential store on a memory-backed
volume so a restart needs a fresh sign-in through Anthropic's own flow, with a guided sign-in in the web
terminal; the daemon sets `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1` and `DISABLE_FEEDBACK_COMMAND=1`; a test
that the token never appears on disk or in an edge pod (SC-002 of #2046).

Covers parent FR-005, FR-006 (except per-Role ServiceAccounts, #2052), FR-017 and the `Edge` part of FR-001; supports parent SC-002.

## Scope

**In**: the `micold-edge` chart; the `Edge` CRD and its status on the control site; the outbound mTLS link from
edge to control site; proxying edge MCP servers to control-site sessions; memory-backed credential volume on
the control site; guided sign-in in the web terminal; the two daemon environment defaults; the SC-002 test.

**Out of scope** (other milestones or epics): per-Role ServiceAccounts (need the Role CRD, #2052); `Role`, `ModelConfig`, `MCPServer` and `Agent` CRDs, the
controller's agent reconcile and admission webhook (#2052); daemon adapter, plugin and agent tree (#2053);
supervised review and tree UI (#2054); production HA, multi-tenancy inside one install, team access, more
MCP servers than Grafana and Kubernetes, air-gapped customers.

## Clarifications

### Session 2026-12-11

- Q: Edge certificate source and `Edge` CR creation? → A: built-in CA and enrollment tokens of #1729; operator creates the `Edge` CR first, token bound to it; unmatched certificate refused; no self-registration. _(agent-resolved: specs/2051-agents-m1-control-site-and-customer-edge/spec.md#Functional Requirements, FR-002 reuses the daemon link; specs/1729-enrollment-ca/spec.md#Decisions)_
- Q: How are edge MCP servers addressed before #2052? → A: fixed `edge/<name>/<server>` naming served by the daemon. _(agent-resolved: specs/2051-agents-m1-control-site-and-customer-edge/spec.md#Key Entities, "addressed by edge name and server name")_
- Q: Which sign-in flow does the web terminal drive? → A: interactive `claude` login only, no `setup-token`. _(agent-resolved: specs/2051-agents-m1-control-site-and-customer-edge/spec.md#Edge Cases, token-absence set and FR-007)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Install an edge in a customer cluster and see it online (Priority: P1)

jaro installs `micold-edge` in a customer's cluster with an enrollment secret. The edge dials out to the control
site; an `Edge` resource for it exists on the control site (who creates it: see FR-012) and jaro sees it `online` with a last-seen time.

**Why this priority**: nothing else in the epic works without an edge reachable from the control site.

**Independent Test**: on kind, install the control site and one edge chart; the `Edge` status becomes online
without any inbound port opened on the edge cluster.

**Acceptance Scenarios**:
1. **Given** a control site and a valid enrollment, **When** `helm install micold-edge` runs, **Then** the edge connects outbound over mTLS and the `Edge` status shows online with a last-seen time.
2. **Given** an edge without a valid client certificate, **When** it dials, **Then** the control site refuses the connection and the `Edge` stays offline with a reason.
3. **Given** the chart, **When** its rendered manifests are inspected, **Then** they contain only MCP server workloads, optional runners, the tunnel client and their RBAC, and no Service or Ingress reachable from outside the cluster.

---

### User Story 2 - A control-site session uses an edge MCP server (Priority: P1)

A session on the control site calls a tool of the edge's Kubernetes or Grafana MCP server. The call goes through
the edge link and returns the result; the Kubernetes server can only read.

**Why this priority**: it is the reason the edge exists.

**Independent Test**: on kind, a session lists pods through the edge's Kubernetes MCP server; an attempted write
through it is denied by RBAC.

**Acceptance Scenarios**:
1. **Given** an online edge, **When** a session calls an edge MCP tool, **Then** the call is proxied over the link and the response reaches the session.
2. **Given** the Kubernetes MCP server, **When** a tool tries to create, update or delete, **Then** the Kubernetes API denies it because the ServiceAccount is read-only and scoped to the namespaces the chart's values allow.
3. **Given** the edge link drops, **When** a session calls an edge tool, **Then** the call fails with a clear "edge offline" error and the `Edge` shows offline; after the link returns, calls work again without a session restart.

---

### User Story 3 - Sign in to Claude on the control site, token in memory only (Priority: P1)

After the control site starts or restarts, jaro opens the web terminal, is guided through Anthropic's own sign-in
flow, and the CLI works. The credential store lives on a memory-backed volume, so a pod restart requires signing
in again.

**Why this priority**: FR-005 and SC-002: the token must never be on disk or relayed by Micold.

**Independent Test**: the SC-002 test: complete a sign-in with a recognisable fake token, then search the token-absence set for it.

**Acceptance Scenarios**:
1. **Given** no credentials, **When** the user opens the web terminal, **Then** it shows a guided sign-in that launches Anthropic's own flow in the terminal; Micold does not read, copy or relay the token.
2. **Given** a signed-in control site, **When** the pod restarts, **Then** the credential store is empty and the web terminal asks for a fresh sign-in.
3. **Given** a completed sign-in, **When** the token-absence set is searched, **Then** the token appears only in the memory-backed volume on the control site.

---

### User Story 4 - Daemon CLI traffic defaults (Priority: P2)

Every CLI process the daemon starts has `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1` and
`DISABLE_FEEDBACK_COMMAND=1` unless the operator explicitly overrides them.

**Why this priority**: small and independent; reduces data leaving the customer-adjacent setup.

**Independent Test**: start a session with a fake CLI that prints its environment; both variables are set.

**Acceptance Scenarios**:
1. **Given** default configuration, **When** the daemon starts a CLI session, **Then** both variables are `1` in its environment.
2. **Given** an operator override of either variable in daemon configuration, **When** a session starts, **Then** the override wins.

### Edge Cases

- Edge restarts or its certificate expires: it re-dials with backoff (#1725 FR-006); an expired certificate shows as offline with reason "certificate expired".
- Two edges register under the same name: the second is refused; no session is routed to the wrong customer.
- Control site restarts while an edge is connected: edges reconnect on their own; in-flight MCP calls fail cleanly.
- Control-site pod restarts mid sign-in: the partial credential is gone; the terminal restarts the guided flow.
- Concurrent sessions (Principle II) calling the same edge MCP server: calls are multiplexed without mixing responses.
- Empty enrollment secret or missing values: `helm install` fails with a clear message, not a partial release.
- Browser differences (Principle VI): the guided sign-in works in the supported browsers' web terminal, including paste of the sign-in code.
- Kubernetes MCP ServiceAccount asked to be cluster-wide: the chart refuses unless explicitly enabled and still read-only.

## Requirements *(mandatory)*

**Token-absence set** (used by FR-010, SC-002 and US3): persistent volumes, image layers, edge pod filesystems and environments, process environments other than the CLI's, logs, Postgres and orchestrator data, and terminal scrollback stored by Micold. The token may exist only in the memory-backed credential volume (and the CLI process) on the control site.

### Functional Requirements

- **FR-001**: A `micold-edge` Helm chart MUST deploy only MCP servers (Grafana, Kubernetes), optional runners and the tunnel client, and MUST NOT expose any endpoint reachable from outside the edge cluster.
- **FR-002**: The edge MUST dial out to the control site over mutual TLS, reusing the daemon link of #1725 and its reconnect behaviour; a client without a valid certificate MUST be refused.
- **FR-003**: The Kubernetes MCP server MUST run under a ServiceAccount whose RBAC is read-only and limited to configured namespaces; wider scope MUST require an explicit chart value and remain read-only.
- **FR-004**: MCP servers MUST default to read-only; any write capability MUST be an explicit opt-in in chart values.
- **FR-005**: An `Edge` CRD (`micold.dev/v1`) MUST exist on the control site holding desired state (customer name, certificate reference); status (online, last seen, reason) MUST be written only by the controller.
- **FR-006**: Edge MCP servers MUST be proxied over the link to sessions on the control site; a dropped link MUST yield a clear offline error and recover without restarting sessions.
- **FR-007**: The CLI credential store MUST be on a memory-backed volume on the control site; a restart MUST require fresh sign-in; Micold MUST NOT read, copy or relay the token.
- **FR-008**: The web terminal MUST guide the user through Anthropic's own sign-in flow when no credential exists, without Micold handling the token.
- **FR-009**: The daemon MUST set `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1` and `DISABLE_FEEDBACK_COMMAND=1` for CLI processes by default; an explicit operator setting MUST override.
- **FR-010**: An automated test MUST verify the token is absent from the whole token-absence set (parent SC-002).
- **FR-011**: User-visible strings added to the web client MUST be internationalised.
- **FR-012**: Edge enrollment MUST use the built-in CA and one-time enrollment tokens of #1729: the edge chart takes an enrollment token (and the CA pin), generates its own key and enrolls like a daemon. The operator creates the `Edge` CR first; the token is bound to that `Edge`, and a certificate matching no `Edge` is refused. An `Edge` name already bound to an enrolled edge MUST refuse a second enrollment (no self-registration, no operator-supplied certificate Secret in M1).

### Key Entities

- **Edge** (CR): customer name, client certificate reference; status online, last seen, reason.
- **Edge link**: the outbound mTLS connection from an edge to the control site, carrying MCP traffic.
- **Edge MCP server**: a Grafana or Kubernetes MCP server in the edge, addressed by edge name and server name.
- **Credential volume**: memory-backed volume holding the CLI's credential store on the control site.

## Success Criteria *(mandatory)*

- **SC-001**: On kind, installing the edge chart makes its `Edge` online within 60 seconds with no inbound port open on the edge cluster.
- **SC-002**: The Claude token appears nowhere in the token-absence set (test passes; parent SC-002).
- **SC-003**: A session's read call through an edge MCP server succeeds, and a write attempt through the Kubernetes server is denied, both in the kind e2e.
- **SC-004**: After a control-site restart the first CLI use requires sign-in, and after sign-in the CLI works, in 100% of test runs.
- **SC-005**: After an edge link drop and return, edge MCP calls work again within the #1725 reconnect window without restarting a session.

## Assumptions

- The control site chart (#1740) and the daemon link (#1725, #1730) exist and are reused; the edge is a daemon-link client with MCP servers behind it.
- The control site is a Kubernetes cluster only the user can access; customers allow outbound traffic from the edge.
- Edge MCP servers appear in a session's MCP config under a fixed `edge/<name>/<server>` naming served by the daemon; the `MCPServer` CRD of #2052 later supplies the same names, so M1 needs no static config.
- The web terminal drives only the interactive `claude` login (browser URL plus pasted code); `claude setup-token` is not offered, because it prints a long-lived token that would reach terminal scrollback.
- Dependency versions (MCP server images, Helm/Kubernetes API) are checked at planning time before pinning.
