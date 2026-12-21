# Plan drift, M1 (T001-T019)

`plan-drift.sh specs/2657-local-stack-prod-chart M1 00e5c8b^ 00e5c8b`. M1 and M2 shipped in one
squash (#2662, 00e5c8b), so the range holds both milestones' paths; M2's are in
[drift-M2.md](drift-M2.md).

UNPLANNED paths, with the reason:

| Path | Reason |
|---|---|
| deploy/e2e/previous-local-stack/*, scripts/e2e-kind-upgrade.sh, scripts/lib/local-stack-migrate.sh, scripts/lib/local-stack-migrate-jobs.yaml, scripts/local-stack-verify.mjs, their tests (local-stack-migrate, local-stack-verify) | M2's (T020-T027), in the same squash |
| .gitattributes | linguist/ownership rows follow T017's file moves (`local-stack-kind-live.sh` deleted; `e2e-kind-local.sh`, `e2e-inventory.txt`, `e2e-daemons-online.mjs`, `e2e-inventory.test.sh` added) |
| crates/micold-daemon/src/orchestrator/auth_check.rs | its chart-values test iterates `deploy/helm/micold/ci/`; T006's new `ci/overlays/` directory is skipped (4 lines, test-only) |
| deploy/helm/micold/ci/local-fakes.yaml | comment only: it is now added to the T006 overlay, not `ci/local.yaml` |
| deploy/helm/micold/templates/_helpers.tpl | T004/T005's `hostData.bindClaims`: a host-bound claim is still a PVC |
| scripts/ci-plan-miss.sh, scripts/tests/ci-plan-miss.test.sh | T016's matrix renames the job to `production path end to end on kind (linux) (<shard>)`; the classifier matches it |
| scripts/e2e-daemons-online.mjs | T014's e2e waits for both daemons online through the client API before the probe (helper split from the harness) |
| scripts/local-stack-enroll.mjs, scripts/tests/local-stack-enroll.test.mjs, scripts/tests/local-stack-secrets.test.sh, scripts/tests/chart-local-sidecar.test.sh, scripts/tests/e2e-kind-common.test.sh | T008-T011's enrollment, secrets library, M2 fixture chart test and shared e2e helpers; the matcher misses paths named without the `scripts/` prefix |

MISSING paths: matcher misses, not unbuilt work.

| Path | Reason |
|---|---|
| research.md, contracts/chart-values.md, contracts/cli.md | feature-dir relative names; they exist under this directory |
| ci/local.yaml | renamed to `ci/local-sidecar.yaml` by T006 |
| local-stack-link.sh, local-stack-probe.test.sh, scripts/install-kube-tools.sh, scripts/local-stack-docs.test.sh | named in T011/T012/T018 as files to check or edit only where needed; they exist and needed no change |
| scripts/e2e-kind-cnpg-persist.sh | written by T001 and deleted by T017 within the milestone (the proof was spent) |
