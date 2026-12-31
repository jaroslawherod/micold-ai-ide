# Contract: the one kind e2e (`kube-prod-e2e`) and its inventory

Spec: FR-014 to FR-017, SC-002, SC-003, SC-008. The rows are the spec's Inventory; IDs L15 and B1 to B3 are added by this plan.

## The job

`kube-prod-e2e` stays one job name (`ci-complete` needs it; `local-stack-kind` is deleted from the workflow, `needs`, the verdict script and its test, the classify test and `.gitattributes`).
A matrix `shard: [prod, local-a, local-b, local-c, local-d, upgrade-a, upgrade-b, upgrade-c]` (before T037: `[prod, local, upgrade]`) (M1 adds `prod` and `local`, M2 adds `upgrade`; M1 also has the temporary `proof` shard):

| Shard | Script | Cluster | Rows |
|---|---|---|---|
| `prod` | `scripts/e2e-kind-prod.sh` | `micold-prod` (`deploy/kind/prod.yaml`: Envoy Gateway, Gateway API, CloudNativePG) | P1..P8 |
| `local-a` (T037) | `scripts/e2e-kind-local.sh` (`MICOLD_E2E_PART=a`) | `micold-local` (the script's own cluster and data mount) | S1..S4 (prelude steps), L01..L09, L11..L14, L16, L17, B3 |
| `local-b` (T037) | `scripts/e2e-kind-local.sh` (`MICOLD_E2E_PART=b`) | `micold-local` (its own new cluster) | L10, L15, L18 (#3355), B1, B2 |
| `local-c` (BUG-2829) | `scripts/e2e-kind-local.sh` (`MICOLD_E2E_PART=c`) | `micold-local` (its own new cluster, no static daemon, a coordinator) | L20, L21 |
| `local-d` (BUG-2829) | `scripts/e2e-kind-local.sh` (`MICOLD_E2E_PART=d`) | `micold-local` (its own new cluster, no static daemon, a coordinator; apart from `local-c` for the 25 minutes) | L22..L24 |
| `upgrade-a` (M2, T037) | `scripts/e2e-kind-upgrade.sh` (`MICOLD_E2E_PART=a`) | `micold-local` (old stack, then the new one) | S5, M1..M7, M9 |
| `upgrade-b` (T037) | `scripts/e2e-kind-upgrade.sh` (`MICOLD_E2E_PART=b`) | `micold-local` (old stack with state as its start, then the new one on copies) | M3b (the cases (b) and (c) of M3) |
| `upgrade-c` (T037) | `scripts/e2e-kind-upgrade.sh` (`MICOLD_E2E_PART=c`) | `micold-local` (old stack with state as its start, then three seeded faults on copies) | M8 |

T037 (SC-008): `local` (24 to 27 min) and `upgrade` (31 to 33 min) ran over the 25 minute cap, so each is split in parts, one shard each, every shard `timeout-minutes: 25`.

Each shard: `needs: [classify, e2e-images]`, the `if` of both old jobs (not cancelled, `classify` and `e2e-images` succeeded, not docs-only, `run_e2e == 'true'`: a pull request needs the `run-e2e` label, `main` and the nightly always),
`timeout-minutes: 25`, the images from `./.github/actions/load-e2e-images`, tools installed by `scripts/install-kube-tools.sh kind kubectl helm cloudnative-pg` (prod adds `gateway-api envoy-gateway`),
its harness cases first (P8: `scripts/tests/e2e-kind-common.test.sh`; the local shard also the S1..S4 suites), failure logs uploaded as `kube-prod-e2e-logs-<shard>` (P7). No shard has a longer timeout; rows move between shards instead
([plan R2](../plan.md#risks-and-spec-deviations)).

## Reporting

A shard script prints, per row, `check: <ID> ok`, or `check: <ID> skip <reason>` (P3: `the gateway suite is T042 and waits for #1742`), or `check: <ID> FAILED <why>`. At the end it compares its printed `check:` lines with the registry rows of its shard
(`scripts/e2e-inventory.txt`) and exits non-zero naming a missing one. `scripts/tests/e2e-inventory.test.sh` (no cluster) fails when: a row of the registry has no call in its shard's script; a row is in two shards or none;
the workflow's matrix has a shard without a registry row or a registry shard without a matrix entry; `local-stack-kind` or `local-stack-kind-live.sh` exists; the spec's inventory rows (parsed from `spec.md`) are not all in the registry. Rows S5 and M1..M9 are added to the registry by M1 marked `pending M2`: the test accepts them with no script call and no matrix entry and lists them as pending; M2 (T026) removes the markers, and a test case fails on any remaining `pending M2` row.

## Rows in pod topology

| Row | Shard | Check |
|---|---|---|
| S1 | local | `chart-local.test.sh` (overlay allowed-differences) |
| S2, S3, S4 | local | `local-stack-kind.test.sh`, `local-stack-probe.test.sh`, `dockerfile-web.test.sh` |
| S5 | upgrade | `local-stack-migrate.test.sh` |
| P1..P8 | prod | as today, named; P2 through the NodePort mapping of `deploy/kind/prod.yaml` unchanged |
| L01 | local | `up` on a new cluster reaches the summary; its duration is the fresh baseline. **SC-004**: default settings (2 daemons), stdin `/dev/null` (no manual step), third-party images (operator, CloudNativePG, Postgres) pre-pulled before the timer as the warm cache; the time from script start to the summary is at most 300 s, and then both daemons are `online` with the printed `?link=` signing in (the L02 probe); over 300 s fails the row |
| L02 | local | probe: link sign-in, the demo session listed over `/api/ws`, web root 200, 120 s after helm returns |
| L03 | local | `local-0` and `local-1` listed `online` by `list_daemons`, certificate-enrolled (`daemon_details`), registered in `daemons`; with FR-015: each daemon pod went through the enrollment init container once |
| L04 | local | one sign-in command per daemon, each targeting `pod/micold-daemon-<i> -c daemon` (sidecar-specific: the target moved) |
| L05 | local | every daemon container 4 CPU / 8Gi limits and 500m / 512Mi requests; the orchestrator none (the container list differs) |
| L06 | local | the session probe against the daemon pod: every bullet of the spec's L06 with `kubectl exec pod/micold-daemon-0 -c daemon`; the "daemon restarts" step kills the daemon process of the pod's container (restart count rises, back online, stateless) |
| L07 | local | marker row, orchestrator pod deleted, ~~stack stopped (cluster kept)~~ (no process to stop, BUG-2925), database pod deleted and rolled; marker and daemons still there; ~~probe through fresh forwards on 18730/18731~~ probe on the published ports, no forward, loopback only (BUG-2925); **FR-015**: a daemon pod deleted returns under its name, online, with its volume content and without a new token |
| L08 | local | **SC-006**: `reusing cluster micold-local`; `up` at most 70 percent of L01 (the reuse ratio is asserted here, failing above 0.70); a dump under `<data>/dumps`, the daemons' under `<data>/daemon-pvc-<i>`, the orchestrator's under `<data>/orchestrator-pvc` |
| L09 | local | a stopped node: `is stopped; starting it`; probe, daemons, marker |
| L10 | local | cluster deleted, data kept: new cluster, no `reusing cluster`; probe, daemons, marker, daemon rows; **no new enrollment token used** (SC-005); the marker row and the projects come back from the dump written at `down` (restore at `up`), and a dump written by the CronJob is newer than the last 10 minutes |
| L11 | local | `down` keeps the data directory; `reset` without `sudo` removes it; `reset` with nothing exits 0 |
| L12 | local | `MICOLD_LOCAL_EPHEMERAL=1`, `MICOLD_LOCAL_DAEMONS=3`: probe; exactly the orchestrator pod, three daemon pods, the database pod and the web pod run (sidecar-specific: the container list became the pod list); `local-2` has `daemon-pvc-2`; TERM deletes the cluster |
| L13 | local | on failure pods, `describe` and every container log are printed (and uploaded) |
| L14 | local | each phase prints its duration (`phase <name> <n>s`) |
| L15 | local | the secret scan of P4 against the local release: the CA key, link key, database password and tokens appear only in Secrets (not in `helm get values`, the orchestrator environment, the pod specs or the logs); US1.4 |
| B1 | local | negative control: `daemon-pvc-0` emptied before a recreation; the daemon-state assertion used by L10 must fail |
| B2 | local | negative control: `secrets/ca.*` regenerated; the "online with no new enrollment" assertion must fail |
| B3 | local | negative control: a cluster created without the data mount; `up` must refuse naming `local-stack-down` |
| M1..M9 | upgrade | as the spec's rows; the old release is the fixture of [plan M2 item 3](../plan.md#m2-carrying-an-existing-stack-over): install through `deploy/e2e/previous-local-stack/local-stack-kind.sh` |

M3 cases: (a) the old stack running: the full run, which carries M4 to M9; (b) the old node stopped (`container stop`) and (c) the old cluster deleted each start from their own copy of the data directory made after the old
stack was quiet and run M4's comparison alone. Interruptions (M6) use `MICOLD_LOCAL_MIGRATE_STOP_AFTER` at every phase; a failed verification (M8) alters the carried copy between `copied` and `enrolled` (a file removed from
`daemon-pvc-1`, `dump.sql` changed, `MICOLD_LOCAL_FREE_KB` below the need); M8 asserts, before it runs the fixture, that **no `micold-local` cluster exists** (`kind get clusters`: the failure deleted it, [contract, Failure](data-layout-migration.md#failure-fr-026)), and, after the fixture's stack lists the M2 state, that the old digests are unchanged.

## Seeded breakage (SC-003)

B1..B3 above. Each reports `check: B<n> ok` when the control failed as required, and the shard fails when it did not.

## No row lost

The spec's rows and the checks that carry them: sidecar-specific rows (L04, L05, L06's restart bullet, L08's volumes, L12) keep their behaviour in pod form as the table says; the PR description lists every assertion removed from
`chart-local.test.sh`, `local-stack-kind.test.sh`, `local-stack-doctor.test.sh`, `local-stack-session-probe.test.sh` and the chart README, with the reason "sidecar-only" (FR-017).

## Timing (SC-008), first estimate and rule

No measurement exists in this container. The first CI runs of M1 and M2 record each shard's wall time in the ledger (`phase_times`). Rule: a shard over 20 minutes moves rows by editing the `shard` column of the registry and the script's
row list: L09..L12 and B1..B3 to a new shard `local-lifecycle` first; M3(b), M3(c) and M6..M8 to `upgrade-b` for `upgrade`. A shard over 25 minutes is a failure of the milestone, not a reason for a longer timeout.
