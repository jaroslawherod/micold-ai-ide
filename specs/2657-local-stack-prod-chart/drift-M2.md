# Plan drift, M2 (T020-T027)

`plan-drift.sh specs/2657-local-stack-prod-chart M2 origin/main` diffs the whole stacked branch
(M1 + M2), so most UNPLANNED paths are M1's (T001-T019, recorded in M1's commits).

M2-owned paths and their reasons:

| Path | Report | Reason |
|---|---|---|
| scripts/local-stack-verify.mjs | UNPLANNED | T022 names it; drift's matcher misses the backticked path in the task line |
| scripts/tests/local-stack-verify.test.mjs | UNPLANNED | T022's test |
| ci/local.yaml | MISSING | T025: the fixture references the old chart values as `ci/local-sidecar.yaml` (renamed in M1); not a new file |
| contracts/data-layout-migration.md, quickstart.md, expected.json | MISSING | relative names in task text: the spec's `contracts/` and `quickstart.md` exist under the feature dir; `expected.json` is a runtime file under `migration/` |

All other UNPLANNED paths (chart, e2e-kind-*, doctor, probes, enroll, secrets, CI scripts, their tests) belong to M1.
