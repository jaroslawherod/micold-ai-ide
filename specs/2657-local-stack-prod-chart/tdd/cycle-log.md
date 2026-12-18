# TDD cycle log, #2657 M2

| Behaviour | Red | Green |
|---|---|---|
| S5 carry-over cases (T020): phase order, stop/resume per phase, failure per phase deletes the new cluster, space check, daemon count, remove-old-layout | 61166a54e `test(2657): M2 carry-over cases (S5) ... red first` (suite fails: no `scripts/lib/local-stack-migrate.sh`) | fca2810ef (T021-T025) |
| verify script lists equal expected.json (T022) | 61166a54e `scripts/tests/local-stack-verify.test.mjs` (no `local-stack-verify.mjs`) | fca2810ef |
| A failure at verified rolls the state back to dumped; a rerun restores again (review A F1) | the existing case asserted `state enrolled` (the bug); the new rerun case expects `mig-restore mig-digest` and fails against the old `migrate_on_exit` | this fix commit |
| The copy Job names a file its owner cannot read though it runs as root (review A F2) | new template case fails on the old template (no per-file `-perm -u=r` test) | this fix commit |

The shell suite cannot run in the cloud thread (rm-guard shim); CI runs it.

## Close unit (2026-12-18)

- T028, T030: `bash scripts/tests/local-stack-secrets.test.sh` adds "a new CA reissues the link certificate under it" and "the link certificate lives 397 days". Red: the mutant that drops `rm -f link.key link.crt` from `scripts/lib/local-stack-secrets.sh` fails with `FAIL  the link certificate does not verify against the regenerated CA`; `-days 3650` fails with `FAIL  link certificate end ..., want ... +- 86400`. Green: 8 ok, exit 0.
- T033: `CI=true PATH=/usr/bin:/bin bash scripts/tests/chart-local.test.sh` exits 1 (`FAIL: helm is not on PATH and CI=true`); same for `chart-local-sidecar.test.sh`. Without `CI=true` both still skip.
- T035: `cargo test -p micold-daemon --lib every_chart_ci_auth_config_passes_the_check` passes; the guard reads `ci/overlays/` too.
- T031: `scripts/chart-check.sh:127` lints every `ci/overlays/*.yaml` over `ci/prod.yaml`; CI's `kube-chart` job runs it with helm and kubeconform, and `scripts/tests/chart-check.test.sh` covers its failure on a broken render. That CI run is the test, so no new suite was added.
- T029: not done. The feature merged as one squash commit, so the per-commit red evidence cannot be recovered. Recorded as a follow-up.
