# Research: The local stack runs the production chart

Each decision lists what was rejected and why. "Unverified" marks a claim about software behaviour
that neither this repository nor the documents reachable from this session confirm; the milestone
that depends on it proves it first.

Facts read from the repository (paths checked in this session):

- `deploy/helm/micold/templates/daemon-statefulset.yaml`: pod mode is a StatefulSet `<release>-daemon` with `volumeClaimTemplates` named `daemon`
  (PVC `daemon-micold-daemon-<i>`), an init container `seed` that rewrites `daemon.toml` on every start (name `local-<ordinal>`),
  an init container `enroll` that skips when `$dir/enrollment/ca.crt` exists, and the token Secret mounted from `daemons.enroll.tokenSecret`
  (key `token-<ordinal>`; the volume is not optional, so the Secret must exist). The daemon directory is `/var/lib/micold-daemon`.
- `_helpers.tpl` `micold.daemonDir`: in sidecar mode with `hostData.path` the daemon directory is also `/var/lib/micold-daemon`.
- `templates/cnpg-cluster.yaml`: a `Cluster` `<release>-db` with `storage.size`/`storageClass` only; `helm.sh/resource-policy: keep`. The orchestrator reads
  the URL from Secret `<cluster>-app` key `uri`.
- `crates/micold-core/src/orchestrator/enroll.rs`: the orchestrator redeems only tokens it issued; `create` refuses a `bound_daemon_id` that is already
  enrolled (`DaemonEnrolled`); tokens live 300 to 86400 seconds (3600 default). `crates/micold-core/src/client_api/messages.rs`: `create_enrollment_token`
  (Owner only) with `bound_daemon_id`; answered by `enrollment_token_created`.
- `scripts/local-stack-signin.mjs`: `signIn(api)` redeems a one-time local link (an Owner) and returns the access token; the probes already depend on it.
- `scripts/e2e-kind.sh` (pod shard) installs `ci/pod-mode.yaml` with `daemons.count=0`, noting that a daemon pod needs a token minted over the client API.
  So no e2e starts a daemon pod today (spec Background).

## R1. CloudNativePG on a kept data directory

**Result (T002): the proof FAILED; built on fallback (b), owner decided 2026-12-17 (dump at down, restore at up).** P-write ok (host directory pre-created writable by UID 26).
P-recreate (c): a new Cluster's `initdb` bootstrap runs `pg_controldata` on the kept directory, renames it to `pgdata_<time>` and initialises a fresh `pgdata`.
P-adopt: a PVC owned by the Cluster (ownerReference), labelled and annotated re-attaches and the pod runs, but the Cluster never gets a primary
("DB not available", startup probe failing). Logs: `/tmp/scratch-2657/proof2.log`, `proof3.log`. Built: logical dump in `<data>/dumps/` at `down` and by a
10 minute CronJob, restored at `up` on a fresh cluster (plan D7). The text below is the superseded first plan.

**Decision**: bind the database claim to `<data>/cnpg` with a static `PersistentVolume`; prove, as M1's first task, that a recreated `Cluster` on it starts
on the kept `pgdata` ([plan, First proof](plan.md#first-proof-cloudnativepg-on-a-kept-data-directory)); supply the application password through the bootstrap
Secret so a new cluster does not draw a random one. Rungs, in order: plain claim; claim pre-created with the operator's own labels and annotations
(`cnpg.io/pvcStatus: ready`, unverified that the operator adopts such a claim); bootstrap Secret for the password.

**Why**: FR-006 requires the database to survive cluster recreation (L10). CloudNativePG's documented bootstraps are `initdb`, `recovery`, `pg_basebackup`
(Clarification Q1); none says "start on an existing `PGDATA`". The outcome is observable, so it is proven rather than assumed.

**Rejected as the first choice**: (b) a logical dump at `down` and restore at `up` (loses data when the cluster is deleted without `down`); (c) the chart's
built-in Postgres (contradicts the owner's decision). Both stay as the escalation options if the proof fails, with (b) recommended.
Also rejected: `bootstrap.recovery` from a base backup in the host directory (needs an object store or a barman volume; heavier than the dump).

## R2. How claims reach host directories

**Decision**: chart template `hostdata-volumes.yaml` renders static `PersistentVolume`s with `hostPath`, `persistentVolumeReclaimPolicy: Retain`,
`storageClassName: micold-hostdata` and a `claimRef` to the claim each one serves, when `hostData.path` and `hostData.bindClaims` are set.
The overlay gives the claims the class name through the chart's existing `storageClass` values (`state.persistence`, `daemons.storage`, `cloudnativepg.storage`).

**Why**: FR-006 and FR-002 (d): the PVCs are the chart's own (StatefulSet claim templates, CloudNativePG storage), only their binding changes; the StatefulSet
is the production one. A static PV with a class name and a `claimRef` binds without a `StorageClass` object.

**Rejected**: (1) `hostPath` volumes in place of the claims, as today's sidecar mode: forks the StatefulSet from production, so the local pod
would not be the deployed pod. (2) kind's default provisioner (local-path): it names directories by the claim's random UID, so a recreated cluster cannot find them again.
(3) `nodePath`-style local PVs with node affinity: kind has one node, the affinity adds nothing.

## R3. Enrollment tokens are minted over the client API

**Decision**: `scripts/local-stack-enroll.mjs <api-port> <ordinals…>` signs in with the one-time local link (`signIn` of `local-stack-signin.mjs`), calls `daemon_details`
to learn which `local-<i>` already have a certificate, sends `create_enrollment_token` with `bound_daemon_id: local-<i>` and a one-hour TTL for the others,
and prints a Secret manifest (`micold-daemon-tokens`, `token-<i>`) on stdout for `kubectl apply -f -`. Token values never reach argv, files or logs.

**Why**: A4 says the token is minted through the orchestrator's enrollment API with the owner's link, as Settings > Daemons does; the probes already do the same sign-in
and need `node`, which `mise.toml` pins globally. No Rust change.

**Rejected**: (1) a new offline `micold-daemon orchestrator auth enroll-token` CLI like `auth local-link`: `EnrollmentService::create` needs the CA and an owner, so the CLI
would load CA files and the store; new Rust and its tests for a script's convenience. Revisit only if node on the host proves a problem. (2) Inserting token rows into the database:
bypasses the service's audit and hashing.

## R4. Install order: orchestrator first, daemons second

**Decision**: when no orchestrator is Ready, `helm upgrade --install --wait` with `daemons.count=0`, then mint, then `helm upgrade --wait` with `daemons.count=N`. When one is
Ready (reuse), mint missing tokens first, then one `helm upgrade --wait`.

**Why**: the release `--wait` blocks on daemon pods that cannot enroll without a token that only a running orchestrator can mint (spec, Edge Cases). Deterministic and no retry timing.

**Rejected**: (1) `--wait=false` and polling: the enroll init container fails until the token exists and the kubelet backs off up to five minutes; slow and flaky. (2) a pre-install Job that mints:
the Job needs the orchestrator, the same cycle. (3) `daemons.count` stepping per ordinal: more upgrades, same result.

## R5. Generated secrets live in the data directory

**Decision**: `<data>/secrets/` (`0700`, files `0600`): CA key and certificate, link key and certificate, the database password. Kubernetes Secrets are rebuilt from them on every run.

**Why**: a lost CA orphans every daemon certificate and the orchestrator's enrollment records (spec US2). The old script kept the Postgres password beside the data for the same reason.

**Rejected**: secrets only in the cluster (lost with the cluster); a keychain (platform-specific, outside the "data directory is the state" model). CA lifetime 10 years; link certificate 397 days and
renewed when under 30 days remain, since the orchestrator reads it only at start (`values.yaml` comment) and a rerun restarts the workloads anyway.

## R6. The overlay clears access and does not split the production values

**Decision**: `ci/prod.yaml` stays the single production values file (A2 considered a split; not needed). The overlay sets `orchestrator.auth.secret: ""`,
`orchestrator.auth.config: ""`, `orchestrator.api.bindAll: false`, `gateway.enabled: false` (and `gateway.backendTrafficPolicy.enabled: false`).

**Why**: the e2e-only lines of `ci/prod.yaml` are in exactly five places, each handled:
`image.tag: e2e` and `image.pullPolicy: Never` (group (a): the overlay sets `image.tag: local`; `pullPolicy` stays `Never`, kind loads the images);
`capabilityChecks: false` (install-time, not a difference: the script passes `--set capabilityChecks=true` as `e2e-kind-prod.sh` does, the CRDs are installed);
`link.service.type: NodePort` (kept as production renders it: nothing outside the cluster dials the link Service, the daemon pods use its in-cluster name, and keeping it makes `link.service.type` a negative control of the chart test, not an allowed difference);
`orchestrator.auth.*` (fake identity provider URLs, the `micold.e2e.test` host in `callback_url`) and `gateway.*` (host, `parentRefs`), both the access group (c). Helm merges maps, so keys set to empty strings override. `bindAll: true` makes the orchestrator refuse to start without a sign-in provider (`values.yaml`
comment), so local access, by port-forward to the pod's loopback, needs it `false`. Verified at implementation by the chart test, not here (helm is not installed in this container).

**Rejected**: a `ci/prod-base.yaml` split with an e2e layer: two files for production values, which FR-001 forbids ("one production values file").

## R7. The database moves by a logical dump taken from a copy

**Decision**: copy `postgres/` to `migration/pgdata-copy/`, start Postgres on the copy in a one-shot helper pod (a `Job` in the new kind cluster), `pg_dump` the application database, delete the copy; restore the dump into
the CloudNativePG database as the `app` role while the orchestrator is scaled to zero.

**Why**: the built-in Postgres is `postgres:18.7-alpine3.24` (UID 70); the CloudNativePG image's major version and ownership need not match (spec A7, Edge Cases), and a physical copy cannot be adopted
by the operator (R1). A dump is version-independent. FR-022: starting Postgres on `postgres/` itself writes to it, so it starts on the copy.

**Rejected**: copying `postgres/` into `cnpg/` (version and ownership coupling, the R1 uncertainty); a restore with `pg_restore` custom format (a plain SQL dump restores through the pod's `psql`
with no extra client, and is readable in a failure). **Helpers run in the cluster, not in `$CONTAINER_RT run`**: Constitution IV forbids a container sandbox runtime and a database server outside the cluster, and a Job with a `hostPath` volume on `/var/micold-local`
(the kind mount of the data directory, unchanged) reaches the same files. The Jobs use `postgres.image` (busybox tools and the Postgres binaries in one image), run as root for the copy and digests (foreign UIDs) and as UID 70 for Postgres, mount the old paths read-only (the restore and row-delete Jobs mount only `migration/` read-only)
and write only through `subPath` mounts of new-layout directories ([contract, Helpers](contracts/data-layout-migration.md#helpers-run-in-the-cluster-constitution-iv)). Cost: the new cluster must exist before the first copy, so `quiesced` creates it.
**Rejected**: `$CONTAINER_RT run` helpers (the `reset` path's pre-existing pattern; copying it would add a container-runtime dependency to a feature whose point is to remove one); a Complexity Tracking row to keep them, since the in-cluster form costs only one image load and an earlier cluster creation.
The restore connects as `app`, not as the `postgres` superuser of the database pod: with `--no-owner` the restored objects belong to the connecting role, and the orchestrator connects as `app`.

## R8. The old directories are mounted read-only, the old cluster is deleted after quiescing

**Decision**: quiesce means scale the old `deployment` and `statefulset` to zero (graceful stop of Postgres and the orchestrator), then `kind delete cluster` (a stopped
node is deleted without starting it) and create the new `micold-local` on the same data mount; the digests are taken there. Copies, digests and the dump read the old paths through a `readOnly` mount of the data directory in helper Jobs. Any failure after that point deletes the new cluster again (the previous script reuses a cluster named `micold-local`, so a pod-topology one must not remain).

**Why**: "stopping the old workloads is allowed, deleting, renaming or rewriting the old directories is not" (FR-022). Deleting the cluster is undone by the previous script exactly as it
undoes today's `down`: it recreates a cluster on the kept data directory (#2071 US2). Starting a stopped node would start the old pods and write to the files before the digests (M5, cases (b), (c)).

**Unverified**: that `DROP SCHEMA public CASCADE; CREATE SCHEMA public;` succeeds as `app` on CloudNativePG (database owner, so `CREATE SCHEMA` should make `app` the schema owner) and that every restored object is then owned by `app`. The M2 restored-ownership check (`pg_class`, `pg_namespace`) proves it; if it fails the plan falls back to `--no-owner` into an empty `app` database created by CloudNativePG bootstrap without the drop.

**Rejected**: reuse the old cluster and `helm upgrade` over the old release (mixed release, sidecar objects to prune, the previous script's undo no longer clean); `helm uninstall` (also removes the
old Secret holding the password, which the previous script recreates, but gains nothing over deleting the cluster).

## R9. Daemon directories keep their absolute paths

**Decision**: copy `daemon-<i>/` to `daemon-pvc-<i>/` with `cp -a` as root in the helper; no path rewriting.

**Why**: both topologies mount the daemon directory at `/var/lib/micold-daemon` (the helper `micold.daemonDir` in sidecar mode with `hostData.path`; `$dir` in the StatefulSet). So `projects.json`,
the worktrees' `.git` files, Claude Code's per-path transcript directories under `home/.claude/projects/` and `daemon.toml`'s paths stay valid. The pods' UID is 65532 in both (`micold.podSecurityContext`), so `cp -a` keeps
ownership. The seed init container rewrites `daemon.toml` (new `[orchestrator]` table) and never touches `projects.json`, `home/` or `repos/`.

**Rejected**: a path-rewriting migration; it would touch `.git` files, transcripts and sessions, and its failure modes are the data loss the owner forbade.
**Unverified**: that the orchestrator accepts a daemon id registered by a socket link now announcing itself with a certificate for the same id. The row M4 checks it; if it refuses, the migration deletes only the carried `daemons` row of that id in the new database before the daemons enroll (never in the old one).

## R10. The inventory is a registry the e2e reports against

**Decision**: `scripts/e2e-inventory.txt` lists `<ID> <shard> <description>`. Every shard script prints `check: <ID> ok` (or `check: <ID> skip <reason>` for P3), and `scripts/tests/e2e-inventory.test.sh`
fails when an ID has no `check_row <ID>`/`row <ID>` call in the shard's script, appears in two shards, or the workflow matrix has a shard the file does not. At the end of each shard the script itself compares the
printed `check:` lines with the registry's rows for it and fails on a missing one (a run that skipped a row cannot pass).

**Rejected**: only a log grep in CI (not testable offline, and a changed output format would silently pass).

## R11. Shards

**Decision**: `kube-prod-e2e` becomes a matrix of `prod` (P1..P8: the current script, one cluster with Envoy Gateway), `local` (S1..S4 as a prelude, L01..L15, B1..B3, FR-015's
pod delete inside L07), `upgrade` (S5, M1..M9). Each `needs: [classify, e2e-images]`, `timeout-minutes: 25`, the gating of both old jobs.

**Why**: SC-008. See the plan's D1 and R2 for the deviation from FR-016 and the rebalancing rule.

## R12. The previous release is a verbatim fixture

**Decision**: M2 commits `deploy/e2e/previous-local-stack/local-stack-kind.sh` (the previous script, byte for byte but for the two lines the move needs: `ROOT=` (the script now sits at `deploy/e2e/previous-local-stack/`) and the values file `ci/local.yaml` renamed `ci/local-sidecar.yaml`) and uses `ci/local-sidecar.yaml`
(the old `ci/local.yaml`) and `ci/local-fakes.yaml` with the current chart, which still renders sidecar mode (A8, #2492 M5b removes it). A test pins the fixture to `git show <commit>:scripts/local-stack-kind.sh` with `<commit>` the last commit of that script **before M1** (`baa38dce044c85f902e99282cf25a3299aa47402` (#2617); re-pinned and recorded in the fixture README if main changes the script first) and fails on any difference outside those two lines (the job checks out the full history).

**Why**: FR-025: the old layout MUST come from the previous release, not an imitation. M8 needs the previous script to start the old stack on the old data.

**Rejected**: seeding the old layout by hand-written directories (an imitation); installing an old chart from the registry (none is published for the local stack).

## R13. Migration record and phases

**Decision**: `<data>/migration/state` holds one phase word written by write-to-temp then `mv` (atomic); phases `preflight`, `quiesced`, `copied`, `dumped`, `restored`, `enrolled`,
`verified` in order; a phase's work is repeatable from its start (it clears its own partial output first); `verified` is terminal and the only phase that permits the opt-in removal.
Detail: [contracts/data-layout-migration.md](contracts/data-layout-migration.md).

**Rejected**: a record in the database (it does not exist before the restore and is replaced by it); one marker file per phase (a torn state is possible between two writes).

## R14. The opt-in removal command

**Decision**: `scripts/local-stack.sh remove-old-layout [--yes]` and `mise run local-stack-remove-old-layout`. Without `--yes` it prints what it would delete and that the previous script can no longer start the old
stack, then exits 2 without deleting. With `--yes` it requires `migration/state` = `verified` and nothing else (no digest or presence comparison: `verified` already compared them), then removes only `postgres/`,
`postgres-password`, `orchestrator/`, `daemon-<i>/`, and `migration/pgdata-copy` if any.

**Why**: FR-027 (a command of its own, never part of `up`, `down`, `reset`; says so before removing). A flag instead of a prompt keeps it scriptable for the e2e (M9) and safe when stdin is not a terminal.

## R15. Seeded breakages (SC-003) are negative controls

**Decision**: shard `local` ends with checks B1 (a daemon's volume emptied before a cluster recreation: the daemon-state assertion must fail), B2 (the CA regenerated: the "online without a new
enrollment" assertion must fail), B3 (a cluster without the data mount: the script refuses). Each runs the same assertion function the earlier rows use and expects it to fail.

**Why**: SC-003 asks that the merged e2e fails at a named check for each; proving the assertion is not vacuous is the testable form, and it needs no breakage switch in the product script.

**Rejected**: a `testing.breakage`-style switch in the script (more product surface to test); running the whole shard once per breakage (3x the time).
