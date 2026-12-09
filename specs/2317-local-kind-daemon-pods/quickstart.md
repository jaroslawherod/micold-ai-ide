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
   each `daemon-<i>` shows limits cpu 4, memory 6Gi, requests 500m, 512Mi; `orchestrator` shows none (US3-3, US3-4).
5. Sign in on `daemon-0` only, then `mise run doctor`: `daemon-1` is named as not signed in (US4-2).
6. Ctrl+C, then `MICOLD_LOCAL_DAEMONS=3 mise run local-stack`: three containers, `local-2` online;
   `local-0` still signed in (US2-1, US4-3). Then `MICOLD_LOCAL_DAEMONS=1`: one container, `local-1`
   and `local-2` offline, their directories kept (edge case).
7. `MICOLD_LOCAL_DAEMONS=0 mise run local-stack`: exits 2 at once naming `1 to 8`; no cluster change (US2-3).

CI runs steps 1 to 3 in the `local-stack-kind` job (`scripts/local-stack-kind-live.sh`), and the
`tokens` suite (three bounded daemons) in `e2e-kind`.
