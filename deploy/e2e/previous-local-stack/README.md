# The previous local stack (sidecar layout), for the carry-over e2e

`local-stack-kind.sh` here is `scripts/local-stack-kind.sh` of the commit below, the last release
whose local stack ran the daemons as sidecars with the built-in Postgres (#2657 M2, FR-025). The
`upgrade-a`, `upgrade-b` and `upgrade-c` shards of `kube-prod-e2e` (`scripts/e2e-kind-upgrade.sh`) starts a real old-layout stack
with it, then runs the new `up` on its data directory. It is that file byte for byte except two
lines: `ROOT=` (this directory is three levels below the repository root) and the values file
`ci/local.yaml`, renamed `ci/local-sidecar.yaml` since. `scripts/tests/local-stack-migrate.test.sh`
diffs it against `git show <pin>:scripts/local-stack-kind.sh` (CI checks out with `fetch-depth: 0`).

Pin: baa38dce044c85f902e99282cf25a3299aa47402
