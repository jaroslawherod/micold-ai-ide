---
feature: 2061-web-desktop-parity
verdict: FAIL
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md # rubric graded against (no override or preset exists)
verified_at: 318a869dc
behaviors: unlisted # no tdd/test-list.md; the cycle log is the only per-behaviour source
proven: 0 # no behaviour could be PROVEN: history is one squashed commit per PR, red mostly not recorded
likely: ~45 # cycle-log rows with a recorded red (compile or assertion), order not corroborated by history
test_after: ~45 # cycle-log rows that state "no red run" / "written with the code"
no_test: 0 known
high_smells: 0 found in the sampled files (smell pass was sampled, not exhaustive)
criteria_total: 6 SC + 4 US (FR-001..FR-040 not enumerated one by one)
criteria_covered: 6 SC have a test file; SC-001..SC-004 e2e not run here
mutation_score: unmeasured # no cargo-mutants installed; 4 deliberate mutants, 3 caught, 1 hang
mutants_survived: 0 # one inconclusive (hang)
suite: client jest 864 passed 0 failed 44s; core --lib client_api 63 passed; daemon orchestrator ws_ 123 passed 2 ignored (store tests, not this feature) 12s
---

# TDD Verification: Web client replaces the desktop app (#2061)

**Verdict: FAIL.** The cycle log itself records that roughly half the behaviours (M1b, M3d, M4b-c1, M5d2-M5e3, M6a2, M6a3, M6c1) were written with their code and never seen red, which is `TEST_AFTER` by the rubric. The feature also has no `tdd/test-list.md`, so the audit is weaker on ordering than a planned run. The audit was run from a fresh session and did not write the feature's tests.

## Test-first evidence

Git history cannot show ordering: each milestone lands as one squashed PR commit (`#2061 ... (#NNNN)`), so nothing is `PROVEN` from history alone. The cycle log wins where it is specific.

| Group (cycle-log section) | Class | Evidence |
|---|---|---|
| M1b T012-T015 | TEST_AFTER | "Not run ... one commit (94fc07d)"; log admits no red |
| M1c T018-T028 | LIKELY | red messages recorded; e2e T028 not run locally |
| M2 T031-T042b | LIKELY | red/green commit pairs named (fb52f58/adaf4a6, ...); not re-checked, squashed |
| M3a, M3b | LIKELY (T049/T050 TEST_AFTER) | reds recorded; T049/T050 "not run red" |
| M3d T058-T060, M4b T068-T071, M4c1 T073-T075, M5d2 T105-T108, M5e2 T113-T115, M5e3 T117-T120 | TEST_AFTER | "written with the code, no separate red run"; M5e3 has an explicit red-run waiver |
| M5e4-M5e6b | mixed | compile-only reds, waivers for mock/i18n parts; T133 has a real red |
| M5f1-M5g3a | LIKELY | red by stashing source recorded per fix; T144-T146, T156, T160, T203, T224 TEST_AFTER |
| M6a2, M6a3, M6c1 | TEST_AFTER | "Note: M6a2's tests were written together with the code" |
| M6a2b, M6a3b, M6b, M6c2 (T256-T257), M6c3-M6c3c | LIKELY | reds observed, many "after the fact" via reverting source |

Reds taken "after the fact" by reverting source are credible evidence the tests bite, but they are not test-first and are classed `LIKELY`/`TEST_AFTER`, not `PROVEN`.

Existing-test audit (all 50 `#2061` commits, removed assertion lines under `apps/client/tests`, `packages/protocol/tests`, `e2e`, `crates/*/tests`): no skip, `.only`, `#[ignore]`, `todo`, threshold or exclusion added. Removed assertions were checked in five commits: `27d022bfb` (message text updated, new tests added), `3fe3a7044` (state shape extended), `d37559674` (selector narrowed from role to testid), `03679d5f4` (flaky time-dependent assertion replaced by a frozen clock and an exact string, stronger), `84e149bc7` (SessionContent assertions removed when the view was replaced by the transcript view; the replaced behaviours are covered in `tests/transcript`, not re-verified line by line). No weakened existing test found. Not every removed line in the range was read.

`tasks.md` against the cycle log: 224 ticked, 1 unticked (`T250`, `tasks.md:800`) while the M6c1 behaviours are recorded as green: the mild inverse case.

## Findings

| # | Severity | Finding | Evidence |
|---|---|---|---|
| 1 | HIGH | No `tdd/test-list.md`: behaviours, states and `traces` are not recorded, so traceability and per-behaviour classification cannot be mechanical | `specs/2061-web-desktop-parity/tdd/` holds only `cycle-log.md` |
| 2 | HIGH | About half the behaviours are `TEST_AFTER` by the log's own admission | `tdd/cycle-log.md:9-11, 54-56, 90-94, 100-102, 118-121, 128-132, 138-141, 309-317, 323-325, 329-332` |
| 3 | HIGH (unmeasured) | SC-002 (p95 under 100 ms), SC-003, SC-004, SC-001 are asserted only by stack e2e that was not run here (no Playwright browsers), and Firefox/WebKit never run locally | `apps/client/e2e/stack/terminal.spec.ts`, `stack.spec.ts`; `cycle-log.md:342, 366` |
| 4 | MED | T250 unticked though its behaviours are DONE | `tasks.md:800` |
| 5 | MED | Sleepy test: fixed 300 ms sleep before relinking a daemon, and a 50 ms poll | `crates/micold-daemon/tests/orchestrator/ws_setup.rs:218, 362` |
| 6 | MED | Mutant `>` to `>=` at `terminal.rs:151` made the `orchestrator::` lib run hang past 500 s, so the boundary is not pinned by an assertion (a hang is not a specific failure) | `crates/micold-daemon/src/orchestrator/terminal.rs:151`, test at `:366` |
| 7 | LOW | Several rows "not seen red" and waived for compile-only reds (M5e3, M5e6b): the tests are real, but the loop did not enforce the discipline | `cycle-log.md:143, 201` |

No HIGH test smell (tautology, assertion-free, vacuous) was found in the files read for the mutants and in the sampled `ws_*` and `TerminalView` tests, but the smell pass was not run over every file (see below), so `high_smells: 0` is not a clean bill.

## Mutation results

No mutation tool installed. Four deliberate mutants, one at a time, restored with `git checkout --` and verified clean (`git status` empty; `TerminalView` suite 24 passed; `orchestrator::terminal` 3 passed).

| Mutant | Behaviour | Caught | Judgment |
|---|---|---|---|
| `authz.rs:18` `may_drive` always true | FR-008 refusal for a daemon the viewer does not see | Yes: `an_unknown_or_invisible_daemon_may_not`, `ws_drive::a_write_request_for_a_daemon_the_viewer_does_not_see_is_refused` and 3 more | pinned at unit and wire level |
| `terminal.rs:151` `>` to `>=` | 1 MiB backlog cap, `terminal_gap` (FR-005/012) | Inconclusive: run hung past 500 s and was killed | not a clean assertion failure, finding 6 |
| `TerminalView.web.tsx:31` drop `\x9b` strip | paste marker injection | Yes: `strips nested paste markers too` | pinned |
| `TerminalView.web.tsx:31` drop `\r?\n` to `\r` | paste line ends as Enter (US1 scenario 5) | Yes: 2 tests | pinned |

Sampled 4 behaviours of roughly 150; not exhaustive. Coverage not run.

## Traceability

| Criterion | Tests | End to end |
|---|---|---|
| SC-001 start/run/end | `e2e/stack/stack.spec.ts`, `e2e/pseudo.spec.ts` | Yes, not run here |
| SC-002 echo latency | `e2e/stack/terminal.spec.ts` (p95) | Yes, not run here |
| SC-003 resize | `e2e/stack/terminal.spec.ts` | Yes, not run here |
| SC-004 marker stream | `ws_terminal.rs` (contiguous `pos`, gap, resume), `e2e/stack/terminal.spec.ts` | Yes (daemon level run: pass) |
| SC-005 pseudo-locale | `e2e/pseudo.spec.ts`, `tests/i18n` (jest, pass) | Yes (jest only here) |
| SC-006 inventory | plan.md *M5g4* sign-off, not a test | n/a |
| US1-US4 / FR-001..FR-040 | per-milestone tests in the cycle log | not mapped one to one: no test list |

Untested criteria: none found by file, but FR-level mapping was not done. Tests tracing to nothing: not assessable without a list.

## What was not audited

- No `test-list.md`: no per-behaviour `traces`, no FR-by-FR mapping.
- Playwright e2e (mock and stack, all browsers) not run; latency, resize and marker-stream criteria rest on the cycle log's word.
- Full Rust workspace, clippy, fmt and `scripts/tests/*.test.sh` not run (instructed: no whole-workspace runs). Run: client jest full, core `client_api` lib, daemon `orchestrator ws_` only.
- Smell catalogue applied to a sample of about six test files, not all ~100 new or changed files; delegation to a subagent was not used.
- Mutation tooling (`cargo-mutants`, Stryker) not available; coverage not run; speed and flake behaviour measured only by a single run.
- Git ordering of test vs source not checked per commit (history is squashed per PR).

## Dispositions (close-out, 2026-12-05)

The verdict above stands as audited at 318a869dc; this section records what the close-out PR #2173
did with each finding. Tasks T270 to T275 in `tasks.md` point here.

1. **Finding 1 (no `tdd/test-list.md`): waived.** The feature ran 47 milestones before the TDD
   extension's test list was part of the flow; a list written now from the cycle log would restate
   it and could not show ordering, which is what the list is for. Traceability stands on
   `tasks.md` (each task names its US/FR/SC) and on `tdd/cycle-log.md` (each row names its test).
   A later feature starts from `/speckit-tdd-plan`. Signed: close-out unit, run #2061.
2. **Finding 2 (TEST_AFTER): partly redone, the rest waived.** History is one squashed commit per
   PR, so test-first order cannot be shown after the fact. M6c1 (T238), the group the late reviews
   named, now has reds after the fact for all three tests (cycle log, *M6c1*), and its late-review
   fixes were written red first. The other TEST_AFTER groups (M1b, M3d, M4b, M4c1, M5d2, M5e2,
   M5e3, M6a2, M6a3) are waived: each was reviewed and merged green, and a red-after-the-fact run
   per group adds evidence that the tests bite, not test-first order; mutants in this audit were
   caught where tried. Signed: close-out unit, run #2061.
3. **Finding 3 (stack e2e not run here): measured by CI.** CI run 47532954764 on main 2b79c5240,
   job `web client e2e on the real stack` (145714064245): 57 passed, `stack.spec.ts` and
   `terminal.spec.ts` on chromium, firefox and webkit, including SC-001 (3.5-3.7 s), SC-002 (200
   keystrokes, p95 under 100 ms), SC-003 and SC-004 (marker stream with mid-stream attach and a
   forced reconnect).
4. **Finding 4 (T250):** ticked; the late M6c1 reviews ran and their findings are fixed in #2173.
5. **Finding 5 (sleepy test):** the fixed 300 ms sleep in `ws_setup.rs` is now a wait until a
   second client reads `daemon_unreachable` (bounded by 15 s). The 50 ms poll in
   `forget_daemon`'s test already waits on a condition (the daemon listed offline) under a 15 s
   bound, so it stays. `ws_setup` passed 5 of 5 runs.
6. **Finding 6 (boundary):** `more_than_a_mib_unsent_becomes_a_gap` fills a bounded 16 chunks and
   asserts exactly `UNSENT_CAP` is held before the chunk that overflows. The `>=` mutant at
   `terminal.rs:151` now fails `exactly the cap is held` (`left: 0`, `right: 1048576`) in 0.13 s.
7. **Finding 7 (LOW):** no change; covered by 2.
