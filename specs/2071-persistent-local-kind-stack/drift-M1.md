# Drift — #2071 M1

Files outside M1's task list that the M1 PR changes, and test-first steps that did not happen.

## Files outside the plan

| File | Why |
|---|---|
| `scripts/container-runtime.sh` | #2074 fix (commit 4b4105e56, by the orchestrator): a `docker` that is podman (podman-docker) counts as podman. This cloud session can push only this branch, so it cannot land in its own PR. |
| `scripts/tests/container-runtime.test.sh` | The test for that #2074 fix. |
| `scripts/tests/e2e-kind.test.sh` | The #2074 detection runs `docker --version`; the missing-tool case now ignores that probe when it asserts "no cluster work". |
| `.github/workflows/ci.yml` | Comment of the `local-stack-kind` job only: the live check now relies on keep-by-default and ends with `MICOLD_LOCAL_EPHEMERAL=1` (T014), not `MICOLD_LOCAL_KEEP`. |

`scripts/tests/local-stack-kind.test.sh`'s missing-tool case also ignores `docker --version`, for the same #2074 reason.

## Test-first gaps

- T007–T011: `scripts/local-stack-kind.sh` (T013) was written before these tests, so no red run was
  recorded for them. Only the `9>&-` lock behaviour was shown red, by removing `9>&-` afterwards.
- T002: `chart-local.test.sh` needs helm, which cannot be downloaded in this cloud session, so it has
  run neither red nor green here. CI's chart jobs are the first run.
- T014: `local-stack-kind-live.sh` drives the last run with `MICOLD_LOCAL_EPHEMERAL=1` and checks the
  cluster is gone. Only CI's `local stack on kind` job can run it.
- T014 checks SC-001 with a Postgres marker row and the registered daemons, not a created session:
  the client API cannot create sessions.
