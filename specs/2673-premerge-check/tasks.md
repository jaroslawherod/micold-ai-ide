# Tasks: Self-healing pre-merge gate (premerge-check)

**Input**: `specs/2673-premerge-check/` (plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md)

**Tests**: Test-first (Constitution I). Every test task precedes the implementation it covers. All
tests are shell suites with a stubbed `gh` (pattern of `scripts/tests/verdict-guard.test.sh`).

**Documentation**: Not user-facing (plan, Constitution VII row). The developer docs are the script
headers, `tasks/merge.md`, the skill README and `CLAUDE.md`, each in the task that ships its
behaviour. No user-guide task.

**Format**: `[ID] [P?] [Story] Description`. `[P]` = different files, no dependency.

## Phase 1: Foundational (shared fixtures and the shared decision function)

**Purpose**: the refactor under the existing green guard suite (plan D1). Run
`scripts/tests/verdict-guard.test.sh` green before T001 and after T004.

- [X] T001 [B1] Move the `gh` stub, `new_repo`, `write_ledger` and `pr_json` fixtures out of `scripts/tests/verdict-guard.test.sh` into new `scripts/tests/lib/verdict-fixtures.sh` (moved, not copied); the guard suite sources it, assertions unchanged
- [X] T002 [B2] [U1] Add the characterization case to `scripts/tests/verdict-guard.test.sh`: two review rows on one carried head `H` give one comment read, one `verdict carried` comment, and the `<review> round <n>: ` prefix on a carry failure; the carry case passes against the current guard before T003. Also add the guard half of the static case (US3-2), failing first: `verdict-guard.sh` calls none of `vl_approved`, `vl_is_sha`, `vl_identity`, `vl_ledger_diff` and reads the PR head only through `vl_read_pr` (its carry-comment read in the callback stays allowed); it turns green in T004
- [X] T003 [U1] Extract `vl_read_pr`, `vl_evaluate` (with the `<on-carry>` callback, `VL_SLUG`/`VL_WHY`/`VL_REVIEWED`/`VL_CARRIED`), `VL_LEDGER_REL` in `vl_find_ledger` and `vl_unlinked` into `scripts/autopilot/verdict-lib.sh` per `contracts/verdict-lib.md`; the loop body moves verbatim from the guard
- [X] T004 [U1] Rewrite `scripts/autopilot/verdict-guard.sh` to call `vl_read_pr`, `vl_find_ledger` and `vl_evaluate` with its carry-comment callback; output lines and exit codes unchanged; `scripts/tests/verdict-guard.test.sh` (T001, T002) green with no assertion edited

## Phase 2: User Story 1 - Know before arming the wait (P1) 🎯 MVP

**Goal**: `scripts/premerge-check.sh <unit> <pr>` returns a pass or one `reason=<slug>` with its own exit code, with no side effects.

**Independent Test**: `scripts/tests/premerge-check.test.sh`, one case per slug.

- [X] T005 [A1] [A2] [A3] [A4] [A5] [US1] Write `scripts/tests/premerge-check.test.sh` (sources `scripts/tests/lib/verdict-fixtures.sh`), failing first: one case per failure slug of `contracts/premerge-check.md`, with `<unit>` given both as a ledger path and as a worktree directory resolved by `ledger-of.sh` (FR-004), and one timed case that a local-heads run ends under 30 s (SC-003) (`usage`, `gh-failed`, `ledger-unreadable`, `ledger-invalid`, `ledger-repairable`, `ledger-mismatch`, `no-verdict`, `pr-link-missing`, `verdict-not-approved`, `verdict-stale`, `head-invalid`, `head-unreachable`, `heads-incomparable`) and each passing slug (`ok`, `carried`, `unguarded`), asserting exit code and last line; after every case no comment logged, `git status --porcelain` empty, no push
- [X] T006 [A1] [A2] [A3] [A4] [A5] [U2] [US1] Create `scripts/premerge-check.sh` per plan D2 (steps 1 to 8, detail line before `reason=`), with the slug and exit-code table in its header (FR-002); `scripts/tests/premerge-check.test.sh` (T005) and the T008 static case green

## Phase 3: User Story 3 - One implementation of the verdict rules (P2)

T008 is written before T006 (see Dependencies); T007 follows T006.

**Goal**: the check and the guard agree, and neither keeps its own copy of the rules (the extraction of T003 and T004 is its implementation).

- [X] T007 [A6] [US3] Add the parity cases to `scripts/tests/premerge-check.test.sh`: for each fixture where both read the same inputs, the check exits 0 iff the guard prints `ALLOWED`, `CARRIED` or `UNGUARDED`; exclusions named in the case (`ledger-invalid`, `ledger-repairable`, C10, C11, `ledger-mismatch`)
- [X] T008 [U2] [US3] Add the static case for the check to `scripts/tests/premerge-check.test.sh`, written before T006 and failing first: `premerge-check.sh` calls none of `vl_approved`, `vl_is_sha`, `vl_identity`, `vl_ledger_diff` and reads the PR head only through `vl_read_pr` (the guard half is in T002); then run `scripts/check-doc-set-complete.sh origin/main HEAD` (M1 convergence)

## Phase 4: User Story 2 - The autopilot repairs the gap itself (P1)

T012 and T013 are US4 work (scenario 3, the log directory), placed here because they edit `wait-merge.sh` and the merge task.

**Goal**: the merge task runs the check, acts by slug in a bounded loop, and never arms the wait on a failing check.

**Independent Test**: the `ledger-repair` cases of `scripts/tests/premerge-check.test.sh`; the loop is prose, checked by review B against the plan's action map.

- [X] T009 [US2] Add the repair cases to `scripts/tests/premerge-check.test.sh`, failing first: `worktree_branch` set from the current branch; milestone link and design link set; two candidates, another open PR and a detached head each give `not derivable`, exit 3 and the file unchanged; `reviews` never edited; an invalid result after the write restores the file, exit 4
- [X] T010 [US2] Add the `set <ledger> worktree_branch <value>` and `link-pr <ledger> <pr> <milestone-id|design>` subcommands to `scripts/autopilot/schema.py`, with `schema.sh` dispatch if it lists subcommands
- [X] T011 [US2] Create `scripts/autopilot/ledger-repair.sh <ledger> <pr>` per plan D3 (derivation rules, revalidation, exit codes 0, 3, 4); the repair cases of T009 green
- [X] T012 [US4] Add the case to `scripts/tests/verdict-guard.test.sh`: `wait-merge.sh` with `AUTOPILOT_LOG_DIR` unset logs under the clone's `.autopilot/logs/`
- [X] T013 [US4] Change `scripts/autopilot/wait-merge.sh` to default its log directory to `<worktree>/.autopilot/logs/` (fallback `${TMPDIR:-/tmp}` outside a work tree), plan D5; T012 green
- [X] T014 [US2] Add the section *Before arming: premerge-check* (in the new `.claude/skills/speckit-autopilot/tasks/premerge.md`, linked from `tasks/merge.md`; drift-M2.md) to `.claude/skills/speckit-autopilot/tasks/merge.md` (the bounded check-act-check loop and the slug-to-action map of plan D4, `blocked` message validated with `schema.sh validate blocked`, on 3 failed checks or a slug with no action; `gh-failed`: `gh auth status` and one more check; a rejected fast-forward push merges `origin/<branch>`, re-checks and counts as an attempt), point the `VERDICT-REFUSED` row at it, and change the wait recipe to `log=.autopilot/logs/pr-<n>.log` without `AUTOPILOT_LOG_DIR`
- [X] T015 [P] [US2] Name `scripts/premerge-check.sh` and `scripts/autopilot/ledger-repair.sh` in the script list of `.claude/skills/speckit-autopilot/README.md`

## Phase 5: User Story 4 - CLAUDE.md states the missing rules (P3)

- [X] T016 [P] [US4] Add the section *Merging and shared shells* to `CLAUDE.md`, at most 8 lines, with exactly the rules marked "add" in plan D6 (the `premerge-check.sh` line first; the `PATH` rule merged into the existing `PATH` paragraph); the diff stays within 10 lines (SC-005)

## Phase 6: Convergence

- [X] T017 Run `scripts/tests/verdict-guard.test.sh` and `scripts/tests/premerge-check.test.sh` (quickstart §A) and `scripts/check-doc-set-complete.sh origin/main HEAD`; all green

## Dependencies and order

- T001, T002 before T003; T003 before T004; T004 before T005 (the check calls the library); T005's `pr-link-missing` and `ledger-mismatch` cases are the first red tests of `vl_unlinked` and `VL_LEDGER_REL`.
- T004 before T006. T005 before T006; T008 and T005 before T006; T006 before T007. T009 before T010, T011; T010 before T011.
- T012 before T013. T014 after T006, T011 and T013 (it names their slugs and exits); T015, T016 after T014.
- T017 last.

Parallel: T015 and T016 (different files).

## Implementation Strategy

M1 delivers the check and the shared decision function (the MVP: the answer before the wait,
US1 plus US3). M2 adds the automatic repair, the merge-task loop, the log directory and the
`CLAUDE.md` rules. FR-013 (dogfood, quickstart §C) is run on this feature's own PRs by the merge
task, not a task here.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — premerge-check and the shared verdict decision 🎯 MVP

- **Tasks**: T001–T008
- **Deliverable**: `scripts/premerge-check.sh <unit> <pr>` prints one `reason=<slug>` with a distinct exit code per slug and no side effects, and `verdict-guard.sh` decides through the same `vl_evaluate` as the check with unchanged output.
- **Satisfies**: US1 acceptance scenarios 1–7; US3 acceptance scenarios 1–2; FR-001 to FR-006, FR-007a, FR-010; SC-001 to SC-003
- **Verify**: `scripts/tests/verdict-guard.test.sh` and `scripts/tests/premerge-check.test.sh` pass; quickstart §A and §B
- **Depends on**: —
- **Tier**: full

### M2 — self-healing loop, logs and CLAUDE.md rules

- **Tasks**: T009–T017
- **Deliverable**: `ledger-repair.sh` repairs the two derivable ledger gaps, `tasks/merge.md` runs the bounded check-act-check loop before `wait-merge.sh`, the wait logs under `.autopilot/logs/`, and `CLAUDE.md` states the missing rules.
- **Satisfies**: US2 acceptance scenarios 1–5; US4 acceptance scenarios 1–3; FR-007, FR-008, FR-009, FR-011, FR-012; FR-013 (run by the merge task on this PR, quickstart §C, a real `gh` end to end)
- **Verify**: `scripts/tests/premerge-check.test.sh` (repair cases) and `scripts/tests/verdict-guard.test.sh` (log case) pass; quickstart §A; the `tasks/merge.md` slug map covers every slug of `contracts/premerge-check.md`
- **Depends on**: M1
- **Tier**: full

## Phase 7: TDD remediation

**The feature is not done until T018 is cleared** (verification.md verdict FAIL, finding 1).

- [X] T018 [R3] Add a case to `scripts/tests/premerge-check.test.sh` (near line 188): detached worktree plus a reviewed milestone in `ci` with no `pr` gives `not derivable`, exit 3, file unchanged; prove it by deleting the `[ -n "$branch" ]` guard at `scripts/autopilot/ledger-repair.sh:46` (case must fail), restore; `bash scripts/tests/premerge-check.test.sh` green (finding 1)
- [X] T019 [US2] Add a case that every failure slug of `contracts/premerge-check.md` appears in `.claude/skills/speckit-autopilot/tasks/premerge.md`; `bash scripts/tests/premerge-check.test.sh` green (finding 2)
- [X] T020 [US4] Add a case that `CLAUDE.md` section *Merging and shared shells* is at most 8 lines; `bash scripts/tests/premerge-check.test.sh` green (finding 3)
- [X] T021 Add T014-T016 rows to `specs/2673-premerge-check/tdd/test-list.md` and bump `updated_at` (finding 4)
