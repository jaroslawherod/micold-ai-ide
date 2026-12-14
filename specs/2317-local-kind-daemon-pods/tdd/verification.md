---
feature: 2317-local-kind-daemon-pods
verdict: FAIL
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md
verified_at: 1d47d8af7
behaviors: 15
proven: 3
likely: 6
test_after: 5
no_test: 0
high_smells: 0
criteria_total: 14
criteria_covered: 14
mutation_score: unmeasured # no mutation tool for bash; 8 deliberate mutants, 8 caught (scope: scripts/local-stack-kind.sh, scripts/local-stack-doctor.sh)
mutants_survived: 0
suite: local-stack-kind 69 ok 3s; local-stack-doctor 6 ok 1s; local-stack-session-probe 40 ok 68s; chart-local not runnable here (no PyYAML)
---

# TDD Verification: Local kind stack runs 2 bounded daemons (#2317)

**Verdict: FAIL.** M3 (T024, T025) and M4 (T030) have no recorded red run: the cycle log stops at M2, and each milestone is one commit holding test and source together, so test-first cannot be shown (`TEST_AFTER`, fail closed). The tests themselves are sound: no HIGH smell, no weakened existing test, 8 of 8 deliberate mutants caught.

The audit was independent: this session did not write these tests. No `tdd/test-list.md` was planned (the cycle log says so); behaviors are the test tasks of `tasks.md`.

## Test-first evidence

Commits: M1 `fef17ecb8`, M2 `5a3731357`, M3 `1bd0df7c6`, M4 `54cc07c94`. Each holds test, source and docs together, so history cannot order them inside a milestone.

| Behavior | Class | Evidence |
|---|---|---|
| T002 chart-local daemon-0/1 | LIKELY | red shown on the `helm template` output the Python check parses, not on the test (no PyYAML on the run host) |
| T003 SEED_DEMO on seed-0 only | LIKELY | same |
| T004 data dirs 0777 | PROVEN | test run red (`FAIL ... daemon-0 and daemon-1 exist`, exit 3), `fef17ecb8` |
| T005 probe picks local-0 | PROVEN | test run red (`FAIL daemon picked: list_providers local-1`) |
| T006 live both_daemons | TEST_AFTER | no red: `bash -n` and `node --check` only; CI evidence not in the log |
| T013 daemons bounded | LIKELY | red on render output only |
| T014 resources override | LIKELY | red on render output only |
| T015 schema refuses `daemons.resources.cpu` | PROVEN | test run red, then green |
| T016 tokens.yaml three bounded | LIKELY | red on render output only |
| T017 live resources check | LIKELY | red shown on synthetic awk input, not on the live script |
| T024 MICOLD_LOCAL_DAEMONS | TEST_AFTER | no cycle-log entry for M3 |
| T025 live count=3 | TEST_AFTER | no cycle-log entry; needs kind |
| T030 sign-in lines (kind test) | TEST_AFTER | no cycle-log entry for M4 |
| T030 sign-in lines (live) | TEST_AFTER | same; needs kind |
| T031 doctor per daemon | NOT_APPLICABLE | characterization test, declared green on purpose (R1) |

Existing tests changed by the feature, none weakened:

- `scripts/tests/local-stack-kind.test.sh:117` (helm argv) gained `--set daemons.count=2`, as T024 requires.
- `local-stack-kind.test.sh:78`: the start-up wait changed from `grep -q 'web client'` to `grep -q 'local-stack: sign in'`. This waits for later output, so it is stricter. It is a synchronisation edit.
- `local-stack-doctor.test.sh`: the stub gained `daemon-1`; every `daemon-0` assertion is kept.
- No skips, filters, exclusions or lowered thresholds.

Cycle-log vs history: the log records limits `6Gi` for T013. The value was raised to `8Gi` by #2420 and the tests and docs now say `8Gi`. Stale, not contradictory.

`tasks.md`: T001 to T033 are ticked, T034 is open by design. Ticks for T024, T025 and T030 have no red behind them.

## Findings

| # | Severity | Finding | Evidence |
|---|---|---|---|
| 1 | HIGH | M3 has no red evidence: T024 and T025 are `TEST_AFTER`; the cycle log has no M3 section | `tdd/cycle-log.md` ends at M2; `1bd0df7c6` |
| 2 | HIGH | M4 has no red evidence: both T030 checks are `TEST_AFTER`; the log has no M4 section | `54cc07c94` |
| 3 | MED | Live checks (T006, T017, T025, T030b) were never run locally and no CI result is recorded for them in the log | `scripts/local-stack-kind-live.sh:60,104-111,116` |
| 4 | MED | `chart-local.test.sh` Python checks (`bounded`, PY7 to PY9) cannot run here: no PyYAML. With helm on PATH, `postgres.password` checks fail with `ModuleNotFoundError`. The M1 and M2 assertions were not observed green or red by this audit | `scripts/tests/chart-local.test.sh:105-113` |
| 5 | MED | The sign-in test pins the full line, including `kept in $data/daemon-<i>`. That is the contract text (cli.md), so it is acceptable, but a reword fails four assertions | `local-stack-kind.test.sh:292-300` |
| 6 | LOW | `sleep 1` retry loop in the live sign-in check (sleepy test); wait on the log line only | `local-stack-kind-live.sh:108` |
| 7 | LOW | Cycle log still says `6Gi` | `tdd/cycle-log.md:50` |

Not smells, for the record: the refusal loop (`for v in 0 9 02 -1 two 1.5`) asserts on every iteration. The `all` helper and `only_probe` are existing helpers, so no bypassed utility. These bash tests follow `scripts/tests/*.test.sh`, the profile's shell-test convention.

## Mutation results

No mutation tool covers bash. Deliberate mutants, one at a time, restored and re-run green (`local-stack-kind.test.sh` rc 0, `local-stack-doctor.test.sh` rc 0, tree clean outside `specs/`). 8 sampled, not exhaustive.

| Mutant | Behavior | Survived | Judgment |
|---|---|---|---|
| `local-stack-kind.sh` `^[1-8]$` to `^[1-9]$` | T024 | No | upper bound pinned by `9` |
| `^[1-8]$` to `^[0-8]$` | T024 | No | lower bound pinned by `0` |
| `daemons.count=$DAEMONS` hardcoded to 2 | T024 | No | caught by count 1 and 3 |
| default `:-2` to `:-3` | T024 | No | caught |
| sign-in loop `DAEMONS - 1` to `- 2` | T030 | No | caught |
| hint always names `local-0` | T030 | No | caught |
| hint always `-c daemon-0` | T030 | No | caught |
| doctor `grep '^daemon-'` to `daemon-0` only | T031 | No | caught |

Not mutated: chart templates and values (T002 to T016, no PyYAML), and the live scripts (need kind).

## Traceability

| Criterion | Tests | Entry point |
|---|---|---|
| FR-001, SC-001 | T002, T004, T006 | chart render and `local-stack-kind.sh` (stubbed); live: CI only |
| FR-002, SC-002 | T024, T025 | `local-stack-kind.sh` yes; live: CI only |
| FR-003 to FR-005, SC-005 | T002, T004, T006 | partly; restart is live only |
| FR-006 | T003 | chart render (Python, not run here) |
| FR-007 to FR-010, SC-003 | T013 to T017 | render yes (not run here); running: CI only |
| FR-011, SC-004 | T030 | kind test yes; live: CI only |
| FR-012, SC-004 | T031 | doctor script yes |
| FR-013, SC-006 | T023 | existing suites |
| FR-014 | docs tasks, no test | docs not tested; none required |

Untested criteria: none. Tests tracing to nothing: none. Claimed tests all exist (greps of `scripts/tests/*.test.sh`).

## What was not audited

- `chart-local.test.sh` Python assertions: not run here (no PyYAML); chart-side mutants were not run.
- The live `local-stack-kind` job and `scripts/local-stack-kind-live.sh`: need kind and a container runtime; no CI result was read.
- Coverage: `mise run coverage-diff` is scoped to Rust only, so it does not apply.
- Docs tasks (T011, T012, T021, T022, T029, T033) and T034 (quickstart results).
- Performance: `local-stack-session-probe.test.sh` takes 68 s; that was not investigated.
- No `test-list.md` exists, so `traces` columns were not checked.
- The working tree had uncommitted edits to `specs/2317-local-kind-daemon-pods/{autopilot,quickstart,spec,tasks}.md` made before this audit.

## Remediation (close unit, 2026-12-13)

- Findings 1 and 2 (T035, T036): red runs recorded after the fact in `cycle-log.md` (M3: 12 FAIL against `4e4b2f2b9^`; M4: 3 FAIL against `39f71e1c0^`). Test-first order still cannot be shown from history (one squash commit per milestone); the red runs show the tests fail without the change.
- Finding 3 (T037): first CI `local stack on kind` run of each milestone PR recorded in `cycle-log.md`, all pass.
- Finding 4 (T038): PyYAML is absent here; the Python checks are green in CI (run 49104567727), recorded in `cycle-log.md`.
- Finding 5: declined. contracts/cli.md fixes the exact start-up summary line and T030 asks for it exactly; a reword is a contract change and should break the test.
- Finding 6: declined. The `sleep 1` retry sits inside a bounded loop of the CI-only live script; changing it needs a live kind run and adds no behaviour this close PR could check.
- Finding 7: done, note in `cycle-log.md`.
