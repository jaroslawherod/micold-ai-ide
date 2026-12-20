---
feature: 2460-coordinator-pods
verdict: FAIL
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md # rubric graded against
verified_at: a3b78fa42 # short SHA audited (branch close-2460)
scope: M4 diff (521f5ddd6^..521f5ddd6, squashed) and M5 diff (521f5ddd6..a3b78fa42); M1-M3 acceptance coverage only
behaviors: 24 # derived from tasks.md/cycle-log (no tdd/test-list.md exists): M4 T033-T040 (9), M5 T041-T048 (8) cycle-log entries, see table
proven: 0 # no per-behaviour test-list ids; nothing PROVEN by the rubric's strict definition for M4
likely: 14
test_after: 7 # M4 (5) + M5 (2): no red recorded
no_test: 0
high_smells: 0
criteria_total: 6 # US6 acceptance scenarios (the M4/M5 criteria)
criteria_covered: 6
mutation_score: not run # cargo-mutants not installed; 2 deliberate mutants only
mutants_survived: 1 # killed by V1's test in the close unit
suite: targeted only, not workspace: state_area 16 passed (2m44s incl. build); daemon lib area_backup 13 passed
---

# TDD Verification: Coordinator pods (#2460), M4 and M5

**Verdict: FAIL.** Seven behaviours have no recorded red (TEST_AFTER by the rubric, fail closed), and one
deliberate mutant in a DONE behaviour (`StateArea::restore` of an area whose worktree is lost) survived. No existing
test was weakened, no HIGH smell was found, every US6 scenario has a test through the real entry point.

Not independent in one respect: this audit read the cold files, but the smell pass was done by one reader
(no subagent), sampling the new tests rather than reading all of the ~2,000 added test lines.

## Test-first evidence

`tdd/test-list.md` does not exist, so behaviours are the cycle-log entries and tasks. M4 was squashed
(`521f5ddd6`), so its order cannot be shown by history: best class is LIKELY. M5 history is not per-cycle
(`1a2c67479`, `21eb8210e`: tests and code in one commit each), so M5 reds are also LIKELY, not PROVEN.

| Behaviour | Class | Evidence |
| --- | --- | --- |
| M4 daemon timing: 5 s quiet, 30 s max wait, due-after-link, capability gate, bundle guard (T035/36) | LIKELY | cycle 18 re-takes red against stubs; written after the code (order not provable) |
| M4 parts, join, cap, budget, ordering on the link (review fixes) | LIKELY | cycle 18 red outputs recorded; squashed |
| M4 core `picture_bytes::option` and `CoordinatorAreaBundle` serde, version bump (T033/34) | TEST_AFTER | cycle 17: "red runs were not taken separately"; only the pin shows `left: 119, right: 118` |
| M4 `StateArea::bundle` and over-cap result (T035/36) | TEST_AFTER | no red (drift-M4.md *TDD red evidence*, accepted) |
| M4 dirty marks on watcher commit, creation and ledger write (T036) | TEST_AFTER | same |
| M4 SQL store: upsert, over-cap cause kept, delete, reopen, current-instance guard (T037/38) | TEST_AFTER | same |
| M4 `get_coordinator_runtime.backup` view, removal deletes backup (T038) | TEST_AFTER | same |
| M4 kind e2e C4 backup wait, user guide (T039/T040) | NOT_APPLICABLE | shell and docs; cluster run is CI's |
| M5 core `AreaFate` briefing sentences, routing `ORCHESTRATOR_ONLY` (T041/42) | LIKELY | red against stubs recorded; history not per-cycle |
| M5 serde of restore frames, version bump (T041/42) | LIKELY | red by not compiling (variant absent), recorded |
| M5 `StateArea::restore`, link arm in `server.rs` (T043/44) | LIKELY | red against stub and "Elapsed(())" recorded |
| M5 `coordinator_hooks` restore flow (parts, no-answer rule, fate) (T045/46) | LIKELY | 4 of 7 FAILED against stubs recorded; the other 3 not named |
| M5 recovery and failed-restart restore in `coordinator_pods.rs` (T045) | LIKELY | red with restore skipped, recorded |
| M5 unreadable backup fails the start (review fix) | LIKELY | red recorded (`stored_backup` err assertion) |
| M5 `set_restore_failed` store test | TEST_AFTER | log: "red by not compiling only" |
| M5 `the_announced_capabilities_include_the_area_restore` | TEST_AFTER | log: not red first |
| M5 kind C7 restore check, user guide (T047/48) | NOT_APPLICABLE | shell and docs |
| M1-M3 (cycles 1-16) | see Traceability | not graded for order: out of scope; noted below |

(The front-matter counts group the rows above; `proven: 0` because history never shows a test commit before its
code in either milestone.)

Existing M1-M3 observations only (not graded): cycles 1 and 4 record no red; cycle 3, 5 and 12 are red by mutation;
cycle 11's refused-session test was written with the fix and red-proven later (review B F4).

### Tests that already existed

No weakened test found in either diff. Changed assertions, all legitimate and each recorded:

- `crates/micold-core/tests/protocol_roundtrip.rs` and `schema_hash.rs`: version pin 118 to 119 to 120 (the pins' purpose).
- `crates/micold-daemon/tests/state_area.rs:114,177`: `area.watch()` gains the `DirtyAreas` argument (signature only).
- `crates/micold-daemon/tests/orchestrator/coordinator_pods.rs` (M5): `assert_eq!(view["briefing"], briefing)` became
  `starts_with(briefing)` plus `contains("state area is gone")`, `backup` null, `attempts == 1`: the briefing is now
  prefix-plus-sentence by design (drift-M5.md *LOST text*); net stronger.
  Same at the restart test (`running["briefing"] == view["briefing"]` to prefix form).
- `crates/micold-core/src/orchestrator/briefing.rs`: the `LOST` text and its `contains("gone")` assertion replaced by
  the `AreaFate` sentences with new tests (drift-M5.md). No `#[ignore]`, skip, `todo!` or config exclusion added.

## Findings

### A. Test-strength (add no behaviour)

| # | Sev | Finding | Evidence |
| --- | --- | --- | --- |
| 1 | HIGH (surviving mutant in a DONE behaviour) | `restore()` branch for an area whose worktree is lost but whose history is present (`self.has_history()`) is untested: deleting `\|\| self.has_history()` leaves all 16 `state_area` tests green. The branch also calls `repair()`, which no test reaches via restore. | `crates/micold-daemon/src/state_area.rs:281-286`; T043 / drift-M5.md "An area whose worktree is lost ... counts as existing" |
| 2 | MED | Seven behaviours with no recorded red (see TEST_AFTER rows). For M4 the squash makes it unrecoverable; strength is the only remaining evidence. | drift-M4.md; cycle-log.md:208-211, 246 |
| 3 | MED | Re-implemented expectation: `with_no_answer_the_start_that_needs_the_area_decides_restored_or_gone` and `a_first_start_that_tried_a_restore_...` build the expected briefing with `AreaFate::append_to`, the function the code under test calls, so a wrong `append_to` shows in both. Mitigated: the sentences are pinned by core `briefing` tests and by the full-stack `coordinator_pods.rs` `contains("restored from its last backup")`. | `crates/micold-daemon/src/orchestrator/coordinator_hooks.rs:1201-1218,1228,1237` |
| 4 | MED | Conditional logic in a test: the race test branches on the outcome (`match restored`), asserting the branch taken. Each branch asserts, so it cannot go vacuous, but the loop of 4 gives no assurance both branches are ever taken (a scheduling-dependent test; passes either way). | `crates/micold-daemon/tests/state_area.rs` (`a_start_racing_a_restore_finds_the_area_the_restore_made_or_keeps_its_own`) |
| 5 | LOW | Magic values: `BACKUP` hash constant and `(0..10)` / part size 4 are explained only by the test name. | `coordinator_hooks.rs:1086,1094-1098` |
| 6 | LOW | `an_unreadable_backup_fails_the_start_...` checks `stored_backup` in isolation; the "retried next tick" half of the review fix is covered only in drift prose, not a test. | `coordinator_hooks.rs:1003-1009`, drift-M5.md *Unreadable backup* |

Properties: no real clock or sleep seen in the sampled tests (`start_paused`, manual clock); the state_area suite runs in 6 s;
the orchestrator tests use polling `runtime_when` / `backup_when` waits with bounds, not fixed sleeps. Isolation: temp dirs everywhere.

### B. Unbuilt behaviour

| # | Sev | Finding | Evidence |
| --- | --- | --- | --- |
| 7 | MED | No `tdd/test-list.md` for the feature, so no behaviour ids or `traces`; the milestone claims in `tasks.md` cannot be checked mechanically. | `specs/2460-coordinator-pods/tdd/` holds only `cycle-log.md` |
| 8 | MED | The three "Review A/B" claims that no-answer rule, PROTOCOL parts and cap checks are exercised on a cluster are CI-only (`run-e2e` kind C4/C7); nothing here ran them. | tasks.md T039, T047 |

No test asserts that a restore failure leaves a Running pod untouched and retried (F6 above is the same gap seen from the
other side); this is part of the unbuilt-behaviour record only if the spec requires it (drift-M5 says "retried next tick": FR text not found requiring a test).

## Mutation results

`cargo-mutants` is not installed: **not run**. Two deliberate mutants only, each restored and the suite re-run green
(tree clean: `git diff -- crates` empty; `state_area` 16 passed, `area_backup` 13 passed). Sampled 2 behaviours; not exhaustive.

| Mutant | Behaviour | Survived | Judgment |
| --- | --- | --- | --- |
| `state_area.rs:281` drop `\|\| self.has_history()` | M5 `restore()` existing-area guard (FR-024) | **Yes** | Real gap, finding 1 |
| `orchestrator_link/area_backup.rs:135` `.min(` to `.max(` | M4 backup due time (FR-022, 5 s / 30 s) | No (3 tests failed) | Boundary pinned |

## Traceability

Real entry point = the orchestrator's `/api/ws` or the daemon link, with a real `StateArea`.

| Criterion | Tests | End to end |
| --- | --- | --- |
| US6.1 backup within 30 s, survives restart | `coordinator_area_backup::a_real_daemons_commit_is_backed_up_and_survives_a_restart`; lib `area_backup` timing tests | Yes (ws plus link, real git) |
| US6.2 restore with history and briefing | `coordinator_pods::a_lost_pod_with_a_backup_comes_back_with_its_area_restored`, `a_failed_coordinator_started_again_gets_its_backup_restored`, `a_backup_stored_before_an_orchestrator_restart_is_restored_after_it`; `state_area::a_restore_into_an_empty_data_dir_...` | Yes |
| US6.3 over-cap keeps previous, restored | `coordinator_area_backup::an_over_cap_notice_keeps_the_bytes_and_a_later_bundle_clears_it`; the over-cap case in the `coordinator_pods` restore test (per drift-M5.md) | Yes |
| US6.4 no backup: gone | `coordinator_pods` recovery test (`state area is gone`, `backup` null); `coordinator_hooks` unit tests | Yes |
| US6.5 foreign daemon not stored | `coordinator_area_backup::only_the_current_instances_daemon_is_backed_up` | Yes |
| US6.6 removal deletes backup | `coordinator_area_backup::removing_the_coordinator_deletes_its_backup` | Yes |

Test names above were confirmed to exist by grep; the over-cap-in-restore and `restore_failed` assertions were
read via the diff, not each re-run. Untested criteria: none. Tests tracing to nothing: none found.
M1-M3 (US1-US5): `tasks.md` T001-T032 all ticked and each names a test task with a matching cycle-log entry
(cycles 1-16); acceptance-criteria coverage per `tasks.md` Milestones "Satisfies", not independently re-mapped test by test.

## Remediation tasks

Blocking (the feature is not done for TDD until V1 and V2 are cleared):

- [x] V1 [US6] Finding 1: add a `state_area.rs` test: build an area, remove its worktree directory (history and `state` branch kept), `restore(&bytes)` gives `Restore::Existing { head }` equal to the area's `state` head and the worktree exists again. Proof: `scripts/build-lock.sh cargo test -p micold-daemon --test main state_area` passes, and deleting `|| self.has_history()` at `state_area.rs:281` makes it fail (restore after).
- [ ] V2 [US6] Finding 2: for the seven TEST_AFTER behaviours (core serde of `CoordinatorAreaBundle` and `picture_bytes::option`, `StateArea::bundle`, dirty marks, the backup SQL store and view, `set_restore_failed`, the restore capability announcement), take a red by mutation (drop the guard or return a constant, one at a time), record command and failure in `tdd/cycle-log.md`, restore, re-run green. Proof: a cycle-log entry per behaviour with the failing test name.

Test-strength:

- [ ] V3 Finding 3: pin the expected briefing text literally (or only the fate's distinguishing words) in `coordinator_hooks.rs` tests instead of `append_to`. Proof: `cargo test -p micold-daemon --lib coordinator_hooks`.
- [ ] V4 Finding 4: make the race test deterministic per branch (assert both outcomes are reachable via a barrier or split into two tests with a forced order). Proof: `... --test main state_area` run 20 times green.
- [ ] V5 Finding 6: add a unit test that an unreadable backup on a Running pod leaves state and attempts unchanged and retries. Proof: `--test orchestrator coordinator_pods`.

Unbuilt behaviour:

- [ ] V6 Finding 7: write `tdd/test-list.md` mapping T033-T048 and US6.1-6.6 to the tests in Traceability, so the next audit has behaviour ids.

## What was not audited

- Mutation testing with a tool: not run (cargo-mutants absent, not installed). Only 2 deliberate mutants; the SQL current-instance guard, the 64 MiB budget and the join logic were not mutated.
- Coverage: not run (`mise run coverage-diff` not available/heavy).
- M1-M3 tests: only acceptance coverage via cycle-log and tasks; no smell pass, no red-order grading.
- The workspace-wide suite and the kind e2e (C4, C7) were not run; CI owns them. Only targeted `state_area` and `area_backup` tests ran.
- Not every added test line was read: read in full were `state_area.rs` M5 tests and `coordinator_hooks.rs` tests; `one_session_per_worktree.rs`, `coordinator_area_backup.rs`, `coordinator_pods.rs` and `coordinator_runtime_store.rs` were sampled by diff and name only (no smell verdict on them).
- Performance and load behaviour (4 MiB cap timing, link pacing): no test, not assessed.
- `drift-M4.md` showed as modified in the working tree before this audit began; left as found.
- `tasks.md` was not touched (remediation lives here, V1-V6; no `Phase N` section appended).

## Close-unit remediation (2026-12-20)

- **V1 done.** `tests/state_area.rs` `an_area_with_a_lost_worktree_and_its_history_is_repaired_not_restored`:
  green (`--test main state_area::` 17 passed); red with `|| self.has_history()` dropped at
  `state_area.rs:281` (panicked at `tests/state_area.rs:371`, the `Restore::Existing` assertion), source
  restored. The surviving mutant is killed. Cycle-log entry *close unit*.
- **V2 follow-up.** The M4 reds are not recoverable from the squash (accepted in drift-M4.md, *TDD red
  evidence*); taking them by mutation afterwards adds evidence, not behaviour. Ledger `followups`.
- **V3 declined.** The test's job is which fate a start gets; the two fates give different strings, so a
  wrong choice fails, and the sentences themselves are pinned literally by the core `briefing` tests and
  `coordinator_pods.rs` (finding 3 says so: mitigated).
- **V4, V5, V6 follow-up** (ledger `followups`): a deterministic race test per outcome, a test of an
  unreadable backup on a Running pod, and `tdd/test-list.md`. None adds behaviour.

The verdict stays FAIL on the rubric's strict TEST_AFTER count; the close accepts it on the record above
(no untested criterion, no surviving mutant left in the sample).
