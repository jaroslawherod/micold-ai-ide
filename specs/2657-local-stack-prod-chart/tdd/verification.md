---
feature: 2657-local-stack-prod-chart
verdict: FAIL
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md # rubric graded against
verified_at: 92a5322 # HEAD audited; the feature is squash commit 00e5c8b (PR #2662) inside it
behaviors: 14 # derived from tasks.md, there is no tdd/test-list.md
proven: 0
likely: 4
test_after: 8
no_test: 1
not_applicable: 1
high_smells: 1 # surviving mutant inside a DONE behavior (finding 2); no HIGH test-smell found in the files that could run
criteria_total: 5 # user stories US1..US5; spec has no AC ids
criteria_covered: 5 # by existence of a test; the end-to-end rows are CI-only and were not executed here
mutation_score: unmeasured # no mutation tool for bash/mjs; 9 deliberate mutants, 7 caught, 2 survived
mutants_survived: 2
suite: partial, see "Suite run"
---

# TDD Verification: The local stack runs the production chart

**Verdict: FAIL.** Eight of fourteen behaviors have no recorded red (the cycle log covers four rows, all of M2), and
a deliberate mutant that leaves a stale link certificate after the CA is regenerated survives `local-stack-secrets.test.sh`.

The audit is independent (this session did not write the tests). It is weakened by the environment: the two largest suites could
not run (see below), and there is no `tdd/test-list.md`, so behaviors are task-derived and `traces` could not be checked.

## Suite run

Run with `bash scripts/tests/<name>.test.sh` and `node --test`, no mise, helm, docker or kind.

| Suite | Result |
|---|---|
| `e2e-inventory`, `e2e-kind-common` (15), `ci-complete-verdict` (69), `ci-plan-miss`, `classify-change` (173), `e2e-images` (34), `local-stack-doctor`, `local-stack-session-probe`, `local-stack-secrets` (6) | pass |
| `local-stack-enroll.test.mjs`, `local-stack-verify.test.mjs` | pass (1 file-level test each; the cases are plain asserts inside it) |
| `chart-local`, `chart-local-sidecar` | exit 0 but only `SKIP: helm is not on PATH`; nothing asserted |
| `local-stack-kind` | rc 98, 98 FAIL lines. Cause is the environment: the shell's `rm` is a refusing shim (`rm: command not found` in the cases' own output), so the cases that clean up and read their logs fail. Not a verdict on the code |
| `local-stack-migrate` | 40 FAIL. Same `rm` shim, plus the fixture-pin case: `baa38dce...` is not in this clone (CI uses `fetch-depth: 0`) |

I did not work around the `rm` shim. The two suites that carry most of M1 and M2 are therefore **unverified by this audit**. The PR
records them green only for M1 (run 50050106463); the M2 `upgrade` shard and the M2 reviews were pending when the PR was written.

## Test-first evidence

History is one squash commit, so ordering is unverifiable. The cycle log cites `61166a54e` and `fca2810ef`; neither object exists in this
clone. The log records the reason for each red in words, not the red command and its output as the rubric asks, so the best class is `LIKELY`.

| Behavior (task) | Class | Evidence |
|---|---|---|
| B1 prod vs prod+overlay render, negative cases (T003, T005, T006; `chart-local.test.sh`) | TEST_AFTER | tasks.md says "red before T005"; nothing in the log |
| B2 chart-check lints overlays, schema keys (T004; `chart-check.sh`) | NO_TEST | no test of the script change; CI running it is the only check |
| B3 secrets library (T009; `local-stack-secrets.test.sh`) | TEST_AFTER | no log entry |
| B4 enrollment helper (T008, T010) | TEST_AFTER | no log entry |
| B5 `local-stack-kind.sh` pod topology (T007, T011) | TEST_AFTER | no log entry |
| B6 doctor and probes address daemon pods (T012) | TEST_AFTER | no log entry |
| B7 e2e inventory registry (T013) | TEST_AFTER | no log entry |
| B8 e2e common helpers (T013a) | TEST_AFTER | no log entry |
| B9 e2e shard scripts `e2e-kind-{prod,local,upgrade}.sh` (T014, T015, T026) | NOT_APPLICABLE | these are the CI-only acceptance tests; no offline red possible |
| B10 ci-complete verdict, plan-miss, classify-change, e2e-images edits (T016) | TEST_AFTER | tasks.md says "tests edited first"; no log entry |
| B11 S5 carry-over, remove-old-layout, fixture pin (T020, T023, T024, T025) | LIKELY | log row 1: red "no `local-stack-migrate.sh`", SHA not resolvable |
| B12 verify script (T022) | LIKELY | log row 2, same |
| B13 failure at `verified` rolls back to `dumped` (review A F1) | LIKELY | log row 3: "existing case asserted `state enrolled` (the bug)"; "this fix commit", not identifiable |
| B14 copy Job rejects unreadable files (review A F2) | LIKELY | log row 4, same |

### Existing tests changed by the feature

No weakened assertion found, within what could be read. Checked:

- `ci-complete-verdict.test.sh`, `ci-plan-miss.test.sh`, `classify-change.test.sh`, `e2e-images.test.sh`, `local-stack-doctor.test.sh`,
  `local-stack-session-probe.test.sh`: diffs read in full. Removals are `LOCALSTACKKIND`/`local-stack-kind` (the job was deleted, and
  `e2e-inventory.test.sh` asserts it stays gone) and a retarget of `-c daemon-<i>` to `pod/micold-daemon-<i> -c daemon`. Each is replaced by an equivalent assertion. Added: the prod/local shard-named plan-miss case.
- `chart-local.test.sh` (-246/+154) and `local-stack-kind.test.sh` (-174/+262): `removed-assertions.md` lists 14 groups with successors. I did
  not check each successor line by line, and `chart-local.test.sh` could not run (no helm). Treat this as unverified, not cleared.
- `auth_check.rs:462`: a test now skips directories under `ci/` (`ci/overlays/`). It is scoped and justified, but the overlay
  `ci/overlays/local.yaml` is no longer scanned by that guard (LOW, finding 6).
- No test marked skipped or ignored; no coverage or mutation threshold in the diff. `ci.yml` raises `kube-prod-e2e` timeouts
  (finding 5).

## Findings

| # | Severity | Finding | Evidence |
|---|---|---|---|
| 1 | HIGH | Eight behaviors (B1, B3 to B8, B10) and B2 have no red recorded; the loop's log covers only M2, and only in prose. The rubric's `FAIL` condition for `TEST_AFTER`/`NO_TEST` applies | `tdd/cycle-log.md` (4 rows); tasks.md T003, T007 to T013a, T016 ticked with no log entry |
| 2 | HIGH | Surviving mutant in DONE behavior B3. Deleting `rm -f link.key link.crt` after a new CA is made leaves a link certificate signed by the old CA; the suite stays green. The "chains to the CA" case only covers the first run | `scripts/lib/local-stack-secrets.sh:14`; `scripts/tests/local-stack-secrets.test.sh:15-23` |
| 3 | MED | Surviving mutant: link certificate validity `-days 397` to `-days 3650` passes. Renewal is tested only against a 5-day certificate, never the issued lifetime | `local-stack-secrets.sh:27`; test lines 20-23 |
| 4 | MED | The two heaviest suites (`local-stack-migrate.test.sh`, `local-stack-kind.test.sh`) pin most behavior as `grep` over Job-template text and over stub-recorded argv strings (`has "$l" "kubectl --context ... apply ..."`, `grep -q "runAsUser: 70"`). That is implementation coupled: a reordered flag or reformatted YAML fails them, while a wrong runtime outcome that keeps the text passes. The real checks are the CI shards | `local-stack-migrate.test.sh:27-62`; `local-stack-kind.test.sh` (`has` calls) |
| 5 | MED | `kube-prod-e2e` timeout is `local` 35 and `upgrade` 60 minutes; SC-008 says 25 per shard and "never given a longer timeout". No test pins it, so the drift is invisible to the suites | `.github/workflows/ci.yml:1324`; spec.md:615 |
| 6 | LOW | `auth_check.rs` guard no longer reads `ci/overlays/*`; the overlay's auth block is unchecked | `crates/micold-daemon/src/orchestrator/auth_check.rs:462` |
| 7 | MED | `chart-local*.test.sh` exit 0 on a missing `helm`. Confirm CI installs helm in that step, otherwise the S1 render guard passes by skipping | `scripts/tests/chart-local.test.sh:14`, `ci.yml:1145` |
| 8 | LOW | `e2e-inventory.test.sh` reads `specs/<feature>/spec.md` as its source of rows (mystery guest; the test breaks when the spec directory is archived) | `scripts/tests/e2e-inventory.test.sh:20` |
| 9 | LOW | `local-stack-enroll.test.mjs` and `local-stack-verify.test.mjs` each report one node test; a failure names the case only by its message | the two files |

Smell pass: the files that ran show no assertion-free, tautological, vacuous or skipped tests. `local-stack-verify.test.mjs` and the enroll test assert
specific problem strings through the real `verify`/`mintTokens` with a stub API only at the websocket boundary. Duplicated PATH-stub setup
(`for t in bash env awk ...`) in the kind and migrate suites is LOW duplication. The conventions in the profile are Rust-only;
the shell suites follow the repo's `scripts/tests/*.test.sh` pass/fail-counter convention.

## Mutation results

No mutation tool applies to bash or mjs. Nine deliberate mutants, one at a time, each restored and re-run green (`git diff` clean afterwards).
Sampled: enrollment, verify and secrets only. Not sampled: the migrate and kind scripts (suites could not run), chart templates (no helm).

| Mutant | Behavior | Survived | Judgment |
|---|---|---|---|
| `enroll.mjs` cert-enrolled filter made always false | B4 | No | caught |
| `enroll.mjs` token `bound_daemon_id` dropped | B4 | No | caught |
| `enroll.mjs` `ttl_seconds` 3600 to 999999 | B4 | No | caught |
| `verify.mjs` missing-project report disabled | B12 | No | caught |
| `verify.mjs` online check dropped | B12 | No | caught |
| `secrets` renewal window 30 days to 0 | B3 | No | caught |
| `secrets` secret files mode 600 to 644 | B3 | No | caught |
| `secrets` link cert `-days 397` to `3650` | B3 | Yes | real gap (finding 3) |
| `secrets` stale link cert kept when the CA is regenerated | B3 | Yes | real gap (finding 2) |

## Traceability

No `test-list.md`, so traces are inferred from the tasks and spec headings.

| Criterion | Tests | End to end |
|---|---|---|
| US1 laptop runs production chart (FR-001, FR-002; SC-001) | B1 `chart-local.test.sh` (unrun here) | CI shard `local` S1; not executed here |
| US2 state survives (FR-003 to FR-006; SC-005) | B3, B4, B5 | CI `local` L-rows, B1..B3 breakages; not executed here |
| US3 one e2e (FR-014 to FR-016; SC-002, SC-003, SC-008) | B7, B8, B10 | CI matrix; SC-008 timeout not pinned (finding 5) |
| US4 ergonomics (FR-010, FR-011) | B6 | CI `local` |
| US5 carry-over (FR-013, FR-020 to FR-027; SC-009 to SC-011) | B11 to B14 (unrun here) | CI shard `upgrade`; not yet run when the PR was written |

Untested criteria: none by existence. Criteria with no end-to-end evidence in this audit: all five (CI only). Tests tracing to nothing: not assessable.

## What was not audited

- `local-stack-kind.test.sh`, `local-stack-migrate.test.sh`, `chart-local*.test.sh`: could not run (rm shim, no helm, pin commit absent). Their smells were read for style only, not graded line by line.
- Every CI-only kind e2e row (S1..S5, L01..L15, P1..P8, M1..M9, B1..B3).
- cargo-mutants and the whole Rust workspace suite: no Rust production code changed (4 test-only lines).
- Mutants on `local-stack-kind.sh`, `local-stack-migrate.sh`, chart templates, the e2e scripts.
- The removed-assertion successors in `removed-assertions.md`, one by one.
- Performance and flakiness over repeated runs; coverage (none configured for shell).
- `drift-M1.md` is untracked in the worktree and was not read.
