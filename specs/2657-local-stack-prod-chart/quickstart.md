# Quickstart: verifying the local stack on the production chart

## A. A developer, on a laptop with docker or podman

1. `mise run local-stack` (first run, empty data directory). Expect, within about 300 seconds on a warm image cache: the summary with a `web client http://127.0.0.1:8731/?link=…` URL and one
   `sign in kubectl … exec -it pod/micold-daemon-<i> -c daemon -- claude auth login` line per daemon.
2. `kubectl --context kind-micold-local -n micold get pods`: the orchestrator, `micold-daemon-0`, `micold-daemon-1`, the CloudNativePG pod `micold-db-1`, the web client. No Gateway, route or OAuth object.
3. Open the printed URL once; the Daemons screen lists `local-0` and `local-1` online. Run a printed `claude auth login` command once per daemon.
4. ~~Ctrl+C, then~~ (BUG-2925: the command has returned) `mise run local-stack` again: it says `reusing cluster micold-local`, restarts the workloads, shows the same projects and sessions and the same daemons without a new enrollment.
5. `mise run local-stack-down`, then `mise run local-stack`: a new cluster, the same projects, sessions and daemons, no token spent. `ls ~/.local/share/micold/local-stack`: `layout secrets cnpg orchestrator-pvc daemon-pvc-0 daemon-pvc-1`.
6. `mise run local-stack-reset` removes the directory (no `sudo`).
7. An older sidecar-layout stack (M2): `mise run local-stack` carries it over by itself and ends at the same summary plus a line naming the untouched old directories; `mise run local-stack-remove-old-layout` shows what it would free and, with `-- --yes`, frees it.

## B. A maintainer, reading CI

- `.github/workflows/ci.yml` has no `local-stack-kind`; `kube-prod-e2e` is a matrix of `prod`, `local` and `upgrade` (a pull request needs the `run-e2e` label for them to run; this container has no kind or docker).
- `scripts/tests/e2e-inventory.test.sh` passes: every inventory row has a `check: <ID>` line in its shard's script. Break one on purpose and it fails.
- `scripts/tests/chart-local.test.sh`: renders `prod.yaml` and `prod.yaml + overlay`; fails on a difference outside the five groups; the negative controls fail as they should.
- A shard's log ends with `check:` lines for all its rows, `phase <name> <n>s` durations and, for B1 to B3, `ok` when the control failed as required.

## C. Offline checks available in any container (no kind)

`scripts/tests/chart-local.test.sh` (needs helm), `scripts/tests/local-stack-kind.test.sh`, `local-stack-migrate.test.sh`, `e2e-inventory.test.sh`, `e2e-images.test.sh`, `ci-complete-verdict.test.sh`,
`local-stack-doctor.test.sh`, `local-stack-session-probe.test.sh`, `scripts/chart-check.sh`; they run stub tools or `helm template`. The real-cluster behaviour is checked only in CI.
