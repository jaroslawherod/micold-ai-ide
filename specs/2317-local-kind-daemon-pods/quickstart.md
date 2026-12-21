# Quickstart: validate #2317

## Without a cluster (any machine with helm and python3-yaml)

```bash
scripts/tests/chart-local.test.sh        # daemons.count 2 in ci/local.yaml, daemons.resources rendered and asserted
scripts/tests/local-stack-kind.test.sh   # MICOLD_LOCAL_DAEMONS default, values, refusals, data dirs, helm argv, sign-in lines
scripts/tests/local-stack-doctor.test.sh # two daemons, one not signed in: named
mise run chart-check                     # helm lint + kubeconform on every ci/*.yaml
```

Expected: every line `ok`, exit 0. See [contracts/chart-values.md](contracts/chart-values.md) and
[contracts/cli.md](contracts/cli.md) for what each asserts.

## With kind (Linux, docker or podman)

1. `mise run local-stack`. Expected: two `sign in` lines (`daemon-0`, `daemon-1`);
   `kubectl --context kind-micold-local -n micold get deploy micold-orchestrator -o jsonpath='{.spec.template.spec.containers[*].name}'`
   lists `orchestrator daemon-0 daemon-1`.
2. Open the printed web client URL: `local-0` and `local-1` are online (US1-2).
3. `ls <data>`: `daemon-0/` and `daemon-1/` (US1-3).
4. `kubectl --context kind-micold-local -n micold get pod -l app.kubernetes.io/component=orchestrator -o jsonpath='{range .items[0].spec.containers[*]}{.name} {.resources}{"\n"}{end}'`:
   each `daemon-<i>` shows limits cpu 4, memory 8Gi, requests 500m, 512Mi; `orchestrator` shows none (US3-3, US3-4).
5. Sign in on `daemon-0` only, then `mise run doctor`: `daemon-1` is named as not signed in (US4-2).
6. Ctrl+C, then `MICOLD_LOCAL_DAEMONS=3 mise run local-stack`: three containers, `local-2` online;
   `local-0` still signed in (US2-1, US4-3). Then `MICOLD_LOCAL_DAEMONS=1`: one container, `local-1`
   and `local-2` offline, their directories kept (edge case).
7. `MICOLD_LOCAL_DAEMONS=0 mise run local-stack`: exits 2 at once naming `1 to 8`; no cluster change (US2-3).

CI runs steps 1 to 3 in the `local-stack-kind` job (`scripts/local-stack-kind-live.sh`), and the
`tokens` suite (three bounded daemons) in `e2e-kind`.

## Results (T034, 2026-12-13, main at 39f71e1c0)

*Without a cluster*, on the close unit's host (no docker or podman, no PyYAML):

| Check | Result |
|---|---|
| `scripts/tests/local-stack-kind.test.sh` | 69 ok, exit 0 |
| `scripts/tests/local-stack-doctor.test.sh` | 6 ok, exit 0 (daemon-1 named as not signed in) |
| `mise run chart-check` | ok, 13 values sets; chart-daemon-pods 14 checks passed |
| `scripts/tests/chart-local.test.sh` | not runnable here: needs python3-yaml; green in CI (below) |

*With kind*: not runnable on this host (no container runtime). CI's `local stack on kind (linux)` job
on PR #2495 ([run 49104567727](https://github.com/jaroslawherod/micold-ai-ide/actions/runs/49104567727/job/151050211051))
covers steps 1 to 3 and the sign-in half of 5: `chart-local` asserts daemon-0 and daemon-1 bounded by
the default `daemons.resources` (step 4's values, rendered), and the live run logs
`local-0 and local-1 are online` and `the start-up summary has a sign-in line for daemon-0 and
daemon-1`. The `tokens` suite of `orchestrator end to end on kind` passed with three bounded
daemons. The live run also covers the first half of step 6: `MICOLD_LOCAL_DAEMONS=3` runs
`orchestrator daemon-0 daemon-1 daemon-2` and creates `daemon-2/` (T025). Step 5 (doctor against a
live pod), the `MICOLD_LOCAL_DAEMONS=1` half of step 6 and step 7 are covered by the scripted suites
above (`MICOLD_LOCAL_DAEMONS` 1 and the refused values `0`, `9`, `02`, `-1`, `two`, `1.5`), not by a
live run.

| Criterion | Evidence |
|---|---|
| SC-001 (two daemons online by default) | CI live run: `local-0 and local-1 are online` |
| SC-002 (N daemons for `MICOLD_LOCAL_DAEMONS=N`) | `local-stack-kind.test.sh` (N = 1, 2, 3: `daemons.count` and data directories); CI live run (T025): N = 3 gives `orchestrator daemon-0 daemon-1 daemon-2` and `daemon-2/` (#2489, [job](https://github.com/jaroslawherod/micold-ai-ide/actions/runs/49097947236/job/151030090700)) |
| SC-003 (4 CPU, 8Gi per daemon, #2420) | `chart-local` in CI, values.yaml `daemons.resources` |
| SC-004 (sign-in line and doctor per daemon) | `local-stack-kind.test.sh`, `local-stack-doctor.test.sh`, CI live run |
| SC-005 (online again after a restart) | CI live run, step *Up, probe, restart, reuse, down, reset* |
| SC-006 (FR-013 suites pass) | CI on #2495: shell suites, chart, local stack and e2e-kind jobs green |
