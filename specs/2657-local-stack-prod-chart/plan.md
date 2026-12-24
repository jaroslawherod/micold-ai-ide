# Implementation Plan: The local stack runs the production chart

**Branch**: `claude/project-thread-gmg0fp` | **Date**: 2026-12-17 | **Spec**: [spec.md](spec.md)

**Input**: `specs/2657-local-stack-prod-chart/spec.md` (reviewed CLEAN, clarified). Artifacts: [research.md](research.md),
[data-model.md](data-model.md), [contracts/](contracts/), [quickstart.md](quickstart.md).

## Summary

`mise run local-stack` stops installing a second deployment of the chart. It installs `ci/prod.yaml`
(the values `kube-prod-e2e` installs) plus one overlay (`ci/overlays/local.yaml`, the five groups of
FR-002), with daemons as StatefulSet pods that enroll over mTLS, CloudNativePG as the database, and every
PVC bound to a subdirectory of the host data directory by chart-rendered `PersistentVolume`s
(`hostData.bindClaims`, default off). The script generates the CA, link certificate and Postgres
credentials once into `<data>/secrets/` (so a recreated cluster keeps the daemons' identities),
installs the release in two steps only when no orchestrator is running (orchestrator first, then
enrollment tokens minted over the client API with the owner's one-time link, then the daemons), and
keeps its current commands, ports and summary. The `local-stack-kind` job and `local-stack-kind-live.sh`
are removed; the `kube-prod-e2e` job becomes a matrix of shards (`prod`, `local`, `upgrade`) that
together carry every inventory row, guarded by a registry test. An existing sidecar-layout data
directory is carried over by `up` itself (milestone M2): copy the daemons' and orchestrator's
directories into the new layout, move the database by logical dump from a copy and restore into
CloudNativePG as the `app` role, verify, and keep the old directories untouched until an opt-in removal command. Every copy, digest, dump and
restore runs as a Job in the kind cluster (helpers mount old paths read-only; the restore and row-delete Jobs mount only `migration/` read-only), never in `$CONTAINER_RT run`; a failed migration deletes the new cluster so the previous script still works.

**(The first proof below FAILED; see D7 for the built fallback. The first thing milestone M1 did was prove that CloudNativePG starts on a kept host directory
(L10, FR-006)**: [Proof procedure](#first-proof-cloudnativepg-on-a-kept-data-directory).
Nothing else in M1 was built before its result was known.)

## Technical Context

**Language/Version**: Bash (the scripts; `set -euo pipefail`, POSIX tools plus `kubectl`, `helm`, `kind`,
`openssl`), Node 24 ESM (`scripts/local-stack-*.mjs`, already pinned globally in `mise.toml`), Helm 4.3.2
templates, GitHub Actions YAML. Rust: none planned. Bugs the first real pod-mode e2e finds in
`crates/micold-daemon` or `micold-core` (enrollment, link) are fixed test-first in the crate that owns
them and listed in the PR.

**Primary Dependencies**: `deploy/helm/micold` (chart), CloudNativePG operator at the version
`scripts/install-kube-tools.sh cloudnative-pg` pins (`CLOUDNATIVE_PG_VERSION`), kind v0.33.0, kubectl
1.37.2, Postgres `postgres:18.7-alpine3.24` (the chart's `postgres.image`, used only by the migration's helper Jobs).

**Storage**: host data directory (`MICOLD_LOCAL_DATA_DIR`) bound into the kind node at
`/var/micold-local` (`deploy/kind/local.yaml`, unchanged); in the cluster, PostgreSQL by CloudNativePG
and file volumes of the daemon pods and the orchestrator.

**Testing**: shell suites under `scripts/tests/` (stub `docker`, `kind`, `kubectl`, `helm`), the chart
render test, the kind e2e shards of `kube-prod-e2e` (CI only: this cloud container has no kind or docker),
`scripts/chart-check.sh` (helm lint, kubeconform).

**Target Platform**: Linux and macOS laptops (kind, docker or podman); CI Linux amd64.

**Project Type**: deployment tooling (chart, scripts, CI) with docs; no application code.

**Performance Goals**: first `up` on a warm image cache 300 s (SC-004); reuse `up` at most 70 percent of a fresh one (SC-006);
each e2e shard at most 25 minutes, target 20 (SC-008).

**Constraints**: chart changes additive and default off for production (A3); no generated secret
value in argv, Helm values, env or logs (FR-004, SC-007); the old data directories are never
modified or removed by `up`, `down` or the migration (FR-022); no other runtime than pods (Principle IV).

**Scale/Scope**: 1 to 8 daemons, one node. About 2 milestones: M1 the topology, persistence and one e2e; M2 the migration and its e2e.

## Constitution Check

*GATE: passes before research and again after design (re-read after research.md and contracts).*

- [x] **I. Test-First**: each milestone's task order is failing test, then change (see Milestones). The chart
  test (S1, with negative cases that must fail), the script suites (S2, S5), the inventory registry test and the
  e2e rows are written before the code they check. The CloudNativePG proof is itself a test written first and run first.
- [x] **II. Multi-Session Support**: no session state changes. The flock keeps one run at a time; sessions
  and tabs keep sharing one orchestrator; a deleted daemon pod leaves the others running (L07 checks it).
  Migration keeps every session id, title and record (M4).
- [x] **III. Worktree Integration**: worktrees are carried over with their files, uncommitted changes
  included, at the same absolute path (daemon directory mounted at `/var/lib/micold-daemon` in both
  topologies: [research R9](research.md#r9-daemon-directories-keep-their-absolute-paths)); L06 and M4 create and use worktrees.
- [x] **IV. Kubernetes Runtime, User-Owned Data**: the stack becomes more kubernetes (daemons are pods, the
  database is the operator's). State stays in the cluster's volumes, which are host directories the user owns;
  nothing leaves the machine. The migration's copy, digest, dump (a temporary Postgres on a copy) and restore run as Jobs in the kind
  cluster on the data mount ([R7](research.md#r7-the-database-moves-by-a-logical-dump-taken-from-a-copy)); no container sandbox runtime and no database server
  outside the cluster is introduced. `reset`'s existing container helper is not extended and not used by the migration or by `remove-old-layout`.
- [x] **V. TypeScript + React Native Client, Rust Core**: no client or core change planned. The enrollment
  helper is a Node script like the probes; a Rust CLI for it was rejected ([R3](research.md#r3-enrollment-tokens-are-minted-over-the-client-api)).
- [x] **VI. Linux Daemons, Web Client Reach**: the web client, its image and sign-in URL are unchanged;
  daemons are Linux pods; no browser-visible difference except one new `?link=` after a migration (spec, Edge Cases).
- [x] **VII. Documentation First-Class**: FR-018 docs ship in the same milestone as the behaviour
  (M1 topology, data layout, single e2e; M2 migration, opt-in removal); the docs job must pass.
- [x] **VIII. Reusable UI Component Foundation**: not applicable, no UI.

## Project Structure

### Documentation (this feature)

```text
specs/2657-local-stack-prod-chart/
├── spec.md
├── plan.md              # this file
├── research.md          # decisions and rejected alternatives (R1..R15)
├── data-model.md        # host layout, Secrets, migration record, values keys, inventory registry
├── quickstart.md        # how a developer and a maintainer verify it
├── contracts/
│   ├── cli.md                 # up/down/reset/remove-old-layout, env, exit codes, summary
│   ├── chart-values.md        # overlay, chart additions, the allowed-differences list
│   ├── data-layout-migration.md  # directories, phases, digests, verification, failure and resume
│   └── e2e-inventory.md       # every row to its shard, script and check line
├── checklists/requirements.md
└── tasks.md             # the tasks unit
```

### Source Code (repository root)

```text
deploy/helm/micold/
├── templates/hostdata-volumes.yaml      # NEW: PersistentVolumes of the bound claims (hostData.bindClaims)
├── templates/{_helpers.tpl,deployment.yaml,cnpg-cluster.yaml}   # EDIT: persistent helper, data volume, CNPG bootstrap secret
├── values.yaml, values.schema.json      # EDIT: hostData.bindClaims, cloudnativepg.bootstrap.secret (default off)
├── ci/prod.yaml                         # EDIT: + daemons.enroll.tokenSecret (renders nothing at count 0)
├── ci/overlays/local.yaml               # NEW: the five groups of FR-002 and nothing else (replaces ci/local.yaml)
├── ci/local-sidecar.yaml                # RENAME of the old ci/local.yaml: the previous release's values (fixture, until #2492 M5b)
├── ci/local-fakes.yaml                  # unchanged (group (b))
└── README.md                            # EDIT
deploy/e2e/previous-local-stack/         # NEW (M2): the previous script (last commit before M1), verbatim but for two lines, as the fixture of FR-025, M1, M8
scripts/
├── local-stack-kind.sh                  # REWRITE: pod topology (M1), migration hook (M2)
├── lib/local-stack-secrets.sh           # NEW: CA, link certificate, Postgres credentials, Secrets
├── lib/local-stack-migrate.sh           # NEW (M2): detect, preflight, quiesce, copy, dump, restore, verify, record, remove
├── lib/local-stack-migrate-jobs.yaml    # NEW (M2): the helper Job templates (digest, space, copy, copy-pg, dump, clean-pg, restore, remove); names only are substituted
├── local-stack-enroll.mjs               # NEW: mint tokens over the client API, print the Secret manifest on stdout
├── local-stack-verify.mjs               # NEW (M2): lists equal, daemons online
├── local-stack.sh, local-stack-{doctor,probe,session-probe,link}.sh   # EDIT: address daemon pods; dispatch remove-old-layout
├── e2e-kind-prod.sh                     # EDIT: shard `prod`: rows P1..P8 as named checks, shared helpers
├── e2e-kind-local.sh                    # NEW: shard `local` (L01..L15), ported from local-stack-kind-live.sh
├── e2e-kind-upgrade.sh                  # NEW (M2): shard `upgrade` (M1..M9)
├── e2e-kind-cnpg-persist.sh             # NEW (M1, first): the proof; kept as L10's database-level check
├── e2e-inventory.txt                    # NEW: row, shard, description (the registry)
├── local-stack-kind-live.sh             # DELETE (M1)
└── tests/                               # chart-local, local-stack-kind, -doctor, -session-probe, -probe, e2e-inventory (NEW),
                                         # local-stack-migrate (NEW, S5), ci-complete-verdict, e2e-images, classify-change
.github/workflows/ci.yml                 # EDIT: delete local-stack-kind; kube-prod-e2e becomes a matrix; ci-complete
.gitattributes, mise.toml, docs/…        # EDIT: micold-kube classification, task descriptions and tools, docs (FR-018)
```

**Structure Decision**: no new crate or package. The chart gains one template and three default-off values;
the local stack stays one script (`local-stack-kind.sh`) with two sourced libraries so the migration
is testable apart from the cluster and the duplication budget holds. The e2e becomes three scripts behind one job.

## Design

Decisions and rejected alternatives are in [research.md](research.md); the exact interfaces in
[contracts/](contracts/). The shape:

1. **Values layering (FR-001, FR-002)**: `helm upgrade --install micold deploy/helm/micold -f ci/prod.yaml
   -f ci/overlays/local.yaml [-f ci/local-fakes.yaml] --set daemons.count=N --set daemons.enroll.caSha256=<sha>
   [--set daemons.demo=true]`. No values source besides these (`--set` carries only the daemon count, the public
   CA fingerprint and the demo switch; every other group lives in the overlay). `ci/prod.yaml` is not
   split. Its e2e-only lines are in five places, each handled ([R6](research.md#r6-the-overlay-clears-access-and-does-not-split-the-production-values)): `image.tag`
   (group (a), overlay `local`), `capabilityChecks: false` (install-time: `--set capabilityChecks=true`), `link.service.type: NodePort` (kept, as production renders it),
   `orchestrator.auth.*` and `gateway.*` (group (c), cleared by the overlay).
2. **Binding claims to host directories (FR-006)**: with `hostData.path` set and `hostData.bindClaims=true`,
   `templates/hostdata-volumes.yaml` renders one `PersistentVolume` (hostPath, `Retain`, class `micold-hostdata`,
   `claimRef` to the claim it serves) for the orchestrator's `micold-data`, for each `daemon-micold-daemon-<i>`
   and for the database claim `micold-db-1`. The claims stay the chart's own (`volumeClaimTemplates`,
   `pvc.yaml`, CloudNativePG `storage`); the overlay only gives them the class name. Directories: `orchestrator-pvc/`,
   `daemon-pvc-<i>/`, `dumps/`, plus `secrets/` and `migration/` (no `cnpg/`: D7): none is a path of the old layout (FR-006).
3. **Secrets (FR-004)**: `lib/local-stack-secrets.sh` creates once, `0600` in a `0700` directory:
   `secrets/ca.{key,crt}` (10 years), `secrets/link.{key,crt}` (397 days, renewed when under 30 days remain, never
   the CA), `secrets/db-password`. Every run applies the Secrets `micold-ca`, `micold-link-tls`, the CloudNativePG
   bootstrap Secret and `micold-daemon-tokens` from these files through stdin or `--from-file` (no value in argv).
   A CA that survives cluster recreation is what keeps every daemon certificate valid (US2.3).
4. **Install order (FR-004, A4, Edge Cases)**: if the release's orchestrator is Ready (a reuse), one
   `helm upgrade --wait` with `daemons.count=N`, after tokens exist for any daemon the orchestrator does
   not list as certificate-enrolled. If not (new cluster, cluster recreation, first run), install with
   `daemons.count=0` and wait, port-forward the API, `local-stack-enroll.mjs` signs in with the local link, asks
   `daemon_details` and mints one token bound to `local-<i>` for each daemon not enrolled, prints a Secret manifest
   to the pipe `kubectl apply -f -`, then `helm upgrade --wait` with `daemons.count=N`. The token Secret always
   exists (placeholder values for enrolled ordinals) because the StatefulSet mounts it and a spent token is harmless.
   A daemon the database lists as enrolled whose volume lacks its certificate is reported by name with the revoke
   step, never silently re-enrolled.
5. **Database (FR-005, FR-006)**: the CloudNativePG operator manifest comes from `install-kube-tools.sh cloudnative-pg`
   (checksum-verified), applied server-side, awaited; a fetch failure prints which manifest and what to do before any
   kept cluster is touched (FR-019). The claim is bound to `cnpg/` as in point 2 and the proof decides the rest of the
   database wiring (see the proof).
6. **Access (FR-009, FR-010)**: unchanged contract: port-forward `deployment/micold-orchestrator` 8730 and `service/micold-web`
   8731, one-time `?link=` URL from `local-stack-link.sh`, one `claude auth login` command per daemon, now
   `kubectl exec -it pod/micold-daemon-<i> -c daemon -- claude auth login`.
   **BUG-2925**: replaced. `deploy/kind/local.yaml` publishes `127.0.0.1:<API>` and `:<web>` to NodePorts 30730 and
   30731; chart values `web.service.nodePort` and `orchestrator.api.nodePort`/`relayPort` (off by default) render the
   NodePort Services and the relay container (`micold-daemon relay`); the script starts no forward and returns. Edge
   cases: the kept cluster holds the ports, so the in-use check runs only before `kind create` and before a stopped
   node is started; a cluster without the mappings is refused. SC-012: `local-stack-kind.test.sh` and L07. See [BUG-2925](bugs/BUG-2925.md).
7. **Images (FR-008)**: unchanged builds and `kind load` of `micold-orchestrator`, `micold-daemon`, `micold-web`
   (+ `micold-fake-github` with fakes) as `:local`; the node check stays; the daemon image runs in the pods' `daemon`
   and `enroll` containers (`daemons.image`, `image.pullPolicy: Never`). A reuse restarts `deployment` and
   `statefulset` so new images run.
8. **Old layout (FR-013)**: M1 detects it before any change and refuses with the message of
   [contracts/cli.md](contracts/cli.md) (no file changed); M2 replaces the refusal with the migration of
   [contracts/data-layout-migration.md](contracts/data-layout-migration.md): helpers are Jobs in the new cluster (created at `quiesced`), the restore runs as `app`, and any failure
   after the old cluster was deleted deletes the new `micold-local` again (the data directory stays) because the previous script reuses a cluster of that name (FR-026).
9. **One e2e (FR-014, FR-016)**: [contracts/e2e-inventory.md](contracts/e2e-inventory.md). Three shards of
   `kube-prod-e2e` each on its own cluster (see D1 for why not one), registry test, `ci-complete` updated.

## First proof: CloudNativePG on a kept data directory

The spec's Clarification Q1 records that starting CloudNativePG on an existing `PGDATA` is not documented. The
first milestone's first task writes and runs this proof; no other M1 work is built on the answer before it.
It runs in CI only (kind and docker are absent here): `scripts/e2e-kind-cnpg-persist.sh`, a temporary shard
`proof` of `kube-prod-e2e` (removed when the `local` shard's L10 carries the same assertion, which stays), pushed in a
draft PR labelled `run-e2e` as M1's first commit so its result arrives before the rest is written.

Ladder, each rung a named check printing `proof: <rung> ok|FAILED <why>`; the script stops at the first rung that
answers the question and always prints what it observed (job log of the initdb Job, operator log, `ls` of the directory):

1. **P-write**: kind cluster with the `deploy/kind/local.yaml` mount, operator installed, the three chart
   additions applied by hand (a `PersistentVolume` on `/var/micold-local/cnpg` with `claimRef`, class `micold-hostdata`),
   a `Cluster` named `micold-db`, one instance, class `micold-hostdata`. Expect `pgdata/PG_VERSION` in the host
   directory. Write a marker row as the `app` user.
2. **P-recreate (the crux)**: delete the `Cluster`, its PVC and PV, then the kind cluster; keep the host directory; create a new cluster and
   the same objects. Observe whether the operator (a) starts Postgres on the kept `pgdata` (marker present), (b)
   runs `initdb` against the non-empty directory and fails (Job error; data untouched), or (c) empties it. Copy the
   directory before the rung so (c) is detectable and the CI scratch directory is disposable.
3. **P-adopt (only if 2 is (b))**: pre-create the claim as the operator would have (`cnpg.io/cluster`, `cnpg.io/instanceName`,
   `cnpg.io/pvcRole: PG_DATA`, `cnpg.io/nodeSerial: "1"`, `cnpg.io/pvcStatus: ready`, `spec.volumeName` to the PV) before the
   `Cluster`, and see whether the operator adopts it and starts on it. This is a hypothesis about the operator's
   reconciliation of existing claims; it is the first workaround tried, nothing about it is documented.
4. **P-password**: whichever rung passed, connect as `app` with the password kept in `secrets/db-password`
   (bootstrap Secret with `bootstrap.initdb.secret`, so the operator does not draw a new random one on the new
   cluster); fail if the kept role has a different password.
5. **P-uri**: the orchestrator's database URL (`<cluster>-app` Secret key `uri`) must name the same password on the new cluster.

Outcomes the unit acts on:

- **Passes at P-write..P-password**: record the rung that worked and the exact extra chart values it needs (`cloudnativepg.bootstrap.secret`,
  the PVC annotations if rung 3) in `research.md` R1 and the chart contract, then continue M1.
- **Fails after one diagnose-and-retry per rung** (one change of the variable the log points at, no more):
  the unit does not build on it. It writes the escalation (category: an owner decision on an assumption the spec
  made) with the evidence (log excerpts, what the operator did) and these options, `(Recommended)` first:
  - **(b) Logical dump at `down`/stop, restore at `up`** (spec option b): keeps CloudNativePG and the production topology; loses any
    change made after the last dump if the cluster is deleted without `down` or a clean stop. Plan mitigation if chosen: dump on every
    script stop, on `down`, and by a chart-external `CronJob` of the local overlay every 10 minutes; the
    loss window is then 10 minutes. This is the recommended option because it keeps the owner's topology and bounds the loss.
  - **(c) The chart's built-in Postgres stays for the local stack** (spec option c): no data risk, the data stays a host
    directory as today; contradicts the owner's "CloudNativePG" decision and drops FR-005.
  - Neither is accepted silently (spec).

## Milestones

Two milestones, one PR and one CI run (with `run-e2e`) each. Within each, tasks run test-first in the order given;
the tasks unit turns these into task IDs. Autopilot units cannot run kind here: every e2e result comes from CI.

### M1: the production topology, persistence and the one e2e

Merging M1 leaves main with the new topology and the old layout refused with a message (no file changed), until M2 merges; the
two ship back to back.

Order (each item is red first):
1. **Proof** (above): script, temporary `proof` shard, PR draft with `run-e2e`. Wait for its CI result. Gate: pass, or escalate.
2. **Chart tests first**: rewrite `scripts/tests/chart-local.test.sh` (S1) to render `prod.yaml` and `prod.yaml + overlay`
   and fail on any difference outside the list in [contracts/chart-values.md](contracts/chart-values.md), with negative cases
   (overlay plus `--set daemons.mode=sidecar`, `--set state.mode=file`, `--set resources.limits.cpu=1` and a changed probe each must fail the check);
   extend `scripts/chart-check.sh` to lint and kubeconform the overlays over `prod.yaml`; add the schema keys.
3. **Chart**: `hostData.bindClaims`, `templates/hostdata-volumes.yaml`, the helper and data-volume edits, CloudNativePG bootstrap Secret (from the proof),
   `ci/overlays/local.yaml`, `ci/local-sidecar.yaml` rename, `ci/prod.yaml` addition. Production render is byte-identical except the explicit list (a test).
4. **Script suites first, then the script**: `local-stack-kind.test.sh` (S2) stubs updated to pod topology: layout directories, secrets modes and persistence
   across runs, `helm` arguments (the values sources, no secret value in argv), two-step versus one-step install, enrollment calls, old-layout refusal,
   foreign-directory refusal, cluster reuse and data-mount refusal, stopped node, `down`/`reset`, ephemeral, count 0 and 9 refused with exit 2,
   CloudNativePG fetch failure message. Then `local-stack-kind.sh`, `lib/local-stack-secrets.sh`, `local-stack-enroll.mjs`.
5. **Probes and doctor**: `local-stack-doctor.sh`, `local-stack-session-probe.sh` and their suites (S3, doctor and session-probe tests) address daemon pods; same checks.
6. **e2e**: `e2e-inventory.txt` and `scripts/tests/e2e-inventory.test.sh` (a row without a `check: <ID>` fails) first; then `e2e-kind-local.sh` (L01..L14 in pod form),
   `e2e-kind-prod.sh` row naming (P1..P8), the CI matrix, deletion of `local-stack-kind` and `local-stack-kind-live.sh`, `ci-complete`, `ci-complete-verdict.sh` and its test,
   `e2e-images.test.sh`, `classify-change.test.sh`, `.gitattributes`.
7. **Docs** (FR-018) and the PR description's list of removed assertions (FR-017): every sidecar-only assertion removed, with its reason.

Regression the M1 e2e catches: a daemon volume not persisted, a CA regenerated on a rerun, the data directory not mounted (SC-003, `e2e-kind-local.sh` seeded-breakage checks, B1 to B3 in the inventory contract).

### M2: carrying an existing stack over

Order:
1. **S5 first**: `scripts/tests/local-stack-migrate.test.sh` (stub tools, temporary directories) covering every case of row S5, red, including: every helper manifest mounts the data directory only `readOnly` at `/old` (the restore and row-delete Jobs mount only `migration/` `readOnly`) and writes only through `subPath`; the stub runtime records no `run`;
   the restore Job connects as `app` and, with the row-delete Job, runs in namespace `micold` (not `micold-migrate`) with the Secret mounted from its own namespace; the `copy-pg` Job leaves `pgdata-copy` and `migration/` writable by UID 70, and the restored-ownership check holds (proves R8's unverified claim); the restore Job reads `dump.sql` as UID 70; a rerun and `verified` delete the prior restore and row-delete Jobs by label (both covered); after a failure at each phase from `quiesced` on the stub `kind` records `delete cluster micold-local` before the exit and none for a `preflight` failure.
2. **Library**: `lib/local-stack-migrate.sh` in the phase order of the contract, `up` calls it where M1 refused; `remove-old-layout` command and mise task.
3. **Fixture**: `deploy/e2e/previous-local-stack/` (the previous `local-stack-kind.sh` from the commit **before M1** (`baa38dce044c85f902e99282cf25a3299aa47402`, the last commit touching the script on origin/main, #2617; re-pinned and recorded in the fixture's README
   if main changes the script before M1 branches), byte for byte except two lines: `ROOT=` (the new location) and the values file `ci/local.yaml` to `ci/local-sidecar.yaml`), with a test that diffs the fixture against
   `git show <pinned commit>:scripts/local-stack-kind.sh` and fails on anything else ([R12](research.md#r12-the-previous-release-is-a-verbatim-fixture) names the same two lines; the job uses `fetch-depth: 0`).
4. **e2e**: `e2e-kind-upgrade.sh` (M1..M9), registry rows, shard in the matrix.
5. **Docs**: user-guide migration section, removal command, `docs/development/kube-e2e.md`.

## Test strategy (which layer tests which requirement)

| Requirement | Layer |
|---|---|
| FR-001, FR-002, SC-001 | chart render test S1 (`chart-local.test.sh`) with exact key lists and negative cases; `chart-check.sh` over the overlays |
| FR-003, FR-012 | S1 (daemon StatefulSet, `daemons.resources` on daemon containers only), L03, L05 |
| FR-004, FR-005, FR-019, SC-007 | S2 (argv, order, messages, fetch failure), shard `prod` P4 scan and the local release scan (L15) |
| SC-004 | shard `local` L01: `up` with default settings, stdin closed, to the summary within 300 s on the warm cache, then both daemons `online` and the printed link signing in (L02's probe) |
| FR-006, FR-007, SC-005, SC-006 | S2 (layout, modes, reuse, mount check) and shard `local` L07..L12, proof first |
| FR-008, FR-009, FR-010, FR-011 | S2, S3, doctor and session-probe suites; shard `local` L02, L04, L06 |
| FR-013, FR-020..FR-027, SC-009..SC-011 | S5 (`local-stack-migrate.test.sh`), shard `upgrade` M1..M9 |
| FR-014, FR-015, FR-016, FR-017, SC-002, SC-003, SC-008 | the registry test, shards `prod`, `local`, `upgrade`; `e2e-images.test.sh`, `ci-complete-verdict.test.sh` |
| FR-018 | docs job (links, axe, `local-stack-docs.test.sh`) |
| Quickstart §B visual pass | none: no browser-visible change (Principle VI) |
| Core unit, client, geometry | none unless a pod-path bug is found, then test-first in its crate |

## Functional requirements to sections

| FR | Where |
|---|---|
| FR-001, FR-002 | Design 1; contracts/chart-values.md |
| FR-003 | Design 4, 6; contracts/cli.md (count) |
| FR-004 | Design 3, 4; data-model.md (Secrets) |
| FR-005 | Design 5 |
| FR-006 | Design 2; data-model.md (layout); proof |
| FR-007 | contracts/cli.md (kept behaviour table) |
| FR-008 | Design 7 |
| FR-009, FR-010 | Design 6; contracts/cli.md (summary) |
| FR-011 | M1 item 5 |
| FR-012 | contracts/chart-values.md (resources are production's) |
| FR-013 | Design 8; contracts/data-layout-migration.md (detection) |
| FR-014, FR-015, FR-016, FR-017 | contracts/e2e-inventory.md; D1 below |
| FR-018 | M1 item 7, M2 item 5 |
| FR-019 | Design 5; S2 |
| FR-020..FR-024 | contracts/data-layout-migration.md |
| FR-025 | M2 items 3, 4; contracts/e2e-inventory.md |
| FR-026, FR-027 | contracts/data-layout-migration.md (failure, removal) |

## Risks and spec deviations

- **D1 (FR-016, "production and local checks share one cluster")**: not met; the plan runs `prod` and `local` as two shards on two
  clusters. Reason: SC-008 bounds every shard at 25 minutes and today's two jobs have timeouts of 35 and 40 minutes, so one cluster
  cannot carry both; the local rows delete and recreate the cluster (L09 to L12) and the production rows need Envoy Gateway and the fake identity
  provider that the local release must not have. What is shared: the images (`e2e-images`), the operator manifests, the harness
  helpers, one chart and one values file (FR-001). The spec text is amended on this branch (agent-resolved from the CI timeout evidence, ledger D1): FR-016 and Clarifications Q2 now read "one chart, one values file, the same images, manifests and harness helpers; one cluster per shard".
- **D2 (FR-002 groups)**: `orchestrator.api.bindAll=false` (production's `true` refuses to start without a sign-in provider) is listed in group
  (c) access, and `daemons.enroll.caSha256` (a public fingerprint, install-time) and `daemons.enroll.tokenSecret` (added to `ci/prod.yaml`, renders
  nothing at count 0) are production-side wiring present in both renders of the test. The chart test lists them explicitly.
- **R1 Pod mode has never been e2e-tested end to end** (spec Background): the first CI run of M1 may find defects in the chart (enrollment
  listener certificate names, init container order) or the daemon. Budget: M1 allows fixes in them, test-first, listed in the PR.
- **R2 Timing is estimated, not measured**: no kind here. The matrix is data (`e2e-inventory.txt`, one shard column), the
  guard checks each row is in exactly one shard, and moving a row is an edit of that file. Rule: after M1's and M2's first CI runs record each shard's wall time in the ledger; a
  shard above 20 minutes loses rows (`local`: L09..L12 and B1..B3 to a new shard `local-lifecycle`; `upgrade`: M3(b), M3(c) and M6..M8 to `upgrade-b`, as [e2e-inventory.md, Timing](contracts/e2e-inventory.md#timing-sc-008-first-estimate-and-rule)); no timeout is raised.
- **R3 Between M1 and M2** an old-layout directory is refused (untouched), which would break an existing local stack if M1 merged alone. See D3.
- **D3 (FR-013, FR-020; orchestrator decision, ledger D6)**: M1 and M2 land together. M2 is built stacked on M1; M1's PR is not merged until M2's PR is green; then both merge back to back, so `main` never refuses an existing local stack. FR-013 is satisfied by M2, not M1.
- **R4 Host tools**: `openssl` and `node` become prerequisites of `mise run local-stack` (node is already a global mise tool; openssl is checked with the other tools and the message names it).

- **D7 (FR-006, Q1; owner decided 2026-12-17 (dump at down, restore at up), built on the recommended option (b))**: the First proof FAILED after its one
  diagnose-and-retry (P-write ok with the directory pre-created writable by UID 26; P-recreate (c): the new Cluster renames the kept
  `pgdata` to `pgdata_<time>` and runs `initdb`; P-adopt: an owned, labelled, annotated claim re-attaches and the pod runs but the Cluster
  never gets a primary; logs `/tmp/scratch-2657/proof2.log`, `proof3.log`). Built: the database claim is NOT bound to the host (kind's
  default class; it persists while the cluster does); `down` writes `<data>/dumps/app-<UTC time>-host.dump` (`pg_dump -Fc` through `kubectl exec`
  on the primary, written to a temp name and renamed) before deleting the cluster, and so does the INT/TERM path; a chart CronJob
  `hostData.dump.enabled` (default off, on in the overlay) writes the same every 10 minutes and keeps the newest 6; `up` on a cluster it
  just created restores the newest dump: install with `daemons.count=0`, scale the orchestrator to 0, `pg_restore --clean --if-exists
  --no-owner --no-acl --role=app` as the postgres user through `kubectl exec -i` (no password in argv), scale it back, then enrollment.
  No `bootstrap.secret`, no `secrets/db-password`, no `cnpg/` directory. M2's migration restores the old dump the same way (to adapt).
- **R5 (D7)**: the dump covers changes up to the last dump: loss window 10 minutes after an unplanned loss, 0 after `down`.

## Complexity Tracking

| Violation | Why Needed | Simpler Alternative Rejected Because |
|---|---|---|
| Three e2e shards and three scripts behind one job | FR-014 wants one job; SC-008 bounds each shard at 25 minutes | One serial job would run 45+ minutes; a longer timeout is forbidden (spec SC-008) |
| New chart template for PersistentVolumes | FR-006 needs the chart's own claims bound to host directories | A hostPath override of each volume forks the StatefulSet from production (rejected by FR-002 (d)); kind's default provisioner names directories by random claim UID so they do not survive cluster recreation |
| A tests-only stop hook in the script (`MICOLD_LOCAL_MIGRATE_STOP_AFTER`, `MICOLD_LOCAL_FREE_KB`) | M6 and M8 interrupt at each phase boundary and fake free space | Killing the script by timing is flaky; a real full disk cannot be arranged in CI |

**Bugfix**: 2026-12-24 — BUG-2925 Updated from bugfix patch (Design 6).
