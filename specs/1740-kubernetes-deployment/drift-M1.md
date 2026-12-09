# Plan drift, M1

`plan-drift.sh` reports four planned paths as MISSING for M1. None is a gap: tasks T001, T002, T005
and T008 only read or run them, and M1 does not edit them.

| Path | Why the diff does not touch it |
|---|---|
| `.release-please-manifest.json` | the version source T001/T002 read; release-please owns its edits |
| `release_publishes_complete_sets.rs` | the existing test T005 keeps green; M1 adds `release_chart_images.rs` beside it |
| `scripts/build-lock.sh` | the wrapper T008 runs the tests through |
| `scripts/chart-check.sh` | read by T005 for its `--image` smoke checks, not edited; the new check lives in `scripts/tests/chart-conformance.test.sh` |
