# Feature Specification: The local stack runs the production chart

**Feature Branch**: `claude/project-thread-gmg0fp`

**Created**: 2026-12-17

**Status**: Draft

**Input**: GitHub issue #2657, "the local stack should use production deployment helm chart". Owner
decision (jaro, 2026-12-17): production topology, local access. `mise run local-stack` installs the
chart with the production values: daemons as pods (StatefulSet, PVC per pod, mTLS link, enrollment,
CA Secrets the script generates), CloudNativePG, PVCs whose data survives cluster recreation
through the host data directory. A local overlay changes only images (kind-loaded `:local`,
`pullPolicy: Never`), test fakes and access (port-forward and the one-time `?link=` sign-in instead
of Envoy Gateway and OAuth). And: "then there is no need to have separate test of local stack":
the separate `local-stack-kind` e2e job folds into the production-chart kind e2e, so one check
covers it, and no behaviour that has an e2e today may lose it.

## Background

Today the local stack and the production path are two different deployments of one chart:

| | `scripts/local-stack-kind.sh` (`ci/local.yaml`) | production (`ci/prod.yaml`, `scripts/e2e-kind-prod.sh`) |
|---|---|---|
| Daemons | `daemons.mode=sidecar`: containers of the orchestrator pod on its Unix socket, no link, no enrollment, no CA | `daemons.mode=pod` (the chart default since #2492 M5a): a StatefulSet, a PVC per pod, mTLS link, enrollment |
| Postgres | the chart's built-in single-instance StatefulSet (`postgres.enabled`) | CloudNativePG (`cloudnativepg.enabled`) |
| State on disk | `hostData.path`: `hostPath` subdirectories of the node's `/var/micold-local` | PVCs of the cluster's default StorageClass |
| Secrets | Postgres password only (kept in the data directory) | CA, link certificate, enrollment tokens, OAuth secrets |
| Access | `kubectl port-forward` and a one-time `?link=` sign-in | Envoy Gateway route and OAuth |
| CI check | job `local-stack-kind` (`scripts/local-stack-kind-live.sh`, 35 min) | job `kube-prod-e2e` (`scripts/e2e-kind-prod.sh`, 40 min) |

What a developer runs on a laptop therefore is not what is deployed, and the daemon pod path
(#2456: enrollment, mTLS link, StatefulSet) has a render test and a "release becomes Ready" check
(`MICOLD_E2E_POD_MODE=1`, `count: 0`) but no e2e that shows a daemon pod enrolling, going online and
running a session. The local stack's black-box probes already exercise that behaviour end to end, but
against sidecars.

## What this feature is, and is not

It is: the local kind stack installs the production chart in the production topology, with a small
local overlay, and the two kind e2e checks become one.

It is not: a change to production behaviour (the chart's defaults, the production values, the
client API), a way to run Envoy Gateway or OAuth on a laptop, a change to the process-mode local
stack (`MICOLD_LOCAL_MODE=process`) or to `client-e2e-stack`, or the removal of sidecar mode from
the chart (that is #2492 M5b; this feature only stops the local stack using it).

## Inventory: what the e2e of the local stack and of the production path check today

The merged e2e MUST carry each row. IDs are used by FR-014 and the plan. "Sidecar-specific" marks
what changes form in pod topology (the behaviour is kept; where it is observed moves).

### The `local-stack-kind` job (`.github/workflows/ci.yml`, gated by `run_e2e`, needs `e2e-images`)

Non-cluster suites the job runs first:

- **S1** `scripts/tests/chart-local.test.sh`: renders `ci/local.yaml` (Postgres StatefulSet, Service and
  Secret with a pinned image; the `[database]` URL file; the API on pod loopback with both origins
  allowed; sidecars `daemon-0`, `daemon-1` with seeds, each on its own `hostPath` and `HOME` inside it;
  `SEED_DEMO` on seed-0 only and only with `daemons.demo`; `daemons.resources` on every daemon
  container and on no other; the exact `state.mode` refusal; the web image on 8731).
- **S2** `scripts/tests/local-stack-kind.test.sh`: kind mode with stub `docker`, `kind`, `kubectl`,
  `helm` (mode selection, missing-tool refusal, create or reuse, images built and loaded, chart
  installed, forwards, teardown on TERM, data directory, node mount and reuse check, the single-run
  lock, daemon directories and modes).
- **S3** `scripts/tests/local-stack-probe.test.sh`; **S4** `scripts/tests/dockerfile-web.test.sh`.

The live run, `scripts/local-stack-kind-live.sh`, with `MICOLD_LOCAL_DEMO=1` and
`MICOLD_LOCAL_FAKES=1` and a fresh data directory:

- **L01** `up` on a new cluster reaches the start-up summary (`orchestrator ws://...`); its duration is the
  fresh baseline.
- **L02** probe (`local-stack-probe.sh`): after a one-time-link sign-in, the seeded demo session is
  listed over `/api/ws` and the web root answers 200, within 120 s of helm returning.
- **L03** the daemons `local-0` and `local-1` are both registered in Postgres (`daemons` table) and
  both listed `online` by the client API's `list_daemons` (#2317 FR-001, FR-005).
- **L04** the start-up summary has one sign-in command per daemon (#2317 FR-011). Sidecar-specific
  (the command targets a container).
- **L05** every daemon has limits 4 CPU / 8Gi and requests 500m / 512Mi; the orchestrator has none
  (#2317 SC-003). Sidecar-specific (read from containers of one pod).
- **L06** the session probe (`local-stack-session-probe.sh`, #2115 and the bugs it grew with):
  - in the daemon image: the real `claude` is installed, its `HOME` is writable, `uptime`, `jq` and
    `mise` run, the autopilot preflight reports no missing tool (#2190, #2247);
  - `claude_code` is among the daemon's providers; a project is added by GitHub URL from the fake
    GitHub and cloned; the project's git author reaches sessions (#2255); a worktree is created
    and the real `claude` draws its own screen in it (#2199);
  - a scripted session commits and pushes with the project's token (the fake GitHub's `/__pushes`
    shows the branch, commit and token), leaving the worktree clean and ahead 0; the structured
    session's `gh auth token` and `git credential fill` give the project's token (BUG-2222); an
    agent's `create_worktree` from an issue reads it with that token and the session it starts over
    MCP commits as the project's author and pushes;
  - the daemon restarts and is online again, is stateless afterwards (the session is not resumed;
    the project is added again; a failed start says why) (#2126 M9, FR-023). Sidecar-specific (the
    restart is of a container);
  - the web client's API black box (#2120): `list_sessions`, a refused `read_session` and
    `rename_session` on a terminal session, `list_issues`, `list_branches`, `create_worktree`,
    `create_session` and `rename_session`, `get_settings` and `update_settings`, `list_changes`,
    `file_diff`, the review comments and marks, a refused location, the permission modes (Auto,
    unnamed, Default, Plan, `set_permission_mode`, a terminal refuses one) (#2206, #2225).
- **L07** state survives the pod deletes: a marker row is written to Postgres, the orchestrator pod
  is deleted, the stack is stopped (the cluster must be kept), the Postgres pod is deleted and
  rolled; the marker and at least as many registered daemons are still there; a probe through fresh
  forwards on 18730/18731 and `list_daemons` pass (SC-008, #2071 US5.5).
- **L08** reuse: a rerun says `reusing cluster micold-local`; its `up` takes at most 70 percent of
  L01's (#2071 SC-003); probe, both daemons, the marker and the daemon rows pass; Postgres, `daemon-0`
  and `daemon-1` hold files in the host data directory; the orchestrator's data volume is its
  subdirectory of it. Sidecar-specific in part (volumes).
- **L09** a stopped node (host reboot): the rerun says `is stopped; starting it`; probe, both
  daemons and the marker pass (#2071 US2.2).
- **L10** cluster recreation: the cluster is deleted, the data directory stays, the rerun creates a
  new cluster (no `reusing cluster`); probe, both daemons, the marker and the daemon rows pass
  (#2071 US2, SC-002, FR-008).
- **L11** `down` deletes the kept cluster and keeps the data directory; `reset`, without `sudo`,
  removes the data directory; `reset` with nothing there exits 0 (#2071 US3, FR-006, FR-010, FR-015).
- **L12** `MICOLD_LOCAL_EPHEMERAL=1` with `MICOLD_LOCAL_DAEMONS=3`: probe passes; exactly the
  orchestrator and three daemons run, `daemon-2` has its directory; TERM deletes the cluster
  (#2317 US2-1, SC-002). Sidecar-specific (the container list).
- **L13** on failure the pods, `describe` and all container logs are printed.
- **L14** each phase prints its duration.

### The `kube-prod-e2e` job (`scripts/e2e-kind-prod.sh`, #1740 M5)

- **P1** the chart installs with `ci/prod.yaml` and `capabilityChecks=true` on a kind cluster with
  Gateway API, Envoy Gateway and CloudNativePG, with random OAuth, enrollment, CA and link
  certificate Secrets.
- **P2** the HTTPRoute reaches the API through the Gateway's NodePort: `GET /auth/providers` is 200.
- **P3** the gateway suite (`crates/micold-e2e/tests/gateway`, #1740 T042): it does not exist yet; the
  script prints a skip line.
- **P4** the secret scan (SC-004, FR-009): no random Secret value appears in `helm get values`, the
  orchestrator process environment, the pod spec or the pod logs.
- **P5** the config checksum rollout (FR-010): a changed ConfigMap changes the checksum annotation
  and replaces the pod.
- **P6** Secret rotation (US3-3): a changed OAuth Secret and a rollout, and the new pod reads the new
  file; the secret scan runs again.
- **P7** failure logs are uploaded as an artifact.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - The laptop runs what production runs (Priority: P1)

A developer runs `mise run local-stack` and gets the topology an operator gets from the chart: the
orchestrator pod, one daemon pod per daemon (each enrolled over mTLS, each with its own volume), a
CloudNativePG database, and the generated CA and link Secrets. The only differences are the
images, the test fakes and how the developer reaches it.

**Why this priority**: it is the owner's decision and the reason for everything else; a local stack
that is not the deployment hides deployment bugs (the daemon pod path has no e2e today).

**Independent Test**: render the chart with the production values and with production plus local
overlay; the manifests differ only in images and pull policy, fakes (when asked for) and access. Then
`mise run local-stack` on a kind cluster and list its pods.

**Acceptance Scenarios**:

1. **Given** the production values file and the local overlay, **When** both render, **Then** every
   differing field belongs to images, test fakes or access (FR-002), and a field outside them fails a
   chart test.
2. **Given** a fresh data directory and no cluster, **When** `mise run local-stack` runs, **Then**
   the orchestrator pod, `MICOLD_LOCAL_DAEMONS` (default 2) daemon pods `micold-daemon-<i>` named
   `local-<i>`, the CloudNativePG database and the web client are Ready with no manual step, and every
   daemon is enrolled, online and listed by `list_daemons`.
3. **Given** the running stack, **When** the developer opens the printed `?link=` URL, **Then**
   the web client signs in once and shows the daemons online; no Gateway, route or OAuth provider
   exists in the cluster.
4. **Given** the running stack, **When** its Secrets and the Helm values are searched, **Then** the
   generated CA key, link key and enrollment tokens appear only in Secrets (the secret scan of P4).

---

### User Story 2 - State survives, including the daemons' identity (Priority: P1)

Everything the stack keeps (the database, each daemon's volume, the orchestrator's volume, and the
CA, link certificate and Postgres credentials the script generates) is in the host data directory,
so a stop and rerun, a stopped node, and a deleted cluster all bring back the same projects,
worktrees, sessions and the same enrolled daemons without enrolling again.

**Why this priority**: it is #2071's promise, and with a CA now in play a lost CA would orphan every
daemon's certificate and the orchestrator's enrollment records.

**Independent Test**: the L07 to L11 sequence of the inventory against pod topology.

**Acceptance Scenarios**:

1. **Given** a running stack with a marker row and registered daemons, **When** the orchestrator
   pod and a Postgres pod are deleted, **Then** the pods come back, the marker and daemons are
   still there, and a probe through fresh forwards passes.
2. **Given** a stopped stack, **When** it is started again, **Then** it reuses the cluster, runs the
   newly built images, and the daemons are online under the same names without a new enrollment.
3. **Given** the cluster deleted and the data directory kept, **When** the stack runs again, **Then**
   a new cluster is created, the old projects, sessions and daemon identities (`local-<i>`) are shown
   again, and no daemon needs a new enrollment token.
4. **Given** `local-stack-down`, **Then** the cluster is gone and every file of the data directory
   stays; **Given** `local-stack-reset`, **Then** the data directory is gone with no `sudo`; reset
   with nothing there exits 0.

---

### User Story 3 - One kind e2e, nothing lost (Priority: P1)

A maintainer finds one kind e2e job for the production chart. It runs every check the two jobs ran
(the inventory), against the chart as production and the local stack both install it; the
`local-stack-kind` job and its live script no longer exist.

**Why this priority**: the owner's second instruction, and the project rule that every milestone
ships an e2e that would catch its regression.

**Independent Test**: list the merged job's checks against the inventory; break one behaviour per
group on purpose and see the e2e fail.

**Acceptance Scenarios**:

1. **Given** the CI workflow, **When** it is read, **Then** there is no `local-stack-kind` job, and
   `ci-complete`, its `needs` and the guard test that compares the job list agree.
2. **Given** the inventory, **When** the merged e2e runs, **Then** every row (S1 to S4, L01 to L14, P1
   to P7) is a named check that passes or, for the sidecar-specific rows, its pod-topology
   equivalent; a row without a check fails a test (FR-014).
3. **Given** a seeded breakage (a daemon pod's volume not persisted, a CA regenerated on rerun, the
   data directory not mounted), **When** the merged e2e runs, **Then** it fails at a named check.
4. **Given** a daemon pod, **When** the merged e2e runs, **Then** it shows that pod enrolled, online
   and running a session, which no e2e shows today (FR-015).

---

### User Story 4 - Local ergonomics stay the same (Priority: P2)

The commands and settings a developer already uses keep working: `MICOLD_LOCAL_DAEMONS`,
`MICOLD_LOCAL_DATA_DIR`, the ports, `MICOLD_LOCAL_EPHEMERAL`, `local-stack-link`, `local-stack-down`,
`local-stack-reset`, `doctor`, the start-up summary with its sign-in command per daemon.

**Why this priority**: the topology changes under the developer; the interface must not.

**Independent Test**: the existing script tests (S2, S3 and the doctor and session-probe suites) pass
against pod topology; a developer follows `docs/user-guide/web-client.md` unchanged except where
the topology shows.

**Acceptance Scenarios**:

1. **Given** the running stack, **When** `mise run doctor` runs, **Then** it checks each daemon pod
   (Claude installed, writable `HOME`, signed in, recent errors) and the orchestrator, and reports
   the same problems as before.
2. **Given** `MICOLD_LOCAL_DAEMONS=3`, **When** the stack runs, **Then** three daemon pods run,
   `daemon-2`'s data is under `<data dir>/daemon-2`, a count up to 8 is accepted, and 0 and 9 are refused
   with exit 2 before anything changes.
3. **Given** the start-up summary, **When** it prints, **Then** it has one `claude auth login`
   command per daemon that works against that daemon's pod.

---

### User Story 5 - An existing local stack is not silently broken (Priority: P3)

A developer whose kept cluster and data directory come from the sidecar stack runs the new
`mise run local-stack`.

**Why this priority**: the layout of the data directory and the database change; a silent start
on the old data would lose or corrupt state.

**Independent Test**: start the new script against a cluster and data directory made by the old one.

**Acceptance Scenarios**:

1. **Given** a kept cluster with the old release (sidecars) or a data directory with the old layout,
   **When** the new script runs, **Then** it stops before changing anything and names what to run
   (see Clarifications Q3 for what happens to the old data).
2. **Given** that refusal, **Then** no file of the data directory has been changed or removed.

### Edge Cases

- **Empty and first run**: no data directory, no CA, no cluster: all are created; no token exists
  until the orchestrator can mint one; the stack still comes up in one command (FR-004).
- **Order of start-up**: daemon pods need an enrollment token that only a running orchestrator can
  mint, and the Helm release waits for them. The stack MUST NOT deadlock or need a second command
  (FR-004).
- **Daemons already enrolled**: after a cluster recreation the daemons' volumes hold certificates
  from the persisted CA; their pods start without a token being spent. A token Secret the pods still
  mount MUST exist (FR-004).
- **Concurrency (Principle II)**: two `mise run local-stack` on one host: the second exits 1 and
  changes nothing (the flock stays). Several browser tabs and sessions share one orchestrator; a
  daemon pod deleted while sessions run leaves the others and the orchestrator running (production
  behaviour of #2456) and the pod returns under its name.
- **Failure**: the CloudNativePG manifest cannot be fetched (no network on a first run), a pod does
  not become Ready, an enrollment fails: the script prints which, with pod status, events and last
  logs, before it tears down anything (as `helm` failure does today), and exits non-zero. A rerun
  after the failure continues from the kept state.
- **Stopped node (host reboot)**: pods come back by themselves; the daemons keep their certificates
  and rejoin without a token.
- **Rerun with new images**: the same tags are loaded again, so the orchestrator Deployment and the
  daemon StatefulSet are restarted for the new images to run (as `rollout restart deployment` does
  today).
- **Browsers (Principle VI)**: the web client, its image and the sign-in URL are unchanged; the
  differences are behind the API. No browser-specific behaviour changes.
- **Disk and permissions**: the pods' UIDs (70 or the CNPG postgres UID, 65532, the daemon's) must
  write to the host directories; `reset` removes foreign-UID files without `sudo` as today.
- **Secrets on disk**: the CA key, link key, tokens and Postgres credentials in the data directory are
  mode 0600 in a 0700 directory, never printed, never in `helm get values`.
- **Old cluster of another layout**: see US5.

## Requirements *(mandatory)*

### Functional Requirements

**Topology**

- **FR-001**: `mise run local-stack` (kind mode) MUST install `deploy/helm/micold` with the
  production values file that the production-path e2e installs, plus one local overlay, and no other
  values source. There MUST be one production values file for both (no copy that can drift).
- **FR-002**: The manifests rendered from the production values and from production plus overlay MUST
  differ only in (a) images and pull policy, (b) test fakes, present only with `MICOLD_LOCAL_FAKES=1`
  or `MICOLD_LOCAL_DEMO=1`, and (c) access: no Gateway route, no OAuth provider configuration, the
  API and web client reached by port-forward and a one-time link. A chart test MUST render both and
  fail on any other difference (daemon mode, state mode, resources, probes, security contexts,
  NetworkPolicy, Service types and names, volume kinds).
- **FR-003**: The daemons MUST run as pods: a StatefulSet with a PVC per pod, the mTLS link and
  enrollment, named `local-<ordinal>`. No daemon container MUST run in the orchestrator pod. The
  count MUST come from `MICOLD_LOCAL_DAEMONS` (1 to 8, default 2, any other value refused with exit 2
  before any change).
- **FR-004**: The script MUST generate the CA, the link certificate and the enrollment tokens and
  create their Secrets, pin the CA's fingerprint for the daemons, and bring the stack up in one
  command with no manual step and no deadlock between the release and the tokens. No generated secret
  value MUST appear in Helm values, process arguments, pod environment, or any log or output.
- **FR-005**: The database MUST be CloudNativePG, with its operator installed by the script at the
  version `scripts/install-kube-tools.sh` pins (the same one the production e2e installs). The chart's
  built-in Postgres MUST NOT be used by the local stack.

**Persistence**

- **FR-006**: Every writer MUST keep its data in the host data directory, one subdirectory each: the
  database, each daemon's PVC, the orchestrator's volume if it has one, and the generated CA, link
  certificate, tokens and credentials. After a stop and rerun, a stopped node, and a deleted cluster,
  the same projects, worktrees, sessions and enrolled daemons MUST be back, and no daemon MUST need a
  new token. The PVCs MUST be the chart's own claims (production's `volumeClaimTemplates` and CNPG
  storage), bound to the host directories by the overlay. [NEEDS CLARIFICATION: Q1, the mechanism for
  the CloudNativePG data directory]
- **FR-007**: The script's current behaviour MUST stay: the cluster is kept by default;
  `MICOLD_LOCAL_EPHEMERAL=1` deletes it at exit; `down` keeps the data directory; `reset` removes it
  without `sudo` and never at another time; a rerun reuses the cluster, refuses one without the data
  mount, starts a stopped node, and restarts the workloads so the newly loaded images run; one run at
  a time (flock); tool and runtime checks; `MICOLD_LOCAL_API_PORT`, `_WEB_PORT`, `_DATA_DIR`,
  `_DEMO`, `_FAKES`.
- **FR-008**: The orchestrator, daemon, web and (with fakes) fake-GitHub images MUST be built or
  taken from the prebuilt e2e images, `kind load`ed as `:local`, and used with `pullPolicy: Never`,
  checked on the node before install. The daemon image MUST be used by the daemon pods' containers
  and their enrollment init container.

**Access**

- **FR-009**: The API and the web client MUST be reached on `127.0.0.1:<MICOLD_LOCAL_API_PORT>`
  (8730) and `<MICOLD_LOCAL_WEB_PORT>` (8731) by port-forward; the start-up summary MUST print a
  web client URL carrying a one-time `?link=` token (ten minutes, single use); `local-stack-link`
  and the probes MUST keep their contract.
- **FR-010**: The start-up summary MUST print, for every daemon, the command that signs Claude Code
  in on that daemon's pod, and the data directory.
- **FR-011**: `local-stack-doctor.sh`, `local-stack-session-probe.sh`, `local-stack-probe.sh` and
  `local-stack-link.sh` MUST work against the pod-topology release with the checks they make today,
  addressing daemon pods where they addressed containers of the orchestrator pod.
- **FR-012**: Each daemon pod's container MUST carry `daemons.resources` (limits 4 CPU and 8Gi, requests
  500m and 512Mi); the orchestrator container MUST have none, as today.
- **FR-013**: A cluster or data directory made by the sidecar stack MUST be detected before any
  change and refused with a message naming what to run; no file of the data directory MUST be changed
  or removed by that refusal.

**One e2e**

- **FR-014**: CI MUST have no `local-stack-kind` job and `scripts/local-stack-kind-live.sh` MUST be gone.
  The production-chart kind e2e (`kube-prod-e2e`) MUST run, as a named check each (one
  `check: <ID>` line per inventory row), every row of the inventory above, and a test MUST fail when a
  row has no check. The sidecar-specific rows MUST be kept in their pod-topology form. The merged
  job MUST keep the gating of both (`run_e2e`, not docs-only, `needs: e2e-images`), the failure logs
  and artifact upload, and `ci-complete` MUST list the jobs that exist.
- **FR-015**: The merged e2e MUST show a daemon pod enrolling with a token, going online under its
  name, running a session through the client API, and, after the pod is deleted, returning online
  under the same name with its volume. (No e2e shows the pod path doing this today.)
- **FR-016**: The production-path checks (P2, P4, P5, P6) MUST keep running against the production
  chart with the production values. [NEEDS CLARIFICATION: Q2, the time budget, bounds how many
  installs the one job can afford]
- **FR-017**: Tests that assert the old local values (`chart-local.test.sh`, the stubs of
  `local-stack-kind.test.sh`, `local-stack-doctor.test.sh`, `local-stack-session-probe.test.sh`, the
  chart README) MUST be rewritten for the new overlay and topology, not deleted; every assertion MUST
  be kept in meaning or listed in the PR as removed with its reason (sidecar-only).

**Docs**

- **FR-018**: `docs/user-guide/web-client.md`, `docs/development/kube-e2e.md`, the chart README, the
  `mise` task descriptions, the header comments of the scripts and the CI comments MUST describe the
  new topology, the overlay, the data directory contents and the single e2e; the docs job MUST pass.
- **FR-019**: When the CloudNativePG manifest cannot be fetched or a first-run pull fails, the script
  MUST say which and what to do, before changing a kept cluster.

### Key Entities

- **Production values**: the one values file of the production path, base of every install.
- **Local overlay**: the values the local stack adds: images, fakes, access. Nothing else.
- **Host data directory**: `MICOLD_LOCAL_DATA_DIR`, one subdirectory per writer, plus the generated
  secret material.
- **Daemon pod**: `micold-daemon-<i>`, daemon `local-<i>`, its PVC, certificate and enrollment token.
- **Inventory row**: an item of the list above (S, L, P) the merged e2e MUST carry.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Rendering production and production plus overlay shows 0 differences outside images,
  fakes and access (checked by a test that lists them).
- **SC-002**: CI has 0 `local-stack-kind` jobs and 1 kind e2e job for the production chart; 100 percent
  of the inventory rows (S1 to S4, L01 to L14, P1 to P7) have a named check in it.
- **SC-003**: For each of at least three seeded breakages (a daemon volume not persisted, the CA
  regenerated on a rerun, the data directory not mounted), the merged e2e fails at a named check.
- **SC-004**: With default settings, one `mise run local-stack` ends with the orchestrator and 2
  enrolled daemons online and the web client signed in by the printed link, with 0 manual steps,
  within [NEEDS CLARIFICATION: Q2, the first-up time bound] on a warm image cache.
- **SC-005**: After deleting the cluster and rerunning, 100 percent of the projects, worktrees,
  sessions and daemon identities created before are shown again, with 0 new enrollment tokens used.
- **SC-006**: A reuse `up` takes at most 70 percent of a fresh `up` (the current SC-003 of #2071).
- **SC-007**: 0 occurrences of any generated secret value in Helm values, pod environments and pod
  logs of the local stack.
- **SC-008**: The merged e2e job finishes within [NEEDS CLARIFICATION: Q2, the job's time budget].

## Out of Scope

- Removing sidecar mode from the chart (#2492 M5b); the production chart's defaults.
- Envoy Gateway, OAuth or a real identity provider on the laptop.
- `MICOLD_LOCAL_MODE=process`, `client-e2e-stack`, the web client's Playwright suites.
- The gateway suite (#1740 T042, waits for #1742): P3 stays a skip line until it exists.
- Multi-node clusters, other kind versions, other runtimes than docker and podman.

## Assumptions

- **A1**: One kind node, one container runtime, Linux and macOS laptops as today; CI is Linux amd64.
- **A2**: The production values file is `deploy/helm/micold/ci/prod.yaml` or a successor the plan
  names; where it holds e2e-only wiring (the fake identity provider), the plan splits it so the
  overlay only removes access, never anything else.
- **A3**: Chart changes are additive and default off for production (for example, binding the PVCs of
  a node-local directory); the production render with the production values MUST NOT change except by
  the plan's explicit list.
- **A4**: The enrollment tokens are minted through the orchestrator's own enrollment API with the
  owner's one-time link, as the Settings > Daemons screen does; the plan chooses how, and how the
  Helm release and the tokens do not wait on each other.
- **A5**: `MICOLD_LOCAL_DAEMONS` keeps its range, 1 to 8, and default, 2.
- **A6**: The constitution (Principle IV, Kubernetes runtime, user-owned data) allows the kind stack
  on one machine as the local setup; this feature edits no principle.

## Clarifications

Open questions (each becomes a clarify question; a recommended answer is in italics).

- **Q1**: CloudNativePG initialises its data directory when it first starts. Can it start on an
  existing data directory of its own (a kept host directory, a new cluster)? If it cannot be made to,
  which fallback is accepted? Options: (a) the plan proves it can, with the claim bound to the same
  directory, and the check is part of L10 (*recommended: the owner said "PVCs whose data survives
  cluster recreation"*); (b) `down` takes a logical dump into the data directory and the next `up`
  restores it; (c) the local stack keeps the chart's built-in Postgres (this contradicts the
  owner's decision, so only with their word).
- **Q2**: The time budgets. First `up` on a warm cache (1732 SC-008 says 180 s; the CloudNativePG
  operator and enrollment add steps), and the merged job's `timeout-minutes` (35 and 40 today; one job
  running both flows serially could need up to 75). Options: (a) first `up` 300 s, job 60 minutes
  (*recommended: one cluster and one install shared by the production and local checks keeps the
  job under the larger of the two*); (b) keep 180 s and 40 minutes (needs the shared cluster);
  (c) 300 s and 75 minutes (two clusters in series).
- **Q3**: A developer's existing local stack (sidecars, built-in Postgres data in `postgres/`) cannot
  be reused by CloudNativePG as is. Options: (a) refuse with a message to run `local-stack-reset`,
  and keep the old directory (*recommended: it is a developer tool, state is regenerable, and a
  migration is a feature of its own*); (b) rename the old directory aside and start empty; (c)
  migrate the database with a dump and restore.
