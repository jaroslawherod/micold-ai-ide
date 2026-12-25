# Quickstart: prove it

Contracts: [chart-values](contracts/chart-values.md), [policy-check](contracts/policy-check.md), [local-stack](contracts/local-stack.md).

## A. Without a cluster (needs helm; helmfile for the third)

```bash
bash scripts/tests/chart-policy.test.sh      # on, off, ranges, exceptions, refusals, one and two namespaces, notes, the check's script
bash scripts/tests/chart-local.test.sh       # the overlay turns it on and nothing else differs
bash scripts/tests/helmfile.test.sh          # the owner's file and the fake GitHub's entry together
bash scripts/tests/local-stack-kind.test.sh  # order, last lines, off, a failed check, the file before the first start
bash scripts/tests/e2e-inventory.test.sh     # every new check has its row
```

Expected: every line `ok` or `pass`, exit 0.

## B. On Calico

`scripts/e2e/e2e-kind-policy.sh`. Expected: `daemons::d1…` and `daemons::d2…` pass: 203.0.113.10:443 open and cloned from and pushed to,
its port 8443, the database and another pod closed, all of them open from an ordinary pod; the check passes, and says `NOT RESTRICTED` with
the policy deleted.

## C. On kind's own network

`MICOLD_E2E_SUITES=workers scripts/e2e/e2e-kind.sh`. Expected: W1 to W9 pass with the policy on and one exception; `reach::r1` to `r3` pass.

## D. The local stack

1. `mise run local-stack`: the last lines say `daemon pods are restricted (checked)`.
2. `kubectl --context kind-micold-local -n micold delete networkpolicy micold-daemons; mise run local-stack-policy`: a warning, exit 1.
3. Write `enabled: false` into `<data directory>/network-policy.yaml`, start again twice: each start says the policy is turned off;
   `git status` shows nothing.
4. Remove the file, start again: as 1.

Rows L27 and S2 of `scripts/e2e/e2e-kind-local.sh` cover 1 and 2 on a cluster and 3 with stub tools.

## E. An installation that did not choose

`helm upgrade` with the values as they were: the notes warn that daemon pods are not limited; `kubectl get networkpolicy -A` shows no
`<release>-daemons`; the daemon pods keep their names and restart counts.
