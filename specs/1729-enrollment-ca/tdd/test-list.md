# Test list: enrollment CA (#1729)

Written by the close unit after the fact. The feature was built with tests in the same milestone
PRs, not through the red-green loop, so every behavior is `TEST_AFTER`. No red run is invented.

| Behavior (tasks.md test task) | Class | Test file |
|---|---|---|
| The 19 failing-test tasks of tasks.md (T006, T007, T010, T012, T014, T015, T016, T020-T022, T024, T028, T029, T033, T035, T037 and their siblings) | TEST_AFTER | the files named in each task |
| Fail closed on a store error in `RevocationSource::is_revoked` (T041) | TEST_AFTER, mutant-proved | `crates/micold-core/src/orchestrator/enroll.rs` tests |
| Nonce answerable for 30 s, not 31 s (T043) | TEST_AFTER, mutant-proved | same |
| 16 KiB request cap spelled as a literal (T044) | TEST_AFTER | `crates/micold-daemon/tests/enroll_http.rs` |
