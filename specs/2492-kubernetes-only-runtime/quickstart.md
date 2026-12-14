# Quickstart: verifying a milestone

1. `scripts/check-removed-paths.sh <modules removed by this PR>` finds no reference (from M2).
2. `mise run check`, then one targeted `scripts/build-lock.sh cargo test -p <crate> <test>`; `mise run test-core` for core changes.
3. `scripts/chart-check.sh` and `scripts/tests/chart-*.test.sh` for chart changes.
4. Push; CI runs `kube-chart`, `kube-e2e`, `local-stack-kind`; all green before merge (SC-002).
5. M0 and M13: the `gh run` commands of research R6 into `ci-baseline.md`.
6. Before M4 (gate G1): `gh issue view 2502 --json state -q .state` is `CLOSED` and the amended Principle IV is on `origin/main` (`git show origin/main:.specify/memory/constitution.md | grep -n 'IV\.'`).
