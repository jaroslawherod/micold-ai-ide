# Feature Specification: The local stack runs the production chart

**Feature Branch**: `claude/project-thread-gmg0fp`

**Created**: 2026-12-17

**Status**: Closed 2026-12-18 — shipped in PRs #2662

**Input**: GitHub issue #2657, "the local stack should use production deployment helm chart". Owner
decision (jaro, 2026-12-17): production topology, local access. `mise run local-stack` installs the
chart with the production values: daemons as pods (StatefulSet, PVC per pod, mTLS link, enrollment,
CA Secrets the script generates), CloudNativePG, PVCs whose data survives cluster recreation
through the host data directory. A local overlay changes only images (kind-loaded `:local`,
`pullPolicy: Never`), test fakes, access (~~port-forward~~ ports the kind cluster publishes on loopback (BUG-2925), and the one-time `?link=` sign-in instead
of Envoy Gateway and OAuth) and the binding of the data to host directories (with the daemon count
the developer sets). And: "then there is no need to have separate test of local stack":
the separate `local-stack-kind` e2e job folds into the production-chart kind e2e, so one check
covers it, and no behaviour that has an e2e today may lose it. And: "but it should remain
compatible with local data ... to not lost the projects and it's state from local stack": a
developer's existing local stack moves to the new topology without losing its projects or their
state.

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
local overlay, the two kind e2e checks become one, and a local stack made by the sidecar layout is
carried over in place, so its projects and their state are not lost.

It is not: a change to production behaviour (the chart's defaults, the production values, the
client API), a way to run Envoy Gateway or OAuth on a laptop, a change to the process-mode local
stack (`MICOLD_LOCAL_MODE=process`) or to `client-e2e-stack`, or the removal of sidecar mode from
the chart (that is #2492 M5b; this feature only stops the local stack using it), or a way to carry
over a stack made before #2071 (no host data directory: there is nothing on the host to carry).

## Inventory: what the e2e of the local stack and of the production path check today

The merged e2e MUST carry each row. IDs are used by FR-014 and the plan. Rows S1 to S4, L01 to L14
and P1 to P8 exist today; rows S5 and M1 to M9 are new and are the e2e of FR-025; rows L15 (secret scan of the local release, US1.4) and B1 to B3 (seeded-breakage controls, SC-003) are added by the plan (contracts/e2e-inventory.md). "Sidecar-specific" marks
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
  installed, ~~forwards, teardown on TERM~~ published ports and no forward, deletion on TERM only with
  `MICOLD_LOCAL_EPHEMERAL=1` (BUG-2925), data directory, node mount and reuse check, the single-run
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
  - the web client's "new worktree from an issue" (#2205): a new worktree, then a structured Claude
    Code session in it with a first prompt, started with the real `claude`; signed out (CI's daemon
    is not signed in), the session's answer carries `sign_in_needed` (the client turns it into the
    sign-in steps), never only "Error"; a signed-in stack gets an answer instead; the structured
    session's `gh` and `git` hold the project's token before the daemon restarts;
  - the daemon restarts and is online again, is stateless afterwards (the session is not resumed;
    the project is added again; a failed start says why) (#2126 M9, FR-023). Sidecar-specific (the
    restart is of a container);
  - the web client's API black box (#2120): `list_sessions`, a refused `read_session` and
    `rename_session` on a terminal session, `list_issues`, `list_branches`, `create_worktree`,
    `create_session` and `rename_session`, `get_settings` and `update_settings`, `list_changes`,
    `file_diff`, the review comments and marks, a refused location, the permission modes (Auto,
    unnamed, Default, Plan, `set_permission_mode`, a terminal refuses one) (#2206, #2225).
- **L07** state survives the pod deletes: a marker row is written to Postgres, the orchestrator pod
  is deleted, ~~the stack is stopped (the cluster must be kept)~~ (the command has returned;
  BUG-2925), the Postgres pod is deleted and
  rolled; the marker and at least as many registered daemons are still there; a probe ~~through fresh
  forwards on 18730/18731~~ on the published ports, with no forward (BUG-2925), and `list_daemons` pass (SC-008, #2071 US5.5).
- **L08** reuse: a rerun says `reusing cluster micold-local`; its `up` takes at most 70 percent of
  L01's (#2071 SC-003); probe, both daemons, the marker and the daemon rows pass; Postgres, `daemon-0`
  and `daemon-1` hold files in the host data directory; the orchestrator's data volume is its
  subdirectory of it. Sidecar-specific in part (volumes): in pod topology the files are in the daemon pods' and the
  database's own directories of the new layout (FR-006).
- **L09** a stopped node (host reboot): the rerun says `is stopped; starting it`; probe, both
  daemons and the marker pass (#2071 US2.2).
- **L10** cluster recreation: the cluster is deleted, the data directory stays, the rerun creates a
  new cluster (no `reusing cluster`); probe, both daemons, the marker and the daemon rows pass
  (#2071 US2, SC-002, FR-008).
- **L11** `down` deletes the kept cluster and keeps the data directory; `reset`, without `sudo`,
  removes the data directory; `reset` with nothing there exits 0 (#2071 US3, FR-006, FR-010, FR-015).
- **L12** `MICOLD_LOCAL_EPHEMERAL=1` with `MICOLD_LOCAL_DAEMONS=3`: probe passes; exactly the
  orchestrator and three daemons run, `local-2`'s pod has its directory of the new layout; TERM deletes the cluster
  (#2317 US2-1, SC-002). Sidecar-specific (the container list).
- **L13** on failure the pods, `describe` and all container logs are printed.
- **L14** each phase prints its duration.
- **L15** (plan-added) the secret scan of P4 against the local release (US1.4, FR-005).
- **L20 to L24** (BUG-2829) a coordinator's daemon, claim, Claude login file, conversation and its
  worker's session record are kept over a rerun (**L20**), its pod unlinked past `relinkSeconds` (**L21**), a
  stopped node (**L22**) and `down` then up (**L23**); `down` copies an older stack's claims (**L24**).
- **B1 to B3** (plan-added) negative controls: the seeded breakages of SC-003 (daemon volume not persisted, CA regenerated, data directory not mounted) each fail a named check.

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
- **P8** the harness's own cases (`scripts/tests/e2e-kind-common.test.sh`, a step of the job before
  the images load, `ci.yml` "The harness's own cases"): the shared kind and cluster helpers
  `e2e-kind-prod.sh` runs on. The merged job keeps the step and its cases (the helpers the migration
  rows use are added to them).

### New rows: carrying an existing local stack over (no check exists today)

- **S5** a script suite on temporary data directories with stub tools: detection of the old layout
  (and of a data directory that is not old), the migration's recorded phases, resume after a stop at
  each phase, a second run as a no-op, more `daemon-N` directories than `MICOLD_LOCAL_DAEMONS`, fewer,
  the free-space refusal, and that no phase before verification changes or removes an old file.
- **M1** the old stack is real: the e2e installs the previous sidecar-layout release (the
  `ci/local.yaml` of the commit before this feature, kept as a fixture, or the old layout seeded by
  the previous script) on a kind cluster with a host data directory, with 2 daemons, and checks it is
  a sidecar release with `postgres/`, `orchestrator/` and `daemon-<i>/` in the data directory.
- **M2** the old stack is given state: projects added by GitHub URL from the fake GitHub, worktrees,
  a scripted session that commits and pushes, a session with an uncommitted change in its worktree,
  one session still running, a Claude sign-in marker in each daemon's `HOME`, a marker row in
  Postgres; the e2e records the project, session (id, title, state) and daemon lists, and, once the
  old stack is quiet (M5), a digest of each old directory.
- **M3** the new `mise run local-stack` runs once on that data directory, one case for each state of
  the old stack (US5.1, FR-020): (a) the cluster running, (b) the cluster kept but its node stopped,
  (c) the cluster deleted and only the data directory left. Each reaches the summary with no extra
  command or answer, the new topology (daemon pods, CloudNativePG) is running, and each ends in the
  state M4 checks (case (a) is the full run; (b) and (c) run M4's comparison on their own seeded copy
  of the data directory).
- **M4** the carried-over state: the same projects, the same session ids, titles and records
  (an ended session keeps its state; the session that was running is shown as a session is after a
  daemon restart today, not resumed, and can be started again: the daemon is stateless,
  #2126 M9; the old probe's session in a clone worktree is resumed with its task env), the same worktrees (those under a clone's `.claude/worktrees` too, same files, the uncommitted change still there; build dirs are not carried), the marker row
  and the daemon names `local-<i>` are listed by the client API and on the daemon pods' volumes; the
  sign-in marker is in each daemon's `HOME`; a session starts in a carried-over worktree and pushes.
- **M5** the old data is kept until verified: the digests of the old `postgres/`, `postgres-password`,
  `orchestrator/` and `daemon-<i>/` are taken once the old stack is quiet (for cases (b) and (c)
  before the run; for case (a) at the migration's quiesce boundary, the first stop point of M6) and
  are unchanged at the point the stack is first verified, and none is removed by the migration at
  all. No Postgres ever runs on the old `postgres/` itself: where the migration needs one on the old
  data it runs on a copy (a check of the pod and process list, and the digest).
- **M6** interrupted and rerun: the migration is stopped at each phase boundary in turn (a seeded
  fault), the rerun reaches the same end state as M4 with no duplicated or missing row, then a third
  run changes nothing (idempotent), and state written between the runs is not overwritten.
- **M7** the count mismatch: the old stack ran 3 daemons and `MICOLD_LOCAL_DAEMONS` is 2: the third
  directory and its database rows stay untouched and are named in the summary; raising the count to 3
  and running again brings that daemon over.
- **M8** a failed verification (FR-026): a seeded fault makes the verification fail (the carried
  database altered, a daemon directory unreadable, and free space below the need, one case each):
  the new `up` exits non-zero before anything is replaced, names the failed check and what to do,
  the digests of M5 are unchanged, and the previous release's script, kept as a fixture, starts the
  old stack on the old data and lists the same projects and sessions as M2 recorded.
- **M9** removing the old layout (FR-027): after a verified migration the opt-in removal deletes only
  the old-layout paths, the new stack keeps running and holds the same state, and a rerun of `up`
  changes nothing; on a directory whose migration is not verified (the state of M8) it refuses and
  deletes nothing; `up`, `down` and a rerun never invoke it.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - The laptop runs what production runs (Priority: P1)

A developer runs `mise run local-stack` and gets the topology an operator gets from the chart: the
orchestrator pod, one daemon pod per daemon (each enrolled over mTLS, each with its own volume), a
CloudNativePG database, and the generated CA and link Secrets. The only differences are the
images, the test fakes, how the developer reaches it and where the data lives on the host (FR-002).

**Why this priority**: it is the owner's decision and the reason for everything else; a local stack
that is not the deployment hides deployment bugs (the daemon pod path has no e2e today).

**Independent Test**: render the chart with the production values and with production plus local
overlay; the manifests differ only in the allowed differences of FR-002. Then
`mise run local-stack` on a kind cluster and list its pods.

**Acceptance Scenarios**:

1. **Given** the production values file and the local overlay, **When** both render, **Then** every
   differing field belongs to the allowed differences of FR-002, and a field outside them fails a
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
   still there, and a probe ~~through fresh forwards~~ on the published ports passes with no action (BUG-2925).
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
(the inventory), against the chart as production and the local stack both install it, and the
migration of an old local stack (rows M1 to M9); the
`local-stack-kind` job and its live script no longer exist.

**Why this priority**: the owner's second instruction, and the project rule that every milestone
ships an e2e that would catch its regression.

**Independent Test**: list the merged job's checks against the inventory; break one behaviour per
group on purpose and see the e2e fail.

**Acceptance Scenarios**:

1. **Given** the CI workflow, **When** it is read, **Then** there is no `local-stack-kind` job, and
   `ci-complete`, its `needs` and the guard test that compares the job list agree.
2. **Given** the inventory, **When** the merged e2e runs, **Then** every row (S1 to S5, L01 to L15, P1
   to P8, M1 to M9, B1 to B3) is a named check that passes or, for the sidecar-specific rows, its pod-topology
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
   `local-2`'s data is in its own directory of the new layout under `<data dir>` (FR-006; never
   the old layout's `daemon-2`), a count up to 8 is accepted, and 0 and 9 are refused
   with exit 2 before anything changes.
3. **Given** the start-up summary, **When** it prints, **Then** it has one `claude auth login`
   command per daemon that works against that daemon's pod.

---

### User Story 5 - An existing local stack moves over with its projects and state (Priority: P1)

A developer whose local stack was made by the sidecar layout (kept cluster or just the host data
directory: `postgres/`, `orchestrator/`, `daemon-<i>/`, the built-in Postgres password) runs the new
`mise run local-stack`. The same command upgrades it in place: the projects, sessions, worktrees,
daemon names and Claude sign-ins they had are there afterwards (a session that was running shows as
after a daemon restart today: not resumed, and it can be started again), in the production topology. Nothing
is lost, and nothing is deleted before the new stack is shown to hold the same state.

**Why this priority**: the owner's condition for the whole feature: "it should remain compatible
with local data ... to not lose the projects and its state from local stack". Without it the
switch costs every developer their projects and every daemon's sign-in.

**Independent Test**: the rows M1 to M9 of the inventory: start the old sidecar-layout stack, create
projects and sessions, run the new `up`, and compare.

**Acceptance Scenarios**:

1. **Given** an old-layout data directory (stack running, stopped, or the cluster deleted), with
   projects, sessions, worktrees and signed-in daemons, **When** the new `mise run local-stack` runs,
   **Then** it carries them over with no extra command, flag or answer and ends at the usual
   summary, and the client API lists the same projects and sessions (same ids and titles; an ended session keeps
   its state; a session that was running is shown as after a daemon restart today, not resumed, and
   can be started again), the
   daemons `local-<i>` online under the same names, each worktree with its files (an uncommitted
   change included), and each daemon still signed in to Claude Code.
2. **Given** a migration, **When** the new stack is first verified (same project, session and daemon
   lists, every daemon online), **Then** the old data directories are still in place and unchanged,
   and the migration deletes none of them, ever; only `local-stack-reset` and the opt-in removal of
   the old layout (US5.7, FR-027) remove them.
3. **Given** a migration interrupted at any point (the script killed, the machine rebooted, the
   disk full, a pod failing), **When** `mise run local-stack` runs again, **Then** it finishes the
   migration and the end state equals an uninterrupted one, with no duplicated or missing project,
   session or row, and until it has finished the previous release of the script can still start the
   old stack on the old data.
4. **Given** a finished migration, **When** the script runs again, **Then** it changes nothing, and
   state written since (a new project, a new session) is not overwritten by a second copy of the old.
5. **Given** the old stack had more `daemon-<i>` directories than `MICOLD_LOCAL_DAEMONS` (it ran 3,
   the setting is 2), **Then** the extra directory and its database rows are left untouched and the
   summary names them; **Given** the count is later raised, **Then** the daemon comes over then.
6. **Given** the migration cannot verify (the copied database differs, a daemon directory is
   unreadable, not enough free space), **Then** the script stops before the new stack replaces
   anything, prints which check failed and what to do, the old data is unchanged, and the previous
   script still starts the old stack on it.
7. **Given** a verified migration, **When** the developer runs the opt-in removal of the old layout
   (a command of its own, never part of `up`, `down` or `reset`; its name is the plan's), **Then**
   only the old-layout paths are removed, the new stack and its state are untouched, and the disk the
   old copy held is free again; **Given** a migration that is not verified, **Then** it refuses and
   deletes nothing.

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
- **Old cluster of another layout**: a kept cluster or data directory made by the sidecar layout is
  carried over (US5); a cluster with no data mount (before #2071) is refused as today, naming
  `local-stack-down`; a data directory that is neither layout (foreign files) is refused before any
  change.
- **Migration interrupted and rerun (empty state, failure)**: every phase of the migration is
  recorded in the data directory, so a rerun resumes or restarts it safely; an interruption never
  leaves the old data changed and never leaves the new stack half-switched (US5.3).
- **Migration with the old stack running**: the old release is quiesced before its database and
  daemon directories are read (no writes are lost or torn), then stays recoverable until verified;
  a second `mise run local-stack` during a migration exits 1 (the flock).
- **More or fewer daemon directories than `MICOLD_LOCAL_DAEMONS`**: more: the extra ones stay
  untouched and are named; fewer: the missing daemons start empty and enroll as new, and the summary
  says so.
- **Space and versions**: the carried-over data is a copy, and the old data stays after
  verification, so the data directory holds two copies until the developer removes the old layout
  (FR-027): this extra disk use is accepted, free space for the copy is checked first and the
  refusal names the need; the built-in Postgres and CloudNativePG may run
  different Postgres major versions, and the migration MUST NOT depend on them being equal.
- **Browsers (Principle VI) after migration**: a browser already signed in to the old stack needs
  the one-time link again, as after any recreation; no other browser-visible difference.

## Requirements *(mandatory)*

### Functional Requirements

**Topology**

- **FR-001**: `mise run local-stack` (kind mode) MUST install `deploy/helm/micold` with the
  production values file that the production-path e2e installs, plus one local overlay, and no other
  values source. There MUST be one production values file for both (no copy that can drift).
- **FR-002**: The manifests rendered from the production values and from production plus overlay MUST
  differ only in these five groups, and the chart test MUST list the exact value keys of each:
  (a) images and pull policy (the orchestrator, daemon, web and fake-GitHub images, and the daemon
  image of the daemon pods and their enrollment init container); (b) test fakes, present only with
  `MICOLD_LOCAL_FAKES=1` or `MICOLD_LOCAL_DEMO=1` (the fake GitHub, the demo seed); (c) access: no
  Gateway route, no OAuth provider configuration, the web client enabled, the web client's ports
  (`web.containerPort`, `web.service.port` 8731), the API's allowed origins
  for the published ports, the API and web client reached by ~~port-forward~~ ports the kind cluster publishes on
  loopback (NodePort Services and the API relay of FR-009, BUG-2925) and a one-time link;
  (d) the data binding: the claims of the daemons, of the database and of the orchestrator's volume
  bound to the host data directory, with the sizes that go with it; (e) the daemon count
  (`MICOLD_LOCAL_DAEMONS`). The test MUST render both and fail on any other difference (daemon
  mode, state mode, resources, probes, security contexts, NetworkPolicy, Service types and names,
  volume kinds other than the binding of (d)).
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
  certificate, tokens and credentials. No path of this new layout MAY be a path of the old layout
  (`postgres/`, `postgres-password`, `orchestrator/`, `daemon-<i>/`; Key Entities), so that the new
  stack never writes into old data, the previous script never finds new state, and the two are told
  apart by their paths; the plan names the new directories. After a stop and rerun, a stopped node, and a deleted cluster,
  the same projects, worktrees, sessions and enrolled daemons MUST be back, and no daemon MUST need a
  new token. This includes the volumes of listener-made instances (coordinators and their workers, added
  daemons), kept under `instance-pvc/`; their sessions MUST be resumable (BUG-2829). The PVCs MUST be the chart's own claims (production's `volumeClaimTemplates` and CNPG
  storage), bound to the host directories by the overlay. The database MUST
  come back when CloudNativePG creates a new cluster: by a logical dump written into the host data
  directory at `down` (and on a stop when cheap) and by a CronJob of the local overlay every 10
  minutes, restored into the new cluster at `up` before the orchestrator serves (a rerun with the
  cluster present restores nothing: its claim persists; an unplanned cluster loss loses at most 10
  minutes). _(amended, owner decided 2026-12-17 (dump at down, restore at up), built on the recommended option: the proof
  failed, CloudNativePG renames a kept `pgdata` aside and initialises a new one, and does not
  re-adopt a claim; Clarifications, Q1; plan D7)_
- **FR-007**: The script's current behaviour MUST stay: the cluster is kept by default;
  `MICOLD_LOCAL_EPHEMERAL=1` deletes it at exit; `down` keeps the data directory, and starts a stopped node first so it can dump it _(BUG-2925)_; `reset` removes it
  without `sudo` and never at another time; a rerun reuses the cluster, refuses one without the data
  mount, starts a stopped node, and restarts the workloads so the newly loaded images run; one run at
  a time (flock); tool and runtime checks; `MICOLD_LOCAL_API_PORT`, `_WEB_PORT`, `_DATA_DIR`,
  `_DEMO`, `_FAKES`. A kept cluster that does not publish exactly the two ports of FR-009 (made before BUG-2925, or
  for other ports) MUST be refused before any change to it, naming `local-stack-down`; the data is kept. _(BUG-2925)_
- **FR-008**: The orchestrator, daemon, web and (with fakes) fake-GitHub images MUST be built or
  taken from the prebuilt e2e images, `kind load`ed as `:local`, and used with `pullPolicy: Never`,
  checked on the node before install. The daemon image MUST be used by the daemon pods' containers
  and their enrollment init container.

**Access**

- **FR-009**: The API and the web client MUST be reached on `127.0.0.1:<MICOLD_LOCAL_API_PORT>`
  (8730) and `<MICOLD_LOCAL_WEB_PORT>` (8731) ~~by port-forward~~ (BUG-2925: a forward exits with its pod); the
  start-up summary MUST print a web client URL carrying a one-time `?link=` token (ten minutes, single use);
  `local-stack-link` and the probes MUST keep their contract. _(BUG-2925)_
  - The kind cluster MUST publish both ports on `127.0.0.1` only, to NodePort Services; the ports are set when the
    cluster is created, and custom ones MUST work (the web port is an allowed origin). No `kubectl port-forward`
    process MUST run for a local stack.
  - The API MUST stay bound to the orchestrator pod's loopback (the chart still renders no API Service
    without a sign-in provider); a relay container in that pod
    forwards the published port to it. Pods of the local cluster can reach the relay; every request still needs a token.
  - After the orchestrator or web pod restarts, both addresses MUST work again with no action by the user.
  - A port in use by something else MUST end the command, naming the port, before a cluster is created or
    a stopped node is started.
  - The command MUST print the summary and return. With `MICOLD_LOCAL_EPHEMERAL=1` it MUST wait for Ctrl+C and then
    delete the cluster.
  - The chart values that publish the ports MUST be off by default: the production render does not change.
- **FR-010**: The start-up summary MUST print, for every daemon, the command that signs Claude Code
  in on that daemon's pod, and the data directory.
- **FR-011**: `local-stack-doctor.sh`, `local-stack-session-probe.sh`, `local-stack-probe.sh` and
  `local-stack-link.sh` MUST work against the pod-topology release with the checks they make today,
  addressing daemon pods where they addressed containers of the orchestrator pod.
- **FR-012**: Each daemon pod's container MUST carry `daemons.resources` (limits 4 CPU and 8Gi, requests
  500m and 512Mi); the orchestrator container MUST have none, as today.
- **FR-013**: A cluster or data directory made by the sidecar layout MUST be detected before any
  change, and the first `mise run local-stack` on it MUST carry it over (FR-020 to FR-024) instead
  of refusing. A cluster with no data mount, or a directory of neither layout, MUST be refused before
  any change, with a message naming what to run, and no file of the data directory MUST be changed
  or removed by that refusal.

**Carrying an existing local stack over**

- **FR-020**: The new script MUST upgrade an old-layout local stack in place with the same command
  (`mise run local-stack`), with no extra flag, no answer to a prompt and no manual step, whether
  the old cluster is running, stopped or deleted (only the data directory left).
- **FR-021**: After the first `up` the following MUST be present in the production topology:
  every project and session the old stack had, with the same ids, titles and records (an ended
  session keeps its state; a session that was running is shown as a session is after a daemon
  restart today, and the daemon resumes it by itself with its project's GitHub token, as for any
  restored session (#2479, #2614; BUG-2657): its `gh` and `git` read the token from the task socket
  named in its environment (`MICOLD_TASK_*`) with no restart by the user, because the daemon is
  stateless, #2126 M9); every worktree, with its files, uncommitted changes included; the daemons under the same names `local-<i>`, each with
  its previous volume content (clones, worktrees, session records, Claude sign-in in its `HOME`);
  the database content (all tables, marker rows included). A user MUST NOT need to enroll a daemon
  or sign in to Claude Code again for a daemon the old stack had.
- **FR-022**: The old data MUST be kept until the new stack is verified, and then too: the
  migration MUST NOT delete or modify any old subdirectory, and verification (the project, session
  and daemon lists equal to the old ones, a running session shown as FR-021 says, with its task env, every carried
  daemon online) MUST pass before anything is
  done to the old stack that the previous script could not undo. Stopping the old workloads so
  their files are quiet is allowed (the old files are compared from that point on); deleting,
  renaming or rewriting the old directories is not, before or after, and no Postgres MAY be started
  on the old `postgres/` itself (starting one writes to it): any Postgres the migration needs on the
  old data runs on a copy. Only `local-stack-reset` and the opt-in removal of FR-027 remove them. The
  data directory therefore holds two copies of the state until then: this extra disk use is
  accepted.
- **FR-023**: The migration MUST be resumable and idempotent: its phase is recorded in the data
  directory; a rerun after an interruption at any point ends in the same state as an uninterrupted
  run, with no duplicate or missing record; a rerun after completion changes nothing; the data
  written to the new stack after a migration MUST NOT be overwritten by a later run.
- **FR-024**: Old `daemon-<i>` directories with `<i>` at or above `MICOLD_LOCAL_DAEMONS` MUST be
  left untouched and named in the summary; a count raised later MUST bring them over; fewer old
  directories than the count MUST leave the missing daemons new, and the summary MUST say so.
- **FR-025**: The e2e of the migration MUST be part of the merged job (rows M1 to M9 of the
  inventory): it starts a real old-layout stack, gives it projects, sessions and sign-in state, runs
  the new `up`, and asserts FR-021 to FR-024, FR-026 and FR-027, including an interruption at each phase boundary.
  The old layout MUST come from the previous sidecar release, not a hand-written imitation of its
  directories.
- **FR-026**: A failure of the migration (a verification that does not pass, an unreadable
  directory, too little free space) MUST stop the script before anything is replaced, print the
  failed check with what to do, leave the old data unchanged and the previous script able to start
  the old stack on it, and exit non-zero.
- **FR-027**: An opt-in command of its own (its name is the plan's) MUST remove only the old-layout
  paths of a data directory whose migration is recorded as verified, and refuse, deleting nothing,
  on any other. `up`, `down` and `reset` MUST NOT run it; it removes no file of the new layout, and
  the new stack keeps running and holding its state while it runs. After it, the previous script
  can no longer start the old stack: the command says so before it removes anything.

**One e2e**

- **FR-014**: CI MUST have no `local-stack-kind` job and `scripts/local-stack-kind-live.sh` MUST be gone.
  The production-chart kind e2e (`kube-prod-e2e`) MUST run, as a named check each (one
  `check: <ID>` line per inventory row), every row of the inventory above (the new rows S5 and M1 to M9 included), and a test MUST fail when a
  row has no check. The sidecar-specific rows MUST be kept in their pod-topology form. The merged
  job MUST keep the gating of both (`run_e2e`, not docs-only, `needs: e2e-images`), the failure logs
  and artifact upload, and `ci-complete` MUST list the jobs that exist.
- **FR-015**: The merged e2e MUST show a daemon pod enrolling with a token, going online under its
  name, running a session through the client API, and, after the pod is deleted, returning online
  under the same name with its volume. (No e2e shows the pod path doing this today.)
- **FR-016**: The production-path checks (P2, P4, P5, P6) MUST keep running against the production
  chart with the production values. The production and the local checks MUST share the chart, the
  production values file, the images, the operator manifests and the harness helpers, and run as
  shards of the one `kube-prod-e2e` job, each on its own cluster (Clarifications, Q2, amended); the
  upgrade rows (M1 to M9) run in their own shard. _(amended, agent-resolved: the earlier text said
  one shared cluster and one production install; `.github/workflows/ci.yml` timeouts of
  `local-stack-kind` (35 min) and `kube-prod-e2e` (40 min) exceed SC-008's 25 minutes together,
  and the local rows delete and recreate the cluster, so one cluster cannot carry both;
  specs/2657-local-stack-prod-chart/plan.md#risks-and-spec-deviations D1)_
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
- **Local overlay**: the values the local stack adds: images, fakes, access, the data binding and
  the daemon count (the five groups of FR-002). Nothing else.
- **Host data directory**: `MICOLD_LOCAL_DATA_DIR`, one subdirectory per writer, plus the generated
  secret material. The new layout's directories differ from every path of the old layout (FR-006).
- **Daemon pod**: `micold-daemon-<i>`, daemon `local-<i>`, its PVC, certificate and enrollment token.
- **Inventory row**: an item of the list above (S, L, P, M) the merged e2e MUST carry.
- **Old layout**: the data directory of the sidecar stack: `postgres/` (built-in Postgres data),
  `postgres-password`, `orchestrator/`, `daemon-<i>/` (each the `HOME` and data of daemon `local-<i>`).
- **Opt-in removal**: the command that deletes only the old layout after a verified migration
  (FR-027).
- **Migration record**: the phase of an in-progress or finished carry-over, kept in the data
  directory.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Rendering production and production plus overlay shows 0 differences outside the five
  groups of FR-002 (images, fakes, access, data binding, daemon count), checked by a test that
  lists the value keys of each.
- **SC-002**: CI has 0 `local-stack-kind` jobs and 1 kind e2e job for the production chart; 100 percent
  of the inventory rows (S1 to S5, L01 to L15, P1 to P8, M1 to M9, B1 to B3) have a named check in it.
- **SC-003**: For each of at least three seeded breakages (a daemon volume not persisted, the CA
  regenerated on a rerun, the data directory not mounted), the merged e2e fails at a named check.
- **SC-004**: With default settings, one `mise run local-stack` ends with the orchestrator and 2
  enrolled daemons online and the web client signed in by the printed link, with 0 manual steps,
  within 300 seconds on a warm image cache.
- **SC-005**: After deleting the cluster and rerunning, 100 percent of the projects, worktrees,
  sessions and daemon identities created before are shown again, with 0 new enrollment tokens used.
- **SC-006**: A reuse `up` takes at most 70 percent of a fresh `up` (the current SC-003 of #2071).
- **SC-007**: 0 occurrences of any generated secret value in Helm values, pod environments and pod
  logs of the local stack.
- **SC-008**: The merged e2e job finishes within 25 minutes (`timeout-minutes: 25`, the bound of a `kube-e2e` shard) in each merged job or shard, and each shard's target is 20 minutes; work that does not fit is moved to another shard, never given a longer timeout.
- **SC-009**: After the first `mise run local-stack` on a seeded old-layout stack (2 daemons, at least
  2 projects, 3 sessions, one uncommitted worktree change, a sign-in marker per daemon), 100 percent
  of its projects, sessions (ids, titles and records; a session that was running shows as after a
  daemon restart), worktrees, daemon names and sign-in markers are present, with 0 extra commands and
  0 new enrollments done by hand, and 0 bytes of the old directories changed from the point the old
  stack is quiet (digests taken then, never on a running Postgres) to verification.
- **SC-010**: With the migration stopped at each of its phase boundaries and rerun, 100 percent of
  the runs end in the state of an uninterrupted run (0 duplicate or missing rows), and a rerun after
  completion changes 0 files and 0 rows.
- **SC-011**: After the opt-in removal on a verified migration, 0 old-layout paths remain and 100
  percent of the projects, sessions and daemons of SC-009 are still present; on an unverified one, 0
  files are removed.

- **SC-012**: After `mise run local-stack` returns, 0 `kubectl port-forward` processes run for it, 0 ports are
  published on a non-loopback host address, and after an orchestrator pod restart the web client and the API answer
  on the same addresses with 0 actions by the user (BUG-2925).

**Bugfix**: 2026-12-24 — BUG-2925 Access by published ports instead of port-forward (FR-002, FR-007, FR-009, US2-1, SC-012).

## Out of Scope

- Removing sidecar mode from the chart (#2492 M5b); the production chart's defaults.
- Envoy Gateway, OAuth or a real identity provider on the laptop.
- `MICOLD_LOCAL_MODE=process`, `client-e2e-stack`, the web client's Playwright suites.
- The gateway suite (#1740 T042, waits for #1742): P3 stays a skip line until it exists.
- Multi-node clusters, other kind versions, other runtimes than docker and podman.
- Carrying over a stack made before #2071 (no host data directory), or a way back from the new layout
  to the sidecar one (the old data is kept, so the previous script still starts it, but the
  state written afterwards is not copied back).

## Assumptions

- **A1**: One kind node, one container runtime, Linux and macOS laptops as today; CI is Linux amd64.
- **A2**: The production values file is `deploy/helm/micold/ci/prod.yaml` or a successor the plan
  names; where it holds e2e-only wiring (the fake identity provider), the plan splits it so the
  overlay only removes access, never anything else.
- **A3**: Chart changes are additive and default off for production (for example, binding the PVCs of
  a node-local directory, FR-002 (d)); the production render with the production values MUST NOT change except by
  the plan's explicit list.
- **A4**: The enrollment tokens are minted through the orchestrator's own enrollment API with the
  owner's one-time link, as the Settings > Daemons screen does; the plan chooses how, and how the
  Helm release and the tokens do not wait on each other.
- **A5**: `MICOLD_LOCAL_DAEMONS` keeps its range, 1 to 8, and default, 2.
- **A6**: The constitution (Principle IV, Kubernetes runtime, user-owned data) allows the kind stack
  on one machine as the local setup; this feature edits no principle.
- **A7**: The old stack's state is the host data directory (the database, each daemon's directory,
  the password); the plan chooses how the database moves (a copy of the data directory if the
  versions allow it, or a dump and restore) and how each `daemon-<i>` reaches daemon pod `<i>`'s
  volume, and how daemon `local-<i>` keeps its name and its projects and sessions when it becomes
  a pod that enrolls.
- **A8**: Sidecar mode stays in the chart until #2492 M5b, so the e2e can install the old release;
  when M5b removes it, the fixture of FR-025 becomes a data directory seeded once by the last
  release that could (a task of M5b).

## Clarifications

- Q1 amended (owner decided 2026-12-17 (dump at down, restore at up), built on the recommended option (b)): the first proof of
  Q1 failed (P-recreate: a new Cluster's initdb renames the kept `pgdata` to `pgdata_<time>` and
  initialises a fresh one; P-adopt: an owned, labelled, annotated claim re-attaches but the Cluster
  never gets a primary). Fallback (b): CloudNativePG stays, the database is kept as a logical dump in
  the host data directory (`down`, a 10 minute CronJob), restored at `up` on a fresh cluster as role `app`.

### Session 2026-12-17

- Q: Can CloudNativePG start on a kept data directory of its own? → A: Not provable from the repo or
  the CloudNativePG documentation (1.28 bootstrap: only `initdb`, `recovery` and `pg_basebackup`; no
  documented start on an existing PGDATA), so the requirement is the outcome (FR-006: the database
  survives cluster recreation, L10) with the claim bound to the same host directory as the plan's
  first proof. The migration (FR-020) does not depend on it: it moves the old built-in database by a
  logical dump taken from a copy of the old data directory (the old directory stays untouched,
  SC-009) and restore into the new cluster (CloudNativePG `initdb` import or `psql`), because the
  CloudNativePG image's Postgres major and file ownership need not match the old one; the plan fixes
  the details. If the plan's proof fails, the unit that finds it escalates to the owner with the
  fallbacks: (b) `down` takes a logical dump into the data directory and the next `up` restores it, or (c)
  the local stack keeps the chart's built-in Postgres (contradicts the owner's decision). (b) loses
  data when the cluster is deleted without `down`, so neither is accepted silently. _(agent-resolved: specs/2657-local-stack-prod-chart/spec.md#Persistence; cloudnative-pg.io/docs/1.28/bootstrap)_
- Q: Time budgets? → A: First `up` on a warm image cache 300 s (#1732 SC-008's 180 s plus the
  CloudNativePG operator and the enrollment of 2 daemons; SC-006 keeps reuse at most 70 percent of it).
  Merged job: no 60-minute budget. `timeout-minutes: 25` per job, as the `kube-e2e` shards
  (`.github/workflows/ci.yml`, #2473: shards of 10 to 14 minutes), against jaro's 10 to 20 minutes
  per PR on about 5 runners (memory ci-speedup-plan); the production and local checks are separate
  shards of the one job, each on its own cluster, sharing the chart, the production values file
  (the local stack is a values overlay of it), the images, the manifests and the harness helpers
  _(amended, agent-resolved at the plan: they were to share one cluster and one production install,
  which the CI timeouts of 35 and 40 minutes and the local rows that recreate the cluster rule out;
  see FR-016)_, and the upgrade rows M1 to M9, which add an old-stack install and reinstalls, are
  another shard that is balanced by measured times (the e2e-images.test.sh guard checks each case runs in exactly
  one shard). `local-stack-kind` (35 min) is folded away. _(agent-resolved: .github/workflows/ci.yml#kube-e2e, kube-prod-e2e, local-stack-kind)_
- Q3 (owner, 2026-12-17: "it should remain compatible with local data ... to not lost the projects
  and it's state from local stack"): an existing local stack is migrated in place, not refused and not
  reset: FR-013, FR-020 to FR-027, US5. _(decided by user)_
