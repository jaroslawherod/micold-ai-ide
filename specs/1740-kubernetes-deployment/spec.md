# Feature Specification: Kubernetes deployment of the orchestrator

**Feature Branch**: `feat/1740_triage-kubernetes-deployment`
**Created**: 2026-12-08
**Status**: In progress — M1–M6 shipped in PRs #2323, #2334, #2361, #2498, #2504, #2508; T042, T048 (wait on #1742) and T054 (needs a container runtime) open on #1740
**Input**: Issue #1740 (part of #1722, milestone M5): orchestrator and web images released and signed, the chart's remaining templates (Services, Gateway API, Ingress, TLSRoute, Certificate, NetworkPolicies, ServiceMonitor, CloudNativePG), secrets as files, an in-cluster daemon example, a compose example and the operator docs. Covers FR-027R, FR-038, FR-039 of `specs/1722-rn-client-k8s/spec.md`.

## Background

The chart `deploy/helm/micold` already has the orchestrator Deployment (one replica, `Recreate`, hardened pod security), the ops Service with `/healthz` and `/readyz` probes, the `orchestrator-config` ConfigMap, `state.mode` file or postgres, an optional chart-owned Postgres, the web Deployment and Service, `values.schema.json`, and a kind e2e job. This feature adds what is missing to run it for real: signed images, network exposure, network policy, secrets as files, and docs. The chart already has `orchestrator.auth.secret` (a Secret mounted at `/etc/micold/auth`), `orchestrator.auth.bootstrapCodeFile` (empty: the orchestrator generates a code and logs it once), `orchestrator.api.enabled`/`bindAll` (the API is off by default; `bindAll` needs a sign-in provider) and `postgres.password`. This feature extends them rather than replacing them. Contract for existing values: `specs/1981-kube-e2e/contracts/chart-values.md`.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Install from released, signed images (Priority: P1)

An operator installs the chart and pulls `ghcr.io/jaroslawherod/micold-orchestrator` and `micold-web` at the release's version, for amd64 and arm64, and can verify their signatures.

**Why this priority**: Without published images the chart cannot be installed outside CI.

**Independent Test**: Cut a release (or run the release workflow's image jobs on a test tag); pull both images on both architectures, run `cosign verify`, and check the chart's `appVersion` equals the release version.

**Acceptance Scenarios**:

1. **Given** a published release, **When** the operator pulls the orchestrator image on amd64 and on arm64, **Then** both resolve from one multi-arch reference and start as non-root with a read-only root filesystem.
2. **Given** a published image, **When** the operator runs `cosign verify` with the repository's workflow identity, **Then** it succeeds for the orchestrator and the web image.
3. **Given** a release, **When** the chart is packaged, **Then** `appVersion` equals the release version, so an empty `image.tag` pulls an image that exists.
4. **Given** the web or orchestrator image fails to build or sign, **When** the release runs, **Then** the draft release is not published.

---

### User Story 2 - Reach the API, the web UI and the daemon links (Priority: P1)

An operator sets a host name and gets the web UI and API through a Gateway API `HTTPRoute`, or a classic Ingress, and gives daemons outside the cluster a LoadBalancer address (or a TLS passthrough route) for links.

**Why this priority**: Without exposure only `kubectl port-forward` works.

**Independent Test**: `helm template` with each exposure mode and validate with kubeconform; on kind with Envoy Gateway, request the web UI and `/api/ws` through the gateway and dial the link port through the LoadBalancer Service.

**Acceptance Scenarios**:

1. **Given** `gateway.enabled` and a host, **When** the chart renders, **Then** an `HTTPRoute` sends the host's web paths to the web Service and the API paths to the orchestrator API Service, and the ops port is in no route.
2. **Given** `ingress.enabled` instead, **When** the chart renders, **Then** an equivalent classic `Ingress` exists, and not both unless both are asked for.
3. **Given** `link.enabled`, **When** the chart renders, **Then** a Service of type `LoadBalancer` (the default type) exposes the link port 8443 (type, annotations and `loadBalancerClass` are values), and nothing is rendered for it under the defaults; a separate Service exposes API port 8080 only when `orchestrator.api.enabled`, `bindAll` and an auth provider are set.
4. **Given** `link.tlsRoute.enabled`, **When** the chart renders, **Then** a `TLSRoute` passes the link's TLS through to the link Service instead of using the LoadBalancer.
5. **Given** `certManager.enabled` and an issuer reference, **When** the chart renders, **Then** a `Certificate` for the host is created and the gateway or ingress references its Secret.

---

### User Story 3 - Secrets as files, never in values (Priority: P1)

An operator keeps OAuth client secrets, the signing key set and the CA key in pre-created Secrets that the chart mounts as files, and the bootstrap code comes from a pre-created Secret or is generated.

**Why this priority**: Acceptance requires that no secret appears in `helm get values`, environment or logs.

**Independent Test**: Install with secrets referenced only by name; run `helm get values`, `kubectl exec ... env`, and grep the pod logs for the secret values.

**Acceptance Scenarios**:

1. **Given** Secret names for OAuth, signing keys and CA key, **When** installed, **Then** each is mounted read-only as files at a documented path and the orchestrator config points at the files.
2. **Given** no bootstrap Secret, **When** installed, **Then** the orchestrator generates the code itself (the existing `bootstrapCodeFile` behaviour, written to a file in its data volume, never rendered by Helm) and prints it only in its one-time bootstrap notice; given a pre-created Secret, the code is read from its file.
3. **Given** a secret value is changed in its Secret, **When** the operator rolls out, **Then** the pod picks the new file; a ConfigMap change restarts the pod through a checksum annotation.
4. **Given** a secret is passed as a plain value, **When** the chart renders, **Then** `values.schema.json` rejects it where a Secret reference exists.

---

### User Story 4 - Network policy and a production database (Priority: P2)

Egress and ingress of the orchestrator are restricted, and the database may be a CloudNativePG cluster.

**Why this priority**: Hardening and a supported production database path; the chart already runs without them.

**Independent Test**: Render with `networkPolicy.enabled`; on kind with a policy-enforcing CNI, confirm the pod reaches the database, DNS and an external 443 address and nothing else.

**Acceptance Scenarios**:

1. **Given** `networkPolicy.enabled`, **When** installed, **Then** the orchestrator can reach the database, DNS and port 443 outside the cluster's pod and service CIDRs, and no other egress.
2. **Given** `networkPolicy.enabled`, **When** a client connects, **Then** only the gateway or ingress namespace reaches API and web, anything reaches the link port, and the ops port is reachable only by the monitoring namespace and kubelet probes.
3. **Given** `cloudnativepg.enabled`, **When** installed, **Then** a `Cluster` is created, its generated app Secret provides the database URL, and `state.mode=postgres` works with no `database.existingSecret`.
4. **Given** `serviceMonitor.enabled`, **When** the CRD is present, **Then** a `ServiceMonitor` scrapes the ops port's `/metrics`; when the CRD is absent and it is enabled, install fails with a clear message.

---

### User Story 5 - Verified end to end on kind (Priority: P1)

CI installs the chart on kind with Envoy Gateway and CloudNativePG, signs in through a fake provider, enrolls a daemon pod and drives a structured session through the gateway; deleting the orchestrator pod loses nothing and clients are back within 30 s.

**Why this priority**: It is the issue's acceptance (SC-010, SC-011).

**Independent Test**: The CI job itself.

**Acceptance Scenarios**:

1. **Given** the kind job, **When** it installs the chart with a host, a CloudNativePG database and two OAuth Secrets, **Then** sign-in through the fake provider succeeds and a daemon pod enrolled with a token from a Secret links through the in-cluster Service (FR-039).
2. **Given** a signed-in client with a structured session open through the gateway, **When** the orchestrator pod is deleted, **Then** no user, invite, enrollment or audit entry is lost and the client and daemon are connected again within 30 s (SC-011), the pod having stopped accepting and told peers to reconnect on SIGTERM (FR-038).
3. **Given** the chart, **When** `helm lint` and kubeconform run over every values file in `ci/`, **Then** both pass.

---

### User Story 6 - Examples and docs (Priority: P3)

An operator finds an in-cluster daemon StatefulSet example, a compose example with Postgres, and docs for install, OAuth app setup, database and CA key backup, and upgrade.

**Why this priority**: Needed for adoption, not for function.

**Independent Test**: Follow the docs on a clean kind cluster and compose host; the examples start and link.

**Acceptance Scenarios**:

1. **Given** the daemon StatefulSet example, **When** applied with an enrollment token Secret, **Then** each replica links through the in-cluster Service.
2. **Given** the compose example, **When** `docker compose up` runs, **Then** orchestrator and Postgres start and `/readyz` is ready.
3. **Given** the docs, **When** an operator follows backup and upgrade, **Then** they can restore the database and CA key, and upgrade with the one-replica `Recreate` behaviour explained.

### Edge Cases

- Neither `gateway.enabled` nor `ingress.enabled`: no route, no error; the API Service, present only when the API is enabled (FR-016), stays cluster-internal.
- Gateway API CRDs absent with `gateway.enabled`: install fails with a clear message, not a partial release.
- LoadBalancer pending (no controller): the install does not wait on it; docs say how to read the address.
- Two pods overlapping during upgrade: replicas is fixed at 1 and `Recreate` prevents overlap.
- Routes or the API Service requested while the API is disabled: rejected by schema (FR-016).
- Pod delete during in-flight writes: SIGTERM drains within the grace period; `terminationGracePeriodSeconds` exceeds the orchestrator's drain time.
- Secret missing at install: the pod stays `ContainerCreating` with the missing Secret named in events, not started with partial config.
- Browser differences: the route must pass WebSocket upgrades for `/api/ws` and set no timeout that cuts idle sockets under 60 s.
- Concurrency: several daemons and clients link at once through the LoadBalancer; policy and Service do not limit connection count.
- arm64 and amd64 nodes mixed in one cluster: the multi-arch manifest resolves per node.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The release workflow MUST build, push and cosign-sign the orchestrator image (distroless, non-root, read-only root) and the web image, both for amd64 and arm64, tagged with the release version, and MUST NOT publish the release when either fails.
- **FR-002**: The chart's `appVersion` MUST equal the release version at each release.
- **FR-003**: The chart MUST render, when `link.enabled`, a Service for link port 8443, of type `LoadBalancer` unless set otherwise, and (under FR-016) a Service for API port 8080, with type, annotations and class settable.
- **FR-004**: The chart MUST render a Gateway API `HTTPRoute` for web and API on a configured host (under FR-016), and a classic `Ingress` as an alternative; neither routes the ops port.
- **FR-005**: The chart MUST optionally render a `TLSRoute` passing the link through, and a cert-manager `Certificate`.
- **FR-006**: The chart MUST optionally render NetworkPolicies allowing egress to the database, DNS and 443 outside cluster CIDRs only, and ingress as in User Story 4.
- **FR-007**: The chart MUST optionally render a `ServiceMonitor` and a CloudNativePG `Cluster` whose generated Secret feeds the database URL.
- **FR-008**: OAuth client secrets, the signing key set MUST be mounted as read-only files from referenced Secrets, and the CA key MUST be mounted read-only from a referenced Secret into an init container that copies it into the 0700 CA directory of the data volume (the orchestrator must rewrite files beside it); the bootstrap code MUST come from a referenced Secret or be generated once and kept.
- **FR-009**: On the production path (`database.existingSecret` or CloudNativePG, secrets by reference), no secret value MUST appear in `helm get values`, rendered manifests, environment variables or logs, apart from the bootstrap code's one-time notice. The chart-owned Postgres and `postgres.password` are CI and demo only and excluded.
- **FR-010**: A change to the ConfigMap MUST restart the orchestrator pod (checksum annotation); this is verified and tested.
- **FR-011**: On SIGTERM the orchestrator MUST stop accepting, tell links and clients to reconnect, finish in-flight writes and exit within the grace period (FR-038); the chart sets a grace period that covers it.
- **FR-012**: A daemon in the cluster MUST link through the in-cluster link Service with an enrollment token from a Secret (FR-039); an example StatefulSet shows it.
- **FR-013**: The repository MUST contain a compose example with Postgres, and docs for install, OAuth app setup, database and CA key backup, and upgrade.
- **FR-014**: `values.schema.json` MUST describe every new value, and `helm lint` and kubeconform MUST pass over every `ci/` values file.
- **FR-015**: A kind CI job with Envoy Gateway and CloudNativePG MUST run the flow of User Story 5.
- **FR-016**: The API Service and the API paths of any route MUST render only when `orchestrator.api.enabled`, `bindAll` and an auth provider are configured; the schema rejects `gateway.enabled` or `ingress.enabled` unless they are (web alone is useless without the API), so no route fronts a listener that does not exist. Given `gateway.enabled` with the API disabled, `helm template` fails with a message naming the missing value.

### Key Entities

- **Release images**: orchestrator and web, multi-arch, signed, one version.
- **Exposure**: API Service, link Service, route (`HTTPRoute`, `Ingress`, `TLSRoute`), `Certificate`.
- **Secret files**: OAuth secrets, signing key set, CA key, bootstrap code.
- **Network policy**: egress and ingress rules per component.

## Success Criteria *(mandatory)*

- **SC-001**: (SC-010 of #1722) On kind with Envoy Gateway and CloudNativePG, install, sign-in through a fake provider, daemon enrollment and a structured session through the gateway pass in CI.
- **SC-002**: (SC-011 of #1722) Deleting the orchestrator pod loses no user, invite, enrollment or audit entry, and clients are connected again within 30 s without manual action, in CI.
- **SC-003**: `helm lint` and kubeconform pass for every values file in `deploy/helm/micold/ci/`.
- **SC-004**: A scan of `helm get values`, container environment and pod logs after the install finds none of the test secrets' values.
- **SC-005**: `cosign verify` succeeds for both images of a release, and both pull on amd64 and arm64.
- **SC-006**: Every new chart template renders nothing, and changes no existing resource, under the default values apart from the ConfigMap checksum annotation (and the link Service and secret-file mounts, which appear only when `link.enabled` or a Secret is referenced); pod behaviour is otherwise unchanged.

## Out of Scope

- More than one orchestrator replica and scale-out (FR-046 keeps it possible).
- The desktop app (retired in #1959) and the web client's features.
- Managing the Gateway, GatewayClass, cert-manager, CloudNativePG or Prometheus operators themselves.
- Publishing the chart as an OCI artifact (a later issue).

## Assumptions

- FR-011's drain on SIGTERM and the `/metrics` endpoint are implemented by open issue #1742 (listed under "Depends on" in #1740). This feature sets the grace period and verifies the behaviour in CI; SC-002 and US5-2 pass only once #1742 has merged.
- FR-027R's "no volume" shape applies to `state.mode=postgres`; `state.mode=file` keeps its PVC.
- The API Service port is 8080 with `targetPort` `orchestrator.api.port` (8730); ops is 9090. The link listener on 8443 is configured in the config file (`[link_listener]`) and terminates TLS itself; the chart adds that table and the enrollment listener wiring (plan).
- The signing key set and CA key already load from files through config paths (`docs/user-guide/orchestrator-ca.md`); the plan confirms.
- Signing uses keyless cosign with the workflow's OIDC identity.
- kind's default CNI does not enforce NetworkPolicy; the e2e job installs one that does (or the policy test is render-only plus a CNI-enabled run), settled in plan.

## Clarifications

### Session 2026-12-08

- Q: API Service port 8080 with `targetPort` 8730, or change `orchestrator.api.port` to 8080? → A: The Service listens on 8080 and its `targetPort` is `orchestrator.api.port`, which keeps its default 8730. The pod flag `--api-addr` already takes any port, so nothing in the orchestrator changes, and changing the value's default would alter existing installs and the local stack (8730 in `mise.toml`, `scripts/local-stack.sh`). The web container's 8080 is another pod, so no clash. _(agent-resolved: crates/micold-daemon/src/orchestrator/config.rs#api_addr; deploy/helm/micold/values.yaml#orchestrator.api)_
- Q: Does the orchestrator serve the link on 8443, and who terminates link TLS? → A: The orchestrator serves the link itself over TLS with client-certificate authentication: `[link_listener]` in the config file needs `listen`, `cert_file`, `key_file` and `client_ca_file`, and `--link-listen` overrides the address (default off). The chart renders no `[link_listener]` today, so it must add one on 8443 and mount the server certificate and key. The link is therefore passed through (LoadBalancer, `TLSRoute` in passthrough mode); no gateway or ingress terminates it, because that would drop the daemon's client certificate. The cert-manager `Certificate` of FR-005 issues the link server certificate and key as files for `cert_file` and `key_file`; the client CA is the orchestrator's CA. The enrollment endpoint is a separate HTTPS listener (`--enroll-listen`, `--public-url`), so the plan decides its port, its Service and how it is reached in-cluster for FR-012. _(agent-resolved: crates/micold-daemon/src/orchestrator/config.rs#LinkListenerSettings)_
- Q: Publish the chart as an OCI artifact to ghcr.io in this release? → A: No; the issue's scope lists images, templates and CI only, so distribution is left to a later issue. _(agent-resolved: issue #1740 body, scope list)_
- Q: Is FR-016 (API Service and routes only with API enabled, `bindAll` and an auth provider) in scope? → A: Yes. It goes beyond the issue text but only restates the orchestrator's own rule (it refuses to start with `bindAll` and no sign-in provider) as a schema rule, so no route fronts a dead or unauthenticated listener. Kept. _(agent-resolved: deploy/helm/micold/values.yaml#orchestrator.api.bindAll)_

