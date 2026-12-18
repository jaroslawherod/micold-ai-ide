---
feature: 2673-premerge-check
verdict: PASS # remediated 2026-12-18 (T018-T021); FAIL at 14f44052c
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md # rubric graded against
verified_at: 14f44052c # short SHA audited
behaviors: 16
proven: 0
likely: 15
not_applicable: 1
test_after: 0
no_test: 0
high_smells: 0
criteria_total: 9
criteria_covered: 9
mutation_score: unmeasured # no mutation tool for shell; 7 deliberate mutants, 6 caught, 1 survived
mutants_survived: 0 # R3 mutant killed by the T018 case (was 1)
suite: premerge-check.test.sh 73 passed 0 failed; verdict-guard.test.sh 79 passed 0 failed (after remediation)
---

# TDD Verification: premerge-check (#2673, M1 and M2)

**Verdict: PASS after remediation (2026-12-18, T018-T021); FAIL as audited at 14f44052c.** At audit a deliberate mutant survived inside a DONE behavior (R3): dropping the detached-head
guard on the PR-link repair path of `ledger-repair.sh` leaves all 69 + 79 cases green.

Not an independent audit of authorship: the unit that wrote the tests did not run this audit, but the
cycle log is self-reported and the history is squashed (see Test-first evidence).

## Test-first evidence

History is one squash commit per milestone (M1 `9ca650712`, M2 `14f44052c`), so order inside a milestone
cannot be shown from git. Per the rubric that caps every behavior at `LIKELY` when the log records a red.

| ID | Class | Basis |
|---|---|---|
| B1 | NOT_APPLICABLE | structural move, green before and after (cycle 1) |
| B2 | LIKELY | characterization; log records a mutant that failed the cases, no red (green by definition) |
| U1 | LIKELY | red `77 cases, 2 failed` recorded (cycle 2) |
| A1-A5, U2 | LIKELY | red 1 (exit 127) and red 2 (stub, `32 failed`) recorded (cycle 3) |
| A6 | LIKELY | passes at first run by design; mutant `verdict-stale) code=0` recorded as caught (cycle 4). No red: it is parity over existing code |
| R1-R4 | LIKELY | red `67 cases, 16 failed` recorded (cycle 5) |
| L1 | LIKELY | red `79 cases, 2 failed` recorded (cycle 6) |

Existing tests: M1 moved fixtures out of `verdict-guard.test.sh` (diff shows only the `. autopilot-fixtures.sh`
source line removed there, the rest moved to `scripts/tests/lib/verdict-fixtures.sh`); M2 only added cases and a
`gh pr list` stub arm. No assertion removed or loosened, no skip, no threshold change. No weakened tests.

tasks.md vs test list: T001-T017 all `[X]`; every behavioral task maps to a DONE behavior. T014-T016 (prose and docs)
have no behavior id and no test (see finding 2).

## Findings

1. **HIGH, surviving mutant in DONE behavior R3.** `scripts/autopilot/ledger-repair.sh:46` (`[ -n "$branch" ] || no
   "the PR link is missing and ... detached head"`) replaced by `true || ...`: 69 and 79 cases pass. The only
   detached-head cases (`scripts/tests/premerge-check.test.sh:188-189`) hit the `worktree_branch` path (line 39).
   With the guard gone, `gh pr list --head ""` runs; the outcome depends on real `gh`, which the stub does not model.
   Should assert: a detached worktree with a derivable-looking unlinked reviewed milestone gives exit 3 and an
   unchanged file.
   **Remediation (T018):** case "repair: a detached head with the PR link missing is not derivable" (exit 3, file unchanged) clears it. The mutant (guard at `ledger-repair.sh:46` deleted) is now killed: that case fails, 1 of 73.
2. **MED, FR-007 and FR-009 untested.** The merge-task loop (3 attempts, slug-to-action map, `blocked` message) lives in
   `.claude/skills/speckit-autopilot/tasks/premerge.md`, prose only. tasks.md says review B checks it; nothing
   mechanical confirms each slug of the contract has an action. (A slug-coverage grep of `premerge.md` against the
   13 failure slugs passes today, by hand, one-off.)
   **Remediation (T019):** a static case parses the slugs from the contract and requires each in `premerge.md`.
3. **MED, SC-005 and FR-011 untested.** The 10-line `CLAUDE.md` bound is not asserted (currently 6 lines, OK).
   **Remediation (T020):** a static case asserts the section has 1 to 8 body lines.
4. **LOW, `tdd/test-list.md` has no rows for T014-T016, and `updated_at` still names `ceb31570c`.**
   **Remediation (T021):** rows M1-M3 added to `tdd/test-list.md`, `updated_at` set to 2026-12-18.
5. **LOW, assertions on exact output.** Detail lines (`^carried $H -> $P1$`) are exact strings; acceptable, they are the contract in `contracts/premerge-check.md`.

Smell pass (rubric catalogue, both suites read in full for new cases): no assertion-free, tautological, vacuous or
conditional-in-test cases found. Style matches `verdict-guard.test.sh` (`check` helper, `new_repo`, stubbed `gh`,
shared `scripts/tests/lib/verdict-fixtures.sh`, not hand-rolled). The `gh` stub is a double at the boundary only; the
scripts, `schema.sh`, `git` and a throwaway repo are real. Properties: deterministic, isolated (tmp repos), 14.6 s.
`agree` helper contains an `if` but it computes a string that the case asserts, so it is not conditional assertion.

## Mutation results (deliberate mutants, 7 sampled, no tool)

| # | File | Mutant | Caught by |
|---|---|---|---|
| 1 | premerge-check.sh | `verdict-not-approved` exit 13 to 0 | 4 premerge cases |
| 2 | premerge-check.sh | ledger-mismatch comparison inverted | 24 premerge cases |
| 3 | premerge-check.sh | `carried` answered as `ok` | 1 premerge case |
| 4 | ledger-repair.sh | "several targets" guard removed | 1 premerge case |
| 5 | ledger-repair.sh | detached-head guard on PR link removed | **SURVIVED** (finding 1) |
| 6 | ledger-repair.sh | "only open PR" guard removed | 2 premerge cases |
| 7 | wait-merge.sh | log dir renamed | 2 verdict-guard cases |

Each mutant restored from a copy; both suites re-run green afterwards (69 and 79 cases), `git diff -- scripts` empty.
Sampled behaviors: A2, A1, R3 (x3), L1. Not sampled: A3-A6, R1, R2, R4, U1, U2.

## Traceability

| Criterion | Tests | Entry point |
|---|---|---|
| US1 AS1-2, FR-002, FR-006 | A1 | `premerge-check.sh` |
| US1 AS3-6, FR-002/3/4/7a/10, SC-001 | A2, A3 | `premerge-check.sh` |
| US1 AS7, FR-001 | A4 | `premerge-check.sh` |
| SC-003 | A5 | `premerge-check.sh` |
| US3 AS1, SC-002 | A6 | check and guard |
| US3 AS2, FR-005 | U1, U2, B2 | static greps and guard |
| US2 AS2, FR-008 | R1-R4 | `ledger-repair.sh` (mutant 5 shows gap) |
| US4 AS3, FR-012 | L1 | `wait-merge.sh` |
| FR-007, FR-009, US2 AS1,3-5 | none mechanical | prose only (finding 2) |
| FR-011, SC-005 | none | finding 3 |
| FR-013 (dogfood) | by design a run-time check | not a test |

Every `traces` target exists and runs. No test traces to nothing.

## What was not audited

- Mutation beyond 7 hand-picked mutants; U1, U2, A3-A6, R1, R2, R4 not mutated.
- Coverage (`mise run coverage-diff` is Rust-only; no shell coverage).
- Rust workspace suite (out of feature scope; CI is the gate).
- Real `gh` behavior of `gh pr list --head ""`; the stub is the only model.
- `premerge.md` and `merge.md` prose quality (review B's job).
- Feature dir resolver returned `2632-orchestrator-bot-resume`; the audit used the explicit `specs/2673-premerge-check`.
