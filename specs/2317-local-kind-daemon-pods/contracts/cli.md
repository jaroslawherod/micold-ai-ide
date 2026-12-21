# Contract: `mise run local-stack` (kind mode) and `mise run doctor` (#2317)

## `MICOLD_LOCAL_DAEMONS`

Read by `scripts/local-stack-kind.sh` for the `up` command only (no subcommand); `down`, `reset` and
`MICOLD_LOCAL_MODE=process` ignore it.

| Value | Effect |
|---|---|
| unset or empty | 2 daemons |
| `1` .. `8` (no sign, no leading zero) | that many daemons |
| anything else (`0`, `9`, `02`, `-1`, `two`, `1.5`) | exit 2, stderr `local-stack: MICOLD_LOCAL_DAEMONS=<value> is not a whole number from 1 to 8`; no lock taken, no tool called, no directory created |

With `N` accepted:

- `<data>/daemon-0` .. `<data>/daemon-<N-1>` exist with mode 0777 before `kind` is called;
  existing ones are not touched beyond `chmod 777`.
- The install is

  ```text
  helm upgrade --install micold <chart> --kube-context kind-micold-local --namespace micold --create-namespace
    -f <chart>/ci/local.yaml [-f <chart>/ci/local-fakes.yaml] --set hostData.path=/var/micold-local
    --set daemons.count=<N> [--set daemons.demo=true] --set-file postgres.password=<data>/postgres-password
    --wait --timeout 10m
  ```

## Start-up summary

After the `orchestrator`, `data` and `web client` lines, one line per daemon, in index order:

```text
local-stack: sign in      kubectl --context kind-micold-local -n micold exec -it deployment/micold-orchestrator -c daemon-<i> -- claude auth login   (local-<i>, once; kept in <data>/daemon-<i>)
```

## `mise run doctor` (`scripts/local-stack-doctor.sh`)

Unchanged in behaviour (it already checks every `daemon-*` container). With two daemons, one signed
in and one not, its output holds, among the other lines:

```text
OK       daemon-0: Claude Code is signed in: <first line of claude auth status>
PROBLEM  daemon-1: Claude Code is not signed in, so every Claude session ends at once with 'Not logged in'. Sign in once (the sign-in is kept on the data volume):
         kubectl --context kind-micold-local -n micold exec -it deployment/micold-orchestrator -c daemon-1 -- claude auth login
```

and exits 1.
