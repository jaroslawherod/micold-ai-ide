---
feature: 1729-enrollment-ca
verdict: FAIL
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md # rubric graded against (no override or preset exists)
verified_at: c795f7c84 # short SHA audited; working tree carried 2 unrelated uncommitted edits (daemon src/enroll.rs, tests/enroll_cli.rs)
behaviors: 19 # no test-list.md: the 19 failing-test tasks of tasks.md (T003 T005 T006 T008 T011 T013 T014 T016 T018 T020 T022 T024 T026 T028 T030 T033 T035 T037 T038) stand in
proven: 0
likely: 0
test_after: 19
no_test: 0
high_smells: 0
high_findings: 2 # no red evidence anywhere; one surviving mutant in a DONE behavior
criteria_total: 23 # acceptance scenarios US1-US6 (6+3+4+3+5+2); FR/SC checked through them
criteria_covered: 21 # US6 (2 docs scenarios) has no test
mutation_score: unmeasured # cargo-mutants absent; 9 deliberate mutants: 4 caught, 4 survived (real), 1 survived (equivalent)
mutants_survived: 4 # + 1 equivalent
suite: targeted only, 229 passed, 0 failed, 7 ignored, ~22 s (full workspace suite not run)
---

# TDD Verification: Built-in CA, enrollment tokens, renewal, revocation (#1729)

**Verdict: FAIL.** No behavior has recorded red-before-green evidence (no `tdd/test-list.md`, no `tdd/cycle-log.md`, milestones squashed), and a deliberate mutant that makes the revocation check fail open on a store error survives every test.

Independence: this audit read the files from cold context; the auditor did not write these tests. The feature directory is the one named in the request. The spec-kit resolver (`.specify/feature.json`) points at `specs/2174-web-client-usability`, so it was not used.

## Test-first evidence

The feature was not planned through the TDD extension: `tdd/test-list.md` and `tdd/cycle-log.md` do not exist. The ledger (`autopilot.md`, "Declined review findings", M3 review B F1) says so and that "the red runs were not recorded when they happened". Under rubric rule "no red recorded means test-after" every behavior is `TEST_AFTER`. The git history does not rescue any of them.

| Behavior (test task) | Class | Evidence |
| --- | --- | --- |
| T003 ca.rs unit, T005 FakeCa swap, T006 ca_files, T008 store enroll, T011 enroll service, T013 race, T014 enroll_http, T016 enroll_cli, T018 secret scan (M1) | TEST_AFTER | M1 is one squash commit `04b7c66cc` (tests and source together); no red recorded |
| T020 renew, T022 link_renew, T024 revoke, T026 revoke_disconnect, T028 check_connect, T030 link_identity (M2) | TEST_AFTER | Branch history survives: `dfd37c3e3` adds `renew.rs`, `link.rs` changes and `link_renew.rs`, `link_identity.rs`, `revoke_disconnect.rs` in one commit; no red recorded. Later fix commits (`e24c1d1fb`, `0d8239bbb`, `8e9452782`) add or change tests with the fix; the ledger records two real reds only for review fixes |
| T033 client_enroll_api, T035 vitest, T037 mock Playwright, T038 stack e2e (M3) | TEST_AFTER | Squash `b9fd89a09`; ledger confirms tests and code landed in `69b664011` together, red not recorded. tasks.md claims "written before T036" and "written failing with T037"; nothing corroborates it |

Tests that already existed: no weakening found. Reviewed the diffs of `store_scan.rs`, `store_sql_errors.rs`, `store_suite.rs`, `store_migrations.rs`, `protocol_roundtrip.rs`, `schema_hash.rs`, `tls_support.rs`, `daemons.test.tsx`, `packages/protocol/tests/api.test.ts`. `redeem_enrollment` became `redeem_enrollment_issuing`; refusal assertions moved from `refusal::token_*("enrollment")` to `RedeemRefusal::{Expired,Spent,Unknown}` at equal strength; version pins moved 98 to 99. One loosening of note is finding 7. No skips, exclusions or lowered thresholds were added.

tasks.md versus evidence: T001-T039 are ticked and each has a green test today; T040 (quickstart walk) is unticked and says it is not done, which is honest. No unticked behavioral task has passing tests.

## Findings

| # | Severity | Finding | Evidence |
| --- | --- | --- | --- |
| 1 | HIGH | No red-phase evidence for any of the 19 behaviors; no test list or cycle log; history squashed (M1, M3) or test and source in one commit (M2). Test-first discipline cannot be shown. | `autopilot.md` Declined review findings M3 B F1; `git show --stat 04b7c66cc eed9787a7 b9fd89a09 dfd37c3e3` |
| 2 | HIGH | Surviving mutant in a DONE behavior (T028, FR-014): `is_revoked` answers `true` when the store errors (`unwrap_or(true)`, fail closed). Changing it to `unwrap_or(false)` (fail open) passes core lib tests and `link_identity`, `link_renew`, `revoke_disconnect`. Only the unparseable-serial arm is tested (`"not hex"`). Should assert a store that errors yields `is_revoked == true` and `check_connect_tls` refused. | `crates/micold-core/src/orchestrator/enroll.rs:837-846`; test at `:1623-1645` |
| 3 | MED | Re-implemented expectation: the 30 s nonce rule is tested with the production constant (`NOW + NONCE_TTL_SECS + 1`), so raising the constant to 3000 survives; `<` to `<=` at the boundary also survives. Should use literals 30 and 31 (and 30 pass, 31 fail). | `enroll.rs:514,619`; test `:1608-1612` |
| 4 | MED | Same pattern for the 16 KiB body cap: the test imports `MAX_BODY`, so 16 KiB becoming 160 KiB survives. Contract fixes 16 KiB; assert `16 * 1024` literals. | `crates/micold-daemon/tests/enroll_http.rs:6,96-102`; `src/orchestrator/enroll_http.rs:31,296` |
| 5 | MED | Postgres half of FR-007/SC-004 and of the store contract is env-gated and was not run (7 tests ignored: 1 in `enroll_race.rs`, 6 in `orchestrator_store_enroll.rs`). Not an always-skipped test (CI sets `micold_postgres`), but unverified here. | `enroll_race.rs:76`, `orchestrator_store_enroll.rs:250-256` |
| 6 | MED | Sleepy tests: fixed sleeps stand in for conditions (`4_500` ms, `200`, `300` ms, `2_500`, `100`, `200`). They also add ~8 s to the link suite. | `link_renew.rs:93,123,170`; `revoke_disconnect.rs:32,78`; `link_identity.rs:27` |
| 7 | LOW | The protocol-version assertion now compares the rendered text with the mock's own exported constant (was literal 97). It no longer pins a value. | `apps/client/tests/settings/daemons.test.tsx:36` (diff in `eed9787a7`) |
| 8 | LOW | Weak predicates beside stronger ones: `certificate_pem.contains("BEGIN CERTIFICATE")`; `current_serial == "1"` re-reads the FakeCa's configured sequence (acceptable as a double contract check). | `enroll.rs:1069,1230` |
| 9 | LOW | Web component tests run over the mock API only (`mock.api.orchestrator`), so they prove the UI, not the wire; end-to-end cover rests on the stack e2e, which was not run here. | `apps/client/tests/settings/EnrollmentTokens.test.tsx` |

Smell pass: scanned the new Rust tests in `ca.rs`, `enroll.rs`, `revocation.rs` (core) and `ca_files`, `enroll_cli`, `enroll_http`, `enroll_race`, `enroll_secret_scan`, `orchestrator_store_enroll`, `client_enroll_api`, `link_*`, `revoke_disconnect` (daemon). No assertion-free, tautological, doubled-subject, conditional or empty tests found at HIGH. The secret scan test is real: it asserts the log contains the "daemon enrolled" line so the scan cannot pass on an empty capture. It was read by the auditor itself; no subagent was used. Not every file was read line by line (see below). Conventions: helpers `enroll_rig`, `support`, `FakeCa` are reused; no hand-rolled doubles of the profile's `Fake*` types were seen.

## Mutation results

Tool absent (`cargo-mutants` and `mise` not installed), so deliberate mutants, one at a time, each restored and verified (`git diff` clean on the file after restore; working tree matches the start). 9 mutants on 5 files. This is a sample, not a score.

| Mutant | Behavior | Result | Judgment |
| --- | --- | --- | --- |
| `ca.rs` `BACKDATE_SECS` 60 to 0 | T003 validity window | Caught | Pinned by 4 tests |
| `ca.rs` `MIN_LIFETIME` 3600 to 3599 | T003 lifetime bounds | Caught | Boundary pinned |
| `enroll_http.rs` `MAX_FAILURES` 10 to 11 | T014 rate limit | Caught | `the_eleventh_failure...` |
| `authz.rs` Owner-only to not-Viewer | T033 FR-019 | Caught | Operator/Viewer refusal test |
| `enroll.rs` `NONCE_TTL_SECS` 30 to 3000 | T028 | SURVIVED | Real, finding 3 |
| `enroll.rs` nonce age `<` to `<=` | T028 | SURVIVED | Real boundary gap, finding 3 |
| `enroll.rs` `is_revoked` store error `unwrap_or(true)` to `false` | T028/FR-014 | SURVIVED | Real, finding 2 |
| `enroll_http.rs` `MAX_BODY` 16 KiB to 160 KiB | T014 | SURVIVED | Real, finding 4 |
| `enroll.rs` `Redeemed => Some(TokenSpent)` to `None` | T011 | Survived | Equivalent: the store's atomic redeem still refuses a spent token (second guard) |

Coverage was not run (`cargo-llvm-cov` absent).

## Traceability

Derived from the task text and test names, since no `traces` column exists. Rust tests listed were run and pass; web and e2e ones were not run (see below).

| Criterion | Tests | End to end |
| --- | --- | --- |
| US1.1-1.3, FR-005..FR-009 | `enroll_http` (real rustls), `enroll.rs` service tests, `orchestrator_store_enroll` | Yes (HTTPS listener) |
| US1.4, FR-007, SC-004 | `enroll_race` | Sqlite yes; postgres not run |
| US1.5-1.6 | `enroll.rs` csr and bound-id tests, `enroll_http` | Yes |
| US2.1-2.3, FR-011/012, SC-002 | `enroll.rs` renew tests, `link_renew` (real link) | Yes |
| US3.1-3.4, FR-013..015, SC-003 | `enroll.rs` revoke tests, `revoke_disconnect` (two replicas) | Yes |
| US4.1-4.3, FR-016/017, SC-006 | `check_connect*` tests, `link_identity`, `enroll_cli` | Yes (survivor 2 on fail-closed) |
| US5.1-5.5, FR-019..022, SC-001/007 | `client_enroll_api`, vitest, mock Playwright, stack e2e | Daemon API yes; UI and stack e2e not run here |
| SC-005 | `enroll_secret_scan` | Yes |
| US6.1-6.2, FR-023 | none (docs only: `docs/user-guide/orchestrator-ca.md`) | No |

Untested criteria: US6.1 and US6.2 (documentation scenarios, no check that the restore steps work; quickstart §C walk, T040, is not done). Tests tracing to nothing: none found.

## What was not audited

- Full workspace suite, clippy and the shell-script tests: not run. Only the feature's test targets (10 daemon integration targets, core `orchestrator::` lib tests, daemon `enroll` lib tests) were run.
- Web client: `apps/client` has no `node_modules`, so vitest/jest, the mock Playwright specs and the stack e2e (`SC-001`, `SC-007`, FR-021, Polish strings) were not run; their assertions were read only partly (`EnrollmentTokens.test.tsx`).
- Postgres-backed tests (7) did not run: no `MICOLD_TEST_POSTGRES_URL`.
- Mutation: no tool; 9 hand mutants only. Behaviors without a mutant: key-file modes (T006), CSR parsing (T003 tampered/RSA), renew scheduler backoff (T022), revocation poll interval, client API reply fields, all web code.
- Coverage: unavailable.
- Files not read in full: `client_enroll_api.rs`, `link_cert/support.rs`, `store_*` suite changes beyond the diff hunks, `packages/protocol/tests/real/enrollment.test.ts`, e2e specs.
- Flakiness and timing: no repeat runs; the sleeps in finding 6 were noticed, not measured.
- Uncommitted edits in the tree (`crates/micold-daemon/src/enroll.rs`, `tests/enroll_cli.rs`, adds a `[daemon] id` hint and its assertion) are outside the audited range and were not touched.

## Close unit re-run (2026-12-06)

Fixed: finding 1 (test-list and cycle-log written, honestly `TEST_AFTER`), 2 (T041), 3 (T043), 4 (T044), each with the mutant failing its new test. Left, recorded in the ledger: finding 5 (Postgres tests need a database: CI), 6 (fixed sleeps: not changed, no flake seen in CI), 7 and 8 (LOW), and T048 (no `node_modules` here: CI runs jest, the mock and stack Playwright suites, which M3's gate passed).
