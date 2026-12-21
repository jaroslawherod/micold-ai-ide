---
feature: 2673-premerge-check
loop: outside-in
profile: .specify/memory/tdd-profile.md
spec_criteria: 9
planned_at: ceb31570c
updated_at: 2026-12-18
suite_baseline: scripts/tests/verdict-guard.test.sh green (71 cases) at ceb31570c
---

# Test list: #2673, milestone M1

Derived at the milestone unit (no tasks-unit list was written). Scope: M1 (T001-T008). M2
(T009-T017) adds its own behaviors under its own heading. Unit rules override the loop's full-suite
step: only the changed `scripts/tests/*.test.sh` suites run locally, CI runs the rest. The entry
point of every acceptance behavior is the script itself (`scripts/premerge-check.sh`,
`scripts/autopilot/verdict-guard.sh`) run against a throwaway repository and a stubbed `gh`.

| ID | Behavior | Test (file) | Traces to | Task | State |
|---|---|---|---|---|---|
| B1 | The guard suite runs unchanged with its fixtures sourced from `scripts/tests/lib/verdict-fixtures.sh` | `scripts/tests/verdict-guard.test.sh` (all cases) | FR-005 (guard output unchanged) | T001 | DONE |
| B2 | Characterization: two review rows on one carried head give one comment read, one `verdict carried` comment, and a carry failure keeps the `<review> round <n>: ` prefix | `scripts/tests/verdict-guard.test.sh` | FR-005, plan D1 | T002 | DONE |
| U1 | Static: `verdict-guard.sh` calls none of `vl_approved`, `vl_is_sha`, `vl_identity`, `vl_ledger_diff`, and reads the PR head only through `vl_read_pr` | `scripts/tests/verdict-guard.test.sh` | US3 AS2, FR-005 | T002, T003, T004 | DONE |
| A1 | Each passing slug: `ok` (same head, and a ledger-only difference), `carried` (clean replay, no comment), `unguarded`, exit 0 | `scripts/tests/premerge-check.test.sh` | US1 AS1-2, FR-002, FR-006 | T005, T006 | DONE |
| A2 | Each failure slug of `contracts/premerge-check.md` prints its `reason=<slug>` last with its distinct exit code (usage, gh-failed, ledger-unreadable, ledger-invalid, ledger-repairable, ledger-mismatch, no-verdict, pr-link-missing, verdict-not-approved, verdict-stale, head-invalid, head-unreachable, heads-incomparable) | `scripts/tests/premerge-check.test.sh` | US1 AS3-6, FR-002, FR-003, FR-004, FR-007a, FR-010, SC-001 | T005, T006 | DONE |
| A3 | `<unit>` as a worktree directory resolves to the ledger through `ledger-of.sh` | `scripts/tests/premerge-check.test.sh` | FR-004 | T005, T006 | DONE |
| A4 | After every case: no comment logged, `git status --porcelain` empty, origin unchanged | `scripts/tests/premerge-check.test.sh` | US1 AS7, FR-001 | T005, T006 | DONE |
| A5 | A local-heads run ends under 30 s | `scripts/tests/premerge-check.test.sh` | SC-003 | T005, T006 | DONE |
| U2 | Static: `premerge-check.sh` calls none of `vl_approved`, `vl_is_sha`, `vl_identity`, `vl_ledger_diff`, and reads the PR head only through `vl_read_pr` | `scripts/tests/premerge-check.test.sh` | US3 AS2, FR-005 | T008, T006 | DONE |
| A6 | Parity: on every fixture both read alike, the check exits 0 iff the guard prints `ALLOWED`, `CARRIED` or `UNGUARDED` | `scripts/tests/premerge-check.test.sh` | US3 AS1, SC-002, FR-010 | T007 | DONE |
| R1 | `ledger-repair.sh` sets a missing `worktree_branch` from the ledger worktree's current branch, exit 0, one `repaired` line | `scripts/tests/premerge-check.test.sh` | US2 AS2, FR-008 | T009, T010, T011 | DONE |
| R2 | It links the PR to the one milestone in `open`/`in-review`/`ci` without `pr`, or appends a `design` entry when only the design review is unlinked; the check then passes | `scripts/tests/premerge-check.test.sh` | US2 AS2, FR-008 | T009, T010, T011 | DONE |
| R3 | Two candidates, another open PR (ledger or `gh`) and a detached head each print `not derivable`, exit 3, file unchanged | `scripts/tests/premerge-check.test.sh` | FR-008 | T009, T011 | DONE |
| R4 | A write that leaves the ledger invalid restores the file, exit 4; no repair edits `reviews` | `scripts/tests/premerge-check.test.sh` | FR-008 | T009, T011 | DONE |
| L1 | `wait-merge.sh` with `AUTOPILOT_LOG_DIR` unset logs under the clone's `.autopilot/logs/` | `scripts/tests/verdict-guard.test.sh` | US4 AS3, FR-012 | T012, T013 | DONE |
| M1 | Static: every failure slug of `contracts/premerge-check.md` (parsed from it) appears in `tasks/premerge.md` | `scripts/tests/premerge-check.test.sh` | FR-007, FR-009 | T014, T019 | DONE |
| M2 | Static: `README.md` of the autopilot skill names `premerge-check.sh` and `ledger-repair.sh` | none mechanical (doc edit, checked by `scripts/check-doc-set-complete.sh`) | FR-002 | T015 | DONE |
| M3 | Static: `CLAUDE.md` section *Merging and shared shells* has at most 8 body lines | `scripts/tests/premerge-check.test.sh` | FR-011, SC-005 | T016, T020 | DONE |

## Out of scope (M1)

- `ledger-repair.sh`, the merge-task loop, wait logs, CLAUDE.md rules: M2 (T009-T017).
- C10 and C11 (merge-time only, FR-003): no check slug, excluded from parity.

## Verification commands

- `bash scripts/tests/verdict-guard.test.sh`
- `bash scripts/tests/premerge-check.test.sh`
