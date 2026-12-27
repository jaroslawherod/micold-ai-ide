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

For M2 (task `M2`, `gates`):

| Tests | Red | Green |
|---|---|---|
| T030 | `T030-red-green` | `T030-red-green` |
| T031, T032, T047, T057 (kind) | `ci-red-M2`, `ci-red-M2-secrecy-issues`, `ci-red-issues` | `access-repos-green`, `ci-T056` |
| T033 | `workspace-access`: with the code taken out again | `workspace-access` |
| T034, T035 | `T034-T035-red`: with the code taken out again | `socket-and-peers-green`, `T043-stays` |
| T036 | `secret-mask` | `secret-mask` |
| T048, T058 | `issue-tools` | `issue-tools` |
| T049 | `issue-confirmation-client` | `issue-confirmation-client` |
| Review A's fixes | `review-fixes-M2-red` | `review-fixes-M2-green`, `ci-review-fixes-M2` |

For M3 (task `M3`, `gates`):

| Tests | Red | Green |
|---|---|---|
| T061 | `M3-T061` | `M3-T061` |
| T063 | `M3-T063`: with its mutant | `M3-T063` |

The audit of both milestones is in [verification.md](verification.md).
