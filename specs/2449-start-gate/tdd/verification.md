---
feature: 2449-start-gate
verdict: FAIL
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md # rubric graded against
verified_at: 05c8b1350 # short SHA audited
behaviors: 12 # no test list exists; units are the code-and-test tasks of tasks.md (T001-T003, T006-T009, T011-T015); T004, T010, T016 are docs, T005 is a mutation proof
proven: 0
likely: 0
test_after: 12 # rule: no red recorded; squashed history cannot show order (see Test-first evidence)
no_test: 0
high_smells: 3
criteria_total: 6 # the six acceptance scenarios of spec.md (US1-1..3, US2-1..3)
criteria_covered: 5 # end to end; US1-3 has a core table only
mutation_score: 15 of 19 caught (79%) # 19 hand-picked deliberate mutants, NOT a tool score; no cargo-mutants installed
mutants_survived: 4 # all four judged real, none equivalent
suite: "core start_gate 12 passed; daemon --test mcp 342 passed (18.7s); 5 shell suites green; full workspace stopped at the first red binary, terminal_history_store (4854 passed, 1 failed, 5 ignored, 3m04s), a /tmp setgid environment failure in a file this feature does not touch"
---

# TDD Verification: Start gate and cap in the runtime (2449)

**Verdict: FAIL.** The decision logic is well pinned, but the live-session counting that
feeds it (FR-005) is tested by nothing: four mutants of it survived. There is also no
test list and no cycle log, and the one red proof on record is a mutation run after the
code landed.

This audit was not independent in one respect only: I did not write these tests. The
feature directory resolved by `check-prerequisites.sh` is `specs/2460-coordinator-pods`
(from `.specify/feature.json`); I audited `specs/2449-start-gate` as the input named,
and the report is written there. `BLOCKED` (rubric: feature has no test list) also
applies; I ran the audit anyway so the findings are not lost. The verdict is not `PASS`
under either reading.

## Test-first evidence

There is no `tdd/test-list.md` and no `tdd/cycle-log.md`. The history is four squashed
PR commits (`b17948da6` #2704, `7909f664e` #2713, `7b1aecdc6` #2736, `05c8b1350`
#2760), so the order of test and source inside a PR cannot be read. The only red-phase
record is `autopilot.yml` line 73-75 (T005): 11 mutations of `start_gate.rs`, two of
which survived and led to one added test. That is a mutation check made after the code
landed, not a failing test written first. Review F3 in `autopilot.yml` (line 347) also
accepted "test-first via commit message (no tdd list in this feature)".

| Unit | Class | Evidence |
| ---- | ----- | -------- |
| T001-T003 (gate table, config, daemon refusal) | TEST_AFTER | `b17948da6` adds code and tests in one squash with no red; T005 mutation proof is post hoc |
| T006 (default flip, fixtures pinned) | TEST_AFTER | no red recorded; the default was flipped to `block` in `7909f664e` and back to `warn` in `05c8b1350` |
| T007 (`capacity` table) | TEST_AFTER | no red recorded; squashed in `7b1aecdc6` |
| T008 (`start_capacity` listed, any role) | TEST_AFTER | no red recorded |
| T009 (daemon `mcp_start_capacity`) | TEST_AFTER | no red recorded |
| T011-T013 (queue pop, bot-live, supervisor) | TEST_AFTER | no red recorded; squashed in `05c8b1350` |
| T014-T015 (skill text, preflight wording) | TEST_AFTER | no red recorded |
| T004, T010, T016 | NOT_APPLICABLE | documentation |

`TEST_AFTER` here is the rubric's rule for "no red recorded". It does not prove the
tests were written second. It says the evidence to show otherwise does not exist.

### Existing tests changed by the feature

No weakened existing test. Checked every removed test line in the three feature
commits (`7909f664e`, `7b1aecdc6`, `05c8b1350`):

- `daemon_config/tests.rs`: the default-mode test was renamed twice and its expected
  mode changed (`warn` to `block` to `warn`). Each change follows a recorded owner
  decision (D7) and the assertion is as strong as before.
- `scripts/tests/supervisor.test.sh`: about 90 cases for `cap` and `gate` removed
  with the commands (FR-009). Replaced by exit-2 cases and three SC-002 search cases
  (lines 65-75). The two `#2602` cases that used `AUTOPILOT_SUP_CAP` were rewritten to
  the ledger cap and a case pins that the variable no longer lowers it (line 498).
- `scripts/tests/autopilot-queue.test.sh`: the six `AUTOPILOT_QUEUE_GATE` cases were
  replaced by 15 cases of `--gate` (lines 53-76), stronger than before.
- No skip, ignore, exclusion, threshold or filter change found.

One observation, not a finding: the deleted cgroup-reading cases (`memory.max` of
`max`, cgroup v1, unreadable files, the shared fixture table) tested the shell
reader. The Rust reader is covered by the earlier memory feature (2383), which I did
not audit.

### tasks.md against evidence

Every task T001-T016 is ticked `[X]`. With no test list there is no `DONE` state to
compare, so I cannot confirm any tick from the lifecycle's own evidence. I did verify
by running that the tests named by T001, T007, T009, T011, T013 exist and pass.

## Findings

| # | Severity | Finding | Evidence |
| - | -------- | ------- | -------- |
| 1 | HIGH | Live-session counting (FR-005) is tested by nothing. Four mutants survived: archived sessions counted, coordinators counted as workers, sessions still starting ignored, and the tool asking as a coordinator instead of a worker. The only test that calls `live_session_counts` compares it to itself with zero sessions | `crates/micold-daemon/src/state.rs:5589`; `crates/micold-daemon/src/facts_readings.rs:111-115` |
| 2 | HIGH | Tautological assertion: `view.verdict == decide(..)` where `decide` is defined as `capacity(..).verdict`, so it can never fail. It looks like the FR-007 agreement check. The real agreement check is the daemon test, which compares the reason text | `crates/micold-core/src/start_gate.rs:134-136` (definition), `:322-326` (assertion). Should instead assert the verdict's check and reason per row (cap refusal naming the live counts), as `six_gib_holds_three_workers_and_the_coordinator` does |
| 3 | HIGH | Conditional logic in the test: `assert_passed_the_gate` only checks the worktree exists `if result["isError"] == false`. On a test host the start usually fails later (no Claude Code), so the "start went through" half is rarely asserted. The unconditional `assert_ne!(code, "no_capacity")` is what actually protects, and the `warn branch blocks` mutant was caught by it | `crates/micold-daemon/tests/mcp/mcp_start_gate.rs:75-83` |
| 4 | HIGH | US1 scenario 3 (3 live workers, one more refused for the cap) has no test through the real entry point. The cap refusal and the free-slot figure are exercised only by the pure function with hand-built `Readings`. The plan accepts this ("a daemon test would need live child processes"), and finding 1 is the price | `crates/micold-daemon/tests/mcp/` has no cap case; `specs/2449-start-gate/plan.md` Tests section |
| 5 | MED | Test-first evidence is absent for the whole feature (see above). No test list, no cycle log; the one red proof is post hoc mutation | `specs/2449-start-gate/autopilot.yml:73-75` |
| 6 | MED | The `/proc/loadavg` reading is asserted by re-reading `/proc/loadavg` in the test (`got.load1.is_some() == read(...).is_some()`): a re-implemented expectation, and it asserts only presence | `crates/micold-daemon/src/facts_readings.rs:116-122`. Predates this feature (#2452) but is the only test of the gate's load input |
| 7 | LOW | Fixture defaults repeated: `Fixture::unconfigured()` then `memory().replace(&Some(sample(..)))` in all nine daemon tests | `mcp_start_gate.rs`, `mcp_start_capacity.rs` |

Properties: the core tests are pure and take 0.00s; the 9 daemon tests take 0.1 to 0.2s;
the shell suites are deterministic (they use fake cgroup files and `--gate` arguments).
The mutation run showed the core tests name what broke (each mutant failed the test
for its own check). No sleeps, no real clock, no network. A test host's real
`/proc/loadavg` is the one environment dependency; `BLOCK` pins `max_load` to
1,000,000 to avoid it, which is sound.

Smell items checked and not found: assertion free, doubled subject, over-mocked
collaborators, self-approving snapshot, empty or skipped tests, assertion roulette
(assertions carry `{out}` or `{workers}w` labels), foreign style, bypassed utility
(the daemon tests use the shared `Fixture`, the core tests the plain `mod tests`
convention).

## Mutation results

Tool: none (`cargo mutants` is not installed; the profile lists it as on demand). I ran
19 deliberate mutants, one at a time, each restored with `git checkout -- <file>`; the
tree was clean after each, and the final re-run was green (core 12 passed, daemon mcp
342 passed). Scope: `start_gate.rs` (11 mutants), `mcp/tools.rs` (5), `state.rs` (3).
Sampled, not exhaustive. `daemon_config`, the shell scripts and the policy table were
not mutated.

Core, run against `cargo test -p micold-core --lib start_gate`; all caught:

| Mutant (`start_gate.rs`) | Caught by |
| ------------------------ | --------- |
| cap `>` to `>=` | `six_gib_holds_three_workers_and_the_coordinator` |
| coordinator slot removed | same |
| coordinator weight 3 | same |
| memory `<` to `<=` | boundary test and facts-agreement test |
| load `>` to `>=` | same |
| free slots `/ 3` to `/ 1` | `capacity_reports_...`, `capacity_carries_a_memory_refusal...` |
| free slots lose the coordinator's slot | `capacity_reports_...` |
| `live_coordinators` forced to 0 | `capacity_reports_...` |
| cap check skipped | table and tiny-limit tests |
| memory floor ignores the setting | three tests |
| load limit cores plus one | two tests |
| default mode `block` | `daemon_config` default test |

Daemon, run against `cargo test -p micold-daemon --test mcp mcp_start_`:

| Mutant | Behavior | Survived | Judgment |
| ------ | -------- | -------- | -------- |
| gate removed from `create_worktree` (`tools.rs:2162`) | T003 | No | caught by two tests |
| gate removed from `create_session` (`tools.rs:2926`) | T003 | No | caught |
| `warn` branch blocks (`tools.rs:1071`) | T003, D7 | No | caught by both default and explicit warn tests |
| `admit` inverted (`tools.rs` start_capacity) | T009 | No | caught by 5 tests |
| `start_capacity` asks as a coordinator, not a worker | T009, FR-008 | **Yes** | Real. A coordinator slot is a third; the view would admit a worker the gate refuses. Existing readings have zero live sessions so the roles agree |
| archived sessions counted (`state.rs:5600`) | FR-005 | **Yes** | Real. Archived sessions would eat capacity |
| coordinators counted as workers (`state.rs:5604`) | FR-005 | **Yes** | Real in intent; no production code stores `Role::Coordinator` yet (spec edge case), so it is latent, but untested |
| sessions still starting ignored (`state.rs:5593`) | FR-005, race edge case | **Yes** | Real. The spec's "two calls at once" edge case depends on it |

The four survivors were run only against `mcp_start_`. A search finds no other caller
of `live_session_counts` in any test, so no other test could catch them.

## Traceability

| Criterion | Tests | End to end |
| --------- | ----- | ---------- |
| US1-1 refuse when short of memory, nothing created | `a_daemon_short_of_memory_refuses_...`, `six_gib_...` | Yes |
| US1-2 `warn` and default `warn` go through | `an_explicit_warn_...`, `with_no_setting_the_default_mode_is_warn_...`, `block_mode_with_room_...` | Yes |
| US1-3 3 live workers, one more refused for the cap | `six_gib_holds_three_workers_and_the_coordinator` | **No** (core table only, finding 4) |
| US2-1 `start_capacity` returns the view, creates nothing | `mcp_start_capacity` (5 tests), `capacity_*` core tests | Yes (but not with live sessions, finding 1) |
| US2-2 `supervisor.sh cap`/`gate` exit 2, no caller | `supervisor.test.sh` lines 65-75 (SC-002) | Yes |
| US2-3 `queue.sh pop --gate` | `autopilot-queue.test.sh` lines 53-76 | Yes |

Requirements without a real test: FR-005 (live AI sessions counted), FR-006 (docs; the
plan says CI checks them, I did not verify that check). FR-001 to FR-004, FR-007 to
FR-009 each have a test that failed under mutation. Tests tracing to nothing: none
found; there is no `traces` column to check.

## What was not audited

- Mutation was by hand on a sample of 19; no mutation tool ran. `daemon_config` parse,
  `mcp/policy.rs`, `mcp/errors.rs`, `queue.py`, `bot-live.sh`, `preflight.sh` and the
  skill text were not mutated.
- The full workspace suite did not complete: cargo stopped at `terminal_history_store`
  (`/tmp` setgid gives mode 2700, a documented sandbox failure in
  `autopilot.yml:127`), so the binaries after it were not run in the full run. The
  affected core, daemon `mcp` and shell targets were run on their own and are green.
- Coverage (`mise run coverage-diff`) not run (`cargo-llvm-cov` not installed).
- The acceptance suite (`sandbox_real_*`) and CI jobs (fmt, clippy, 35-target client
  gates) not run.
- Documentation tasks (T004, T010, T016) and the reworded skill text were not graded.
- Whether the default `warn` leaves the cap unenforced until M5 is a product decision
  (D7), not a test finding; I did not assess it.
- The smell pass was done by me, directly, not by a fresh-context subagent.
- Cgroup reading in `micold_core::memory` (feature 2383) is out of scope.

## Remediation (close PR)

F1, F2, F3, F4 and F6 are fixed in the close PR (tasks T017 to T021): each new test was shown failing
against the matching mutant before the original was restored. F5 stays: the history is squashed and
cannot be repaired, so the next feature runs `/speckit.tdd.plan` first (T022). The verdict above is the
audit at `05c8b1350`; the findings it names are closed by the close PR's tests.

Mutant runs for T017 to T021 (all failed the new test, then restored): archived session counted, coordinator
counted as a worker, `starting` session ignored, `start_capacity` asking as a coordinator, and the cap
comparison `>` to `>=` in `start_gate.rs`.
