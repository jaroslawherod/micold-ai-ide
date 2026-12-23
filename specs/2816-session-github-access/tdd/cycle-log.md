# Red and green runs

This feature keeps its evidence in the gates of [the ledger](../autopilot.yml), one gate per run, not in a cycle per behaviour
here. For M1 (task `M1`, `gates`):

| Tests | Red | Green |
|---|---|---|
| T005, T006, T007, T011 | `phase-2-red` | `phase-2-green` |
| T015, T018 | `phase-3-red`, `phase-3-tests-2`: with the code taken out again, not before it was written | `phase-3-green` |
| T016, T017 | not seen red, reasons in `phase-3-red` and `phase-3-tests-2` | `phase-3-green`, `phase-3-tests-2` |
| T019 | `phase-3-tests-2` | `client` |
| T003, T013, T014 (kind) | `red-run-T003`, `red-run-T003-T013-T014`, `red-run-kind-2`: partly usable | `ci-first-green`, `ci-T029` |
| Review A's fixes | `review-fixes-red` | `review-fixes-green` |
