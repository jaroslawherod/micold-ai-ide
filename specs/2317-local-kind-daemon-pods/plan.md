# Implementation Plan: Local kind stack runs 2 daemons with bounded resources (interim step)

**Branch**: `feat/2317_local-kind-stack-run-2-daemons-each-in-its-own-pod` | **Date**: 2026-12-09 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/2317-local-kind-daemon-pods/spec.md`

## Summary

The daemons stay sidecars of the orchestrator pod. The chart already renders `daemons.count`
sidecars, each with its own seed, data volume, `HOME` and `/tmp` (`ci/tokens.yaml` runs three), and
doctor already checks every `daemon-*` container ([research.md](research.md) R1). So the change is:

1. **Chart**: a new `daemons.resources` value (requests 500m / 512Mi, limits `"4"` / 6Gi) rendered into
   every `daemon-<i>` container and no other, with a schema; `ci/local.yaml` sets `daemons.count: 2`;
   the demo seed goes to `seed-0` only (R5, R6).
2. **`scripts/local-stack-kind.sh`**: reads and validates `MICOLD_LOCAL_DAEMONS` (default 2, 1..8)
   before anything else, creates `daemon-0..N-1` in the data directory, installs with
   `--set daemons.count=N`, and prints one sign-in command per daemon (R2, R3, R4, R8).
3. **Probes**: the session probe picks `local-0` explicitly; the live CI script requires 2 registered
   daemons and data in `daemon-1/` (R9).
4. **Tests** first for each of the above (chart, stub, doctor), then **docs**.

Separate daemon pods, enrollment and RBAC are out of scope (spec, *Follow-up*; ledger D1, D3).

## Technical Context

**Language/Version**: Bash 4+ (scripts), Helm chart templates (Helm 4.3.2), JSON Schema (chart
values), POSIX sh (seed script, unchanged), Node (probe, small change). No Rust or TypeScript change.

**Primary Dependencies**: kind 0.33.0, kubectl, helm, kubeconform (pinned in `mise.toml` and
`scripts/install-kube-tools.sh`); docker or podman. Nothing new.

**Storage**: the host data directory of #2071, one more `daemon-<i>/` per daemon ([data-model.md](data-model.md)).

**Testing**: `scripts/tests/chart-local.test.sh` (`helm template` + python asserts),
`scripts/tests/local-stack-kind.test.sh` (stub docker/kind/kubectl/helm recording argv),
`scripts/tests/local-stack-doctor.test.sh` (stub kubectl), `scripts/tests/local-stack-session-probe.test.sh` (stub API server), `scripts/chart-check.sh` (lint +
kubeconform over every `ci/*.yaml`, so `ci/tokens.yaml`'s bounded daemons too). Live: CI's
`local-stack-kind` job (`scripts/local-stack-kind-live.sh`) and `e2e-kind` (`tokens` suite). All run
from `mise run gate` (`scripts/tests/*.test.sh`) except the live jobs.

**Target Platform**: Linux developer hosts and CI runners (single kind node).

**Project Type**: developer tooling: Helm chart, shell scripts, docs.

**Performance Goals**: none new; startup adds one sidecar (its seed runs in series with `seed-0`, a
few seconds).

**Constraints**: chart defaults for other users unchanged except the bound on daemon sidecars
(`daemons.count` 0 by default); invalid `MICOLD_LOCAL_DAEMONS` refused before any cluster change;
nothing in the data directory deleted.

**Scale/Scope**: 1 to 8 daemons on one node; 2 by default.

## Constitution Check

| Principle | Status | How |
|---|---|---|
| I. Test-first | Pass | Every change has a failing test first: chart render asserts (count, resources, demo on seed-0, schema refusal), stub-script asserts (default/explicit/refused count, data dirs, helm argv, sign-in lines), doctor stub with two daemons, session-probe stub with `local-1` listed before `local-0`. End to end, per milestone, CI's `local-stack-kind` job (`scripts/local-stack-kind-live.sh`): M1 two daemons registered and online across restarts, M2 the running daemons' resources, M3 a 3-daemon run, M4 one sign-in line per daemon. |
| II. Multi-session | Pass | Each daemon has its own catalog, `HOME`, `/tmp` and data directory (R1); demo session ids stay unique (R5). Isolation between daemon sidecars is existing behaviour this feature does not change (the `tokens` suite already runs three); concurrent sessions on two daemons are a quickstart check. |
| III. Worktrees | Pass | Worktrees stay in each daemon's own data directory; no change to worktree handling. |
| IV. Local-first | Pass | Local dev stack only; data stays in the user's host directory; nothing leaves the machine. |
| V. Client/Rust | N/A | No client or Rust change. |
| VI. Linux / browsers | Pass | Linux only; the web client already lists any number of daemons (spec edge case). |
| VII. Docs | Pass | `docs/user-guide/web-client.md` (count, default, per-daemon sign-in, resources), `docs/development/kube-e2e.md`, chart `README.md` (`daemons.resources` row, count note), `mise.toml` `local-stack` description ("two daemons", `MICOLD_LOCAL_DAEMONS`), script header comment (FR-014). |
| VIII. UI components | N/A | No UI change. |

Post-design re-check: unchanged; no violations; Complexity Tracking empty.

## Design

### Chart (`deploy/helm/micold`)

- `values.yaml`: `daemons.resources` (contract [chart-values.md](contracts/chart-values.md)), with a
  comment: applies to the daemon sidecars only, a key set to `null` removes it.
- `values.schema.json`: `daemons.properties.resources` as in the contract (`daemons` already has
  `additionalProperties: false`, so without it the new key is refused).
- `templates/deployment.yaml`, sidecar `daemon-<i>`: `{{- with $.Values.daemons.resources }}
  resources: {{ toYaml . | nindent 12 }}{{- end }}` after `securityContext`, the same pattern the
  orchestrator container uses for `.Values.resources`.
- `templates/deployment.yaml`, init `seed-<i>`: `SEED_DEMO` only when `$.Values.daemons.demo` and
  `eq $i 0`.
- `ci/local.yaml`: `daemons.count: 2`.

### `scripts/local-stack-kind.sh`

- After the subcommand `case`, for `up` only: `DAEMONS="${MICOLD_LOCAL_DAEMONS:-2}"`; refuse unless it
  matches `^[1-8]$` (a string match, no arithmetic) (exit 2, message of [cli.md](contracts/cli.md)). Before the
  `flock`, so a refused run touches nothing.
- The data-directory loop becomes `postgres orchestrator` plus `daemon-$i` for `i` in `0..N-1`.
- `helm upgrade` gains `--set daemons.count=$DAEMONS` after `--set hostData.path=...`.
- The `sign in` line becomes a loop over `0..N-1`.
- Header comment: `MICOLD_LOCAL_DAEMONS` documented with the other variables; "a daemon sidecar"
  becomes "the daemon sidecars".

### Probes

- `scripts/local-stack-session-probe.sh`: `r.rows.find((d) => d.status === "online" && (d.name ?? d.id) === "local-0")`,
  so the project, worktree and session are on the daemon whose container (`daemon-0`) it execs into.
- `scripts/local-stack-kind-live.sh`: after the first up, wait (bounded, as the probe does) until
  `SELECT count(*) FROM daemons` is at least 2; the data-directory check covers `postgres daemon-0
  daemon-1`.

### Tests (written first, each failing before its change)

- `chart-local.test.sh`: the rows of the contract's *Chart tests* table. The existing `daemon-0`
  assertions stay; a new python block asserts per-container resources over `ci/local.yaml`,
  `ci/e2e.yaml + ci/tokens.yaml`, an override render and `--set daemons.count=3`; one asserts
  `SEED_DEMO` on `seed-0` only; one asserts the schema refusal; one asserts each `daemon-<i>`
  mounts only volume `daemon-<i>` and its `HOME` is under it.
- `local-stack-kind.test.sh`: the expected `helm upgrade` argv gains `--set daemons.count=2`; the
  default run creates `daemon-0` and `daemon-1` (0777) and prints two `sign in` lines naming
  `daemon-0` and `daemon-1`; `MICOLD_LOCAL_DAEMONS=3` installs `daemons.count=3` and creates
  `daemon-2`; empty means 2; `0`, `9`, `02`, `two` exit 2 with the message and call no stub (the
  existing `only_probe` helper) and create no data directory; a data directory holding only
  `daemon-0/` with a file in it keeps that file and gains `daemon-1/`.
- `local-stack-doctor.test.sh`: the stub lists `daemon-0` and `daemon-1`; `claude auth status` fails
  only in `daemon-1`; doctor prints `OK … daemon-0: … signed in` and `PROBLEM  daemon-1: … not signed
  in` with the `-c daemon-1 -- claude auth login` command, and exits 1.
- `local-stack-session-probe.test.sh`: the stub's `list_daemons` returns two online daemons,
  `{id: "local-1", name: "local-1"}` first, then `{id: "local-0", name: "local-0"}`; the test asserts
  the probe's requests (`list_providers`, `add_project`) name `local-0`. It fails against today's
  first-online pick.

### Docs

- `docs/user-guide/web-client.md`: the table row "One daemon" becomes two daemons (`local-0`,
  `local-1`), `MICOLD_LOCAL_DAEMONS` (1 to 8, kind mode only), each daemon's limits and how to change
  them (`daemons.resources` in a values file), sign in once per daemon (`-c daemon-<i>`).
- `docs/development/kube-e2e.md`: the local stack's 2 daemons and `daemons.resources` on every
  sidecar, including the `tokens` suite's three.
- `deploy/helm/micold/README.md`: a `daemons.resources` row; `daemons.count` note (`ci/local.yaml`: 2).
- `mise.toml` `local-stack` description: "two daemons (`MICOLD_LOCAL_DAEMONS`)".

## Project Structure

### Documentation (this feature)

```text
specs/2317-local-kind-daemon-pods/
├── spec.md
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── chart-values.md
│   └── cli.md
└── tasks.md             # next: speckit-tasks
```

### Source Code (repository root)

```text
deploy/helm/micold/
├── values.yaml                    # daemons.resources
├── values.schema.json             # daemons.resources schema
├── ci/local.yaml                  # daemons.count: 2
├── templates/deployment.yaml      # sidecar resources; SEED_DEMO on seed-0 only
└── README.md
scripts/
├── local-stack-kind.sh            # MICOLD_LOCAL_DAEMONS, data dirs, --set daemons.count, sign-in lines
├── local-stack-session-probe.sh   # pick local-0
├── local-stack-kind-live.sh       # 2 daemons registered, daemon-1 data
└── tests/
    ├── chart-local.test.sh
    ├── local-stack-kind.test.sh
    ├── local-stack-session-probe.test.sh
    └── local-stack-doctor.test.sh
docs/user-guide/web-client.md
docs/development/kube-e2e.md
mise.toml                          # local-stack description
```

**Structure Decision**: Chart, scripts and their shell tests, as in #2071; no crate is touched.

## Complexity Tracking

None.
