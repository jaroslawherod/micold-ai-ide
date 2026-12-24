# Contract: `mise run local-stack` and its commands

Entry: `scripts/local-stack.sh [up|down|reset|remove-old-layout]` (kind mode, the default; `MICOLD_LOCAL_MODE=process` unchanged), which runs
`scripts/local-stack-kind.sh`. mise tasks: `local-stack`, `local-stack-link`, `local-stack-down`, `local-stack-doctor`, `local-stack-reset`, and new `local-stack-remove-old-layout`.

## Environment (unchanged unless marked)

`MICOLD_LOCAL_API_PORT` (8730), `MICOLD_LOCAL_WEB_PORT` (8731), `MICOLD_LOCAL_DATA_DIR`, `MICOLD_LOCAL_DEMO=1`, `MICOLD_LOCAL_FAKES=1`,
`MICOLD_LOCAL_DAEMONS` (1 to 8, default 2; anything else, `0` and `9` included, exits 2 before any change), `MICOLD_LOCAL_EPHEMERAL=1`, `MICOLD_LOCAL_KEEP` ignored, `MICOLD_CONTAINER_RUNTIME`, `MICOLD_E2E_PREBUILT=1`.

Tests only (M2): `MICOLD_LOCAL_MIGRATE_STOP_AFTER=<phase>` exits 75 right after that phase is recorded; `MICOLD_LOCAL_FREE_KB=<n>` replaces the measured free space.

## Kept behaviour (FR-007)

| Behaviour | Where tested |
|---|---|
| flock `${XDG_RUNTIME_DIR:-/tmp}/micold-local.lock` first; a second run exits 1 and changes nothing | S2 |
| tools and runtime check; names the missing tool; new: `openssl` (and `node`) | S2 |
| cluster `micold-local` created from `deploy/kind/local.yaml` with the data mount, kept on exit unless `MICOLD_LOCAL_EPHEMERAL=1` | S2, L01, L12 |
| reuse: `reusing cluster micold-local`; refuses a cluster without the data mount naming `local-stack-down` (exit 1, no change); starts a stopped node | S2, L08, L09, B3 |
| images built or prebuilt, `kind load`ed as `:local`, checked on the node, `pullPolicy: Never` | S2 |
| `down`: start a stopped node (BUG-2925), write a database dump into `<data>/dumps/`, delete the cluster, keep the data directory, exit 0 with no cluster; `reset`: also remove the data directory without `sudo`, exit 0 with nothing there | S2, L11 |
| a reuse restarts `deployment` and `statefulset` so new images run | S2, L08 |

## `up` order

1. parse, flock, tools; `DAEMONS` validated (exit 2).
2. data directory created `0700`; classify ([data-model.md](../data-model.md)): `empty` or `new`: continue; `old`: M1 refuses (below), M2 migrates (phases `preflight` to `dumped` create the cluster of step 4 themselves, in the new topology; `restored` to `verified` run inside steps 4 to 7; a failure deletes that cluster: [contract](data-layout-migration.md#failure-fr-026)); `both`: M2 resumes or finishes; `foreign`: refuse.
3. new-layout directories created (`dumps`, `orchestrator-pvc`, `daemon-pvc-<i>`, `secrets`), `layout` written; secrets generated if absent, link certificate renewed if needed.
4. cluster create or reuse (mount check, stopped node), images, node image check.
5. CloudNativePG operator: manifest through `scripts/install-kube-tools.sh cloudnative-pg` if missing, `kubectl apply --server-side`, wait for `cnpg-controller-manager`.
   A fetch or apply failure prints `local-stack: cannot get the CloudNativePG manifest (<url>): <reason>; check the network and run it again, or run scripts/install-kube-tools.sh cloudnative-pg` and exits 1 before any change to a kept cluster (FR-019).
6. namespace, Secrets from `secrets/`, fake GitHub (fakes), then the install of [chart-values.md](chart-values.md): one step on a reuse, two steps otherwise
   ([plan Design 4](../plan.md#design)). A failure prints pods, `describe` and the last logs before anything is torn down and exits 1; a rerun continues from the kept state.
7. reuse: `rollout restart` and `rollout status` of the Deployment and the StatefulSet.
8. ~~port-forward `deployment/micold-orchestrator` to `API_PORT:8730` and `service/micold-web` to `WEB_PORT:8731`.~~ (BUG-2925) No forward: the cluster publishes `API_PORT` and `WEB_PORT`.
9. summary, then ~~wait; Ctrl+C (INT or TERM) stops the forwards and keeps the cluster; `wait -n` ending a forward stops it~~ exit 0 and keep the cluster; with `MICOLD_LOCAL_EPHEMERAL=1` wait, and Ctrl+C (INT or TERM) deletes it (BUG-2925).

Port checks (BUG-2925): a port in use exits 1 before `kind create` or before a stopped node is started; a kept cluster whose node does not publish `127.0.0.1:API_PORT` to 30730 and `127.0.0.1:WEB_PORT` to 30731 exits 1 naming `mise run local-stack-down`, with no change.

## Old layout in M1 (replaced in M2)

`old` or `both`: exit 1 before step 3, no file written or removed, stderr:
`local-stack: <data> holds a sidecar-layout local stack (postgres/, orchestrator/, daemon-<i>/). This release does not carry it over yet; run the previous commit's script on it.`
`foreign` (any other non-empty directory without `layout`): `local-stack: <data> is not a local-stack data directory (found: <first entries>); choose another MICOLD_LOCAL_DATA_DIR.` exit 1, no change.

## Summary lines (kept shapes, new contents)

```text
local-stack: orchestrator ws://127.0.0.1:<api>/api/ws
local-stack: data          <data>
local-stack: web client    http://127.0.0.1:<web>/?link=<one-time token>  (open this to sign in: one-time, ten minutes; mise run local-stack-link prints another; …)
local-stack: sign in      kubectl --context kind-micold-local -n micold exec -it pod/micold-daemon-<i> -c daemon -- claude auth login   (local-<i>, once; kept in <data>/daemon-pvc-<i>)
```

One `sign in` line per daemon (FR-010). M2 adds, when a migration ran: `local-stack: carried over from the sidecar layout (verified); the old directories are untouched: <list>; mise run local-stack-remove-old-layout frees their disk (the previous script can no longer start them after that)`, and one `left untouched: daemon-<i> (its count is above MICOLD_LOCAL_DAEMONS)` or `new (no old directory): local-<i>` line per extra or missing daemon (FR-024).

## `remove-old-layout` (M2, FR-027)

`scripts/local-stack.sh remove-old-layout [--yes]`, under the same flock. Without `--yes`: print the paths it would remove, the sizes, and `after this the previous script can no longer start the old stack`,
exit 2, delete nothing. With `--yes`: requires `migration/state` = `verified` (else `local-stack: the migration is not verified (<state>); nothing removed`, exit 1); removes `postgres/`, `postgres-password`, `orchestrator/`, `daemon-<i>/`
(when the host `rm` fails on a foreign owner it runs a `remove` Job in the running cluster, through `subPath` mounts of exactly those paths; with no cluster it prints the paths left and the `sudo rm -rf` for them and exits 1; no `$CONTAINER_RT run`); touches no new-layout path; exit 0 when none remain. `up`, `down`, `reset` never call it. It requires `verified` and compares nothing else ([contract](data-layout-migration.md#removal-fr-027)).

## Exit codes

0 success or nothing to do; 1 failure (refusal, a failed check, a failed install, a failed migration check); 2 usage or an invalid `MICOLD_LOCAL_DAEMONS`, or `remove-old-layout` without `--yes`; 75 only the tests-only stop after a phase; 130 INT/TERM.
