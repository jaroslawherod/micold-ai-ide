# Drift M6

User decision: M6 cut to a positive `oom_score_adj` in `scripts/build-lock.sh` (T038, T039; tests are in `scripts/tests/build-lock.test.sh`, FR-015 partly).
The build sub-cgroup (T038, T039 parts), browser launcher (T038a, T040) and three-unit acceptance run (T041) moved to follow-up issue #2445.
The override env vars `MICOLD_OOM_SCORE_ADJ_FILE` and `MICOLD_BUILD_OOM_SCORE_ADJ` exist for the tests.
