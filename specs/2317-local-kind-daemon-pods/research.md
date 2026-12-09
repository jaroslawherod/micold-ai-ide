# Research: Local kind stack runs 2 daemons with bounded resources (#2317)

The Technical Context had no NEEDS CLARIFICATION; each entry below is a design choice read from the
code as it stands on `main`.

## R1. What already supports N daemons

- **Decision**: Reuse the chart's existing per-index rendering; change only the count, the resources
  and the scripts around it.
- **Rationale**: `templates/deployment.yaml` already renders, for `i` in `until daemons.count`, an init
  container `seed-<i>` (`SEED_NAME=local-<i>`), a sidecar `daemon-<i>` with its own `HOME`
  (`<daemonDir>/home`), its own `/tmp` (`tmp-daemon-<i>`, so two endpoints never clash, #2126 M7) and
  its own data volume `daemon-<i>` (a `hostPath` `/var/micold-local/daemon-<i>` with `hostData.path`,
  a subdirectory of the data PVC when persistent, else an `emptyDir`). `ci/tokens.yaml` already runs 3.
  `scripts/local-stack-doctor.sh` already loops over every `daemon-*` container of the Deployment.
  FR-003, FR-004 (chart side), FR-005 and FR-012 are therefore met by the chart and doctor as they
  are; the work is tests that prove it for 2, and the scripts that hard-code `daemon-0`.
- **Alternatives**: A separate daemon Deployment/StatefulSet: out of scope (spec, *Follow-up*; D1, D3).

## R2. Where the count is set

- **Decision**: `ci/local.yaml` sets `daemons.count: 2`; `scripts/local-stack-kind.sh` always passes
  `--set daemons.count=$N` with `N` from `MICOLD_LOCAL_DAEMONS` (empty or unset: 2).
- **Rationale**: The chart test of `ci/local.yaml` (FR-010) then renders the local stack's real
  default, and the script's explicit `--set` makes the count it validated the count installed,
  whatever the values file says. The chart's own default (`daemons.count: 0`) stays: other chart users
  (production, `ci/e2e.yaml`) run no sidecar daemons.
- **Alternatives**: Only `--set` when the variable is set: two places hold the default (script and
  values file) and the stub test cannot see which count was installed.

## R3. Validating `MICOLD_LOCAL_DAEMONS`

- **Decision**: Accept `^[1-9][0-9]*$` with a value of at most 8; refuse anything else with exit 2
  and `local-stack: MICOLD_LOCAL_DAEMONS=<v> is not a whole number from 1 to 8`, right after the
  subcommand check and before the lock, the tool checks and the data directory (FR-002). `down` and
  `reset` ignore the variable.
- **Rationale**: 8 is `daemons.count`'s `maximum` in `values.schema.json`; a value the chart would
  refuse after `kind create`, the image builds and the loads is refused up front. The spec's FR-002
  and US2-3 name the 1..8 range (amended at plan, D4). Exit 2 matches the script's other usage error
  (an unknown subcommand). Leading zeros (`02`) are refused so that the count printed and installed is
  the string given.
- **Alternatives**: Raise the schema maximum: no need is known, and each daemon requests 500m/512Mi.

## R4. Per-daemon data directories on the host

- **Decision**: The script creates `daemon-0` .. `daemon-<N-1>` (mode 0777) beside `postgres` and
  `orchestrator`, with the existing `mkdir -p` loop; it never removes a `daemon-<i>` with `i >= N`.
- **Rationale**: The `hostPath` volumes use `type: Directory`, which fails the pod when the directory
  is missing; `mkdir -p` keeps an existing `daemon-0` (sign-in, catalog) as it is (US1-4, edge cases).
  Lowering the count leaves the extra directory on disk (edge case: nothing is deleted).

## R5. The demo seed with more than one daemon

- **Decision**: `SEED_DEMO=1` goes to `seed-0` only; `seed-<i>` for `i >= 1` seeds an empty catalog.
  FR-006 amended (D5).
- **Rationale**: `files/seed-catalog.sh` writes the demo sessions with fixed ids
  (`6f1c2a54-…-000000000001`, `…002`), and the orchestrator's `sessions` table keys sessions by
  `(tenant_id, id)` (`crates/micold-daemon/migrations/postgres/0001_orchestrator_schema.sql`): a
  second daemon announcing the same ids would collide with daemon 0's. The demo is tests only
  (BUG-2093); `scripts/local-stack-probe.sh` looks for the first id, which stays on daemon 0.
- **Alternatives**: Per-index session ids in the seed: changes the seed's contract, and the demo
  project's path is the same in every container, so its project id may collide as well; a second demo
  project buys no test coverage.

## R6. `daemons.resources`

- **Decision**: `values.yaml`:
  ```yaml
  daemons:
    resources:
      requests: {cpu: 500m, memory: 512Mi}
      limits: {cpu: "4", memory: 6Gi}
  ```
  rendered with `toYaml` under `resources:` in every `daemon-<i>` container only; not in `seed-<i>`,
  the orchestrator, `test-daemon` or the web container (FR-007, FR-008).
  The schema gives `daemons.resources` the shape of a container's `ResourceRequirements`: an object
  with optional `requests` and `limits`, each an object whose values are a string or a number (a
  Kubernetes quantity), `additionalProperties: false` at the `resources` level.
- **Rationale**: Values are D2. Helm merges a user's `daemons.resources.limits.cpu` into the default
  map key by key, so FR-010's "values given replace the defaults" is checked per key set; to drop a
  key a user sets it to `null` (Helm's documented way), noted in the chart README. Init containers are
  left unbounded: they run before the sidecars, so they do not compete with them, and the pod's
  effective request is the larger of the init maximum and the sum of the sidecars. kubeconform
  (`scripts/chart-check.sh`, every `ci/*.yaml`) validates the rendered quantities.
- **Alternatives**: Bounding the seed containers too: FR-007 says no other container. A quantity
  pattern in the schema: kubeconform already rejects a malformed quantity in the rendered manifest.

## R7. CI capacity

- **Decision**: No change to CI runners.
- **Rationale**: Requests are what scheduling reserves: `ci/tokens.yaml` asks 3 x 500m = 1.5 CPU and
  1.5 GiB for its daemons, and the local stack 1 CPU and 1 GiB, on a 4-CPU, 16 GiB runner node beside
  Postgres and the orchestrator (no requests). Limits are a ceiling (spec, *Assumptions*).

## R8. Sign-in hints

- **Decision**: The start-up summary prints one `sign in` line per daemon, `daemon-0` .. `daemon-<N-1>`,
  each `kubectl --context kind-micold-local -n micold exec -it deployment/micold-orchestrator -c
  daemon-<i> -- claude auth login`, the command doctor already prints (FR-011).
- **Rationale**: One command form in the summary, doctor and the user guide (which already shows
  `claude auth login`); today's summary uses `-- claude` then `/login`, a second form for the same act.

## R9. Probes that assume `daemon-0`

- **Decision**: `scripts/local-stack-session-probe.sh` picks the online daemon named `local-0`, not
  the first online one, because it `kubectl exec`s into container `daemon-0` to read the session's
  worktree. `scripts/local-stack-kind-live.sh` requires at least 2 rows in `daemons` after the first
  up, and files in `daemon-1/` as well as `daemon-0/` (SC-001 and US1-3 in CI's `local-stack-kind` job).
- **Rationale**: With two online daemons the list order is not defined; a probe that added its
  project to `local-1` would look for the worktree in the wrong container.

## R10. Process mode

- **Decision**: `MICOLD_LOCAL_MODE=process` (`scripts/local-stack.sh`) keeps one daemon.
- **Rationale**: The issue and spec are about the kind stack; `MICOLD_LOCAL_DAEMONS` is read only by
  `scripts/local-stack-kind.sh`. The user guide says so.
