# Implementation Plan: Self-healing pre-merge gate (premerge-check)

**Branch**: `feat/2673_feat-premerge-check-sh-self-healing-pre-merge-gate` | **Date**: 2026-12-17 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/2673-premerge-check/spec.md`

## Summary

Move the merge guard's verdict decision in front of the CI wait. The per-row decision loop of
`scripts/autopilot/verdict-guard.sh` (approval, head validity, reachability, ledger-only diff,
clean replay) is extracted into one function, `vl_evaluate`, in `scripts/autopilot/verdict-lib.sh`;
the guard and the new `scripts/premerge-check.sh` both call it, the guard with a carry callback that
posts the `verdict carried` comment, the check with none (FR-005, FR-006). The check adds what only
it does: argument and ledger resolution, schema validation of the ledger, the `pr-link-missing`
distinction and a `reason=<slug>` line with one exit code per slug (FR-001 to FR-004, FR-007a).
A new `scripts/autopilot/ledger-repair.sh` writes the two derivable values of FR-008 and nothing
else. `tasks/merge.md` gains a bounded check-act-check loop before `wait-merge.sh` is armed
(FR-007, FR-009). `wait-merge.sh` logs under `<worktree>/.autopilot/logs/` by default (FR-012), and
`CLAUDE.md` gains at most 8 lines (FR-011). Design choices and their rejected alternatives:
[research.md](research.md).

## Technical Context

**Language/Version**: bash (the `verdict-lib.sh` header's bash 3.2 rule, no GNU-only flags);
python3 stdlib for the YAML edits (`scripts/autopilot/schema.py`, existing).

**Primary Dependencies**: `git`, `gh`, `jq`; existing `scripts/autopilot/verdict-lib.sh`,
`ledger-of.sh`, `schema.sh`/`schema.py`, `record-verdict.sh`. No crate, no client code.

**Storage**: the YAML ledger in the branch (`schema:ledger`). The check writes nothing; the repair
writes only `worktree_branch`, `prs[].pr` or `milestones[].pr`.

**Testing**: shell suites under `scripts/tests/` with a stubbed `gh` on `PATH` and throwaway
`origin` + clone repositories, the pattern of `scripts/tests/verdict-guard.test.sh`. No Rust tests.

**Target Platform**: Linux (the autopilot sessions and CI's `shell suites` job); macOS bash 3.2
stays supported by the library.

**Project Type**: developer tooling (shell scripts and skill Markdown).

**Performance Goals**: SC-003, under 30 s with local heads: one `gh pr view`, at most two
`git fetch`es, one `schema.sh validate`.

**Constraints**: the guard's output lines and exit codes stay byte-identical (FR-005);
`verdict-guard.test.sh` passes unchanged except for the fixture move below. The check has no side
effects (FR-001). `CLAUDE.md` grows by at most 10 lines (SC-005).

**Scale/Scope**: 3 new files (`scripts/premerge-check.sh`, `scripts/autopilot/ledger-repair.sh`,
`scripts/tests/premerge-check.test.sh`), 1 new test library, 2 new `schema.py` subcommands, edits
to `verdict-lib.sh`, `verdict-guard.sh`, `wait-merge.sh`, `verdict-guard.test.sh`,
`tasks/merge.md`, `CLAUDE.md`.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

| Principle | Status | How |
|---|---|---|
| I. Test-First | PASS | Every slug, the repair and the parity rule get a failing shell test before the code (Test strategy). The extraction is a refactor under the existing green `verdict-guard.test.sh`, run before and after. |
| II. Multi-Session | PASS | The check only reads, so concurrent checks agree. The repair and recorded verdicts are committed and pushed fast-forward only; a rejected push merges `origin/<branch>`, re-runs the check and counts as an attempt (spec edge case). No shared state outside the branch. |
| III. Worktree Integration | PASS | `<unit>` is a ledger path or a worktree resolved by `ledger-of.sh`; logs default to the worktree's own `.autopilot/logs/`. No `cd` into another worktree. |
| IV. Kubernetes Runtime | PASS (N/A) | Session-side tooling; adds no runtime, no service and no state outside the repository. |
| V. TS client, Rust core | PASS (N/A) | No client or Rust change; scripts sit beside the existing autopilot scripts. |
| VI. Linux daemons, web reach | PASS (N/A) | Shell on Linux; no browser surface. |
| VII. Documentation | PASS | Not user-facing. The developer docs are the script headers (slug table, FR-002), `tasks/merge.md`, the skill README's script list and `CLAUDE.md`, all in this change. |
| VIII. Reusable UI | PASS (N/A) | No UI. The reuse rule is applied to shell: one decision function, one shared test-fixture library. |

Post-design re-check: unchanged, all PASS; no Complexity Tracking entry.

## Design

### D1. One decision function (FR-005, FR-006, US3)

`verdict-lib.sh` gains `vl_evaluate <pr> <P> <branch> <base> <ledger> [<on-carry>]`, the body of
the guard's current `have`/`carry`/row loop (lines 39 to 76) moved verbatim, with every `refuse`
replaced by setting `VL_SLUG`, `VL_WHY`, `VL_REVIEWED` and returning 1. On success it sets
`VL_SLUG` to `ok` or `carried` and `VL_CARRIED` to the carried heads. The carry comment read and
post (guard lines 57 to 60) become the guard's `<on-carry>` callback, called at the same point of
the loop as today, so the order of refusals is unchanged; a callback failure sets `VL_WHY` from the
callback (`comments unreadable (gh failed)`, `carry comment not posted (gh failed)`), which
`vl_evaluate` prefixes with `<review> round <n>: ` as today, and slug `carry-failed`, a guard-only
slug (C10). The dedupe by reviewed head (guard line 56) stays in `vl_evaluate`, before the
callback, so a second row with the same `H` calls `gh` no second time. The check passes no
callback: a clean replay is `carried` and nothing is posted. Contract:
[contracts/verdict-lib.md](contracts/verdict-lib.md).

Reading the PR (C1, guard lines 26 to 29) also moves to the library as `vl_read_pr <pr>`: it sets
`VL_P`, `VL_BRANCH`, `VL_BASE` and returns 1 when `gh` fails, 2 when the answer is malformed, so
the guard keeps its two texts (`PR head unreadable (gh failed)`, `PR head unreadable`) and the
check calls the same function. The guard keeps only: `vl_read_pr`, `vl_find_ledger` (C2, C3), the
`vl_evaluate` call, and printing its unchanged last lines from `VL_WHY`/`VL_REVIEWED`. The `why`
strings live in the library, once.

`vl_find_ledger` also sets `VL_LEDGER_REL`, the ledger's repository-relative path (the `git grep`
hit, or the `ledger_of` result relative to the worktree top), for the `ledger-mismatch` test. A new
`vl_unlinked <ledger>` prints the `reviews` scopes that name a milestone without `pr` or `design`
without a `design` entry in `prs[]` (FR-007a); only the check calls it.

### D2. `scripts/premerge-check.sh <unit> <pr>` (FR-001 to FR-004, FR-007a)

Order of evaluation, first failure wins (full table: [contracts/premerge-check.md](contracts/premerge-check.md)):

1. Empty or missing argument: `usage`, nothing read.
2. Resolve `<unit>`: a file is the ledger; a directory resolves with `ledger_of`. A path that does
   not exist is `usage`. A directory with no ledger is "no unit ledger": `unguarded` only when the
   branch has no ledger either (step 4), else `ledger-mismatch` at step 6, after step 5 validated
   the branch's ledger.
3. `vl_read_pr`: either failure is `gh-failed` (C1). `gh` is called once; the retry belongs to the
   merge task.
4. `vl_find_ledger <branch>`: 2 is `ledger-unreadable` (C3). 1 (none) with no unit ledger is
   `unguarded`; 1 with a unit ledger goes to step 5 on the unit ledger, then `ledger-mismatch`
   (its `worktree_branch` names another branch, or is missing and step 5 reports it first).
5. `schema.sh validate ledger` on the ledger the guard picked: `ledger-repairable` only when every
   invalid line is `invalid worktree_branch: missing` (the one required field D3 derives); any
   other invalid field is `ledger-invalid` (C12); the detail line names the first invalid field.
6. `VL_LEDGER_REL` differs from the unit ledger's repository-relative path: `ledger-mismatch`.
7. `vl_required` empty: `pr-link-missing` when `vl_unlinked` prints a scope, else `no-verdict` (C4).
8. `vl_evaluate` without a callback: its slug (`ok`, `carried`, or C5 to C9).

The detail line is the guard's `re-review:` text (or the first invalid field), printed before the
`reason=` line. No `trap` writes outside `$TMPDIR` (`vl_cleanup` removes the fetched ledger copy).

### D3. `scripts/autopilot/ledger-repair.sh <ledger> <pr>` (FR-008)

Separate from the check so the check stays read-only. It writes through two new `schema.py`
subcommands, so the YAML subset reader/writer stays in one place:
`schema.py set <ledger> worktree_branch <value>` and
`schema.py link-pr <ledger> <pr> <milestone-id|design>`. Rules, in order:

- `worktree_branch` missing or empty: set it to `git branch --show-current` of the ledger's
  worktree; an empty current branch (detached head) refuses.
- PR link missing: derive only when `gh pr list --head <branch> --state open` returns exactly
  `<pr>` and no `prs[]` or `milestones[]` entry in state `open`, `in-review` or `ci` names another
  PR, and exactly one target fits (decision D1 of the ledger). The candidates: each milestone in
  `open`, `in-review` or `ci` without `pr`; and `design`, only when no `prs[]` entry has purpose
  `design` and `vl_unlinked` prints `design` (a `reviews` row with scope `design` exists). A
  milestone gets `pr`; `design` appends `{pr, purpose: design, state: open}`. A `design` entry
  without `pr` is schema-invalid (`prs[].pr` is required) and is not repaired: `ledger-invalid`.
- Anything else: print `not derivable: <why>`, write nothing, exit 3.
- After a write: `schema.sh validate ledger`; invalid restores the file and exits 4. Never touches
  `reviews`. Exit 0 prints one `repaired <field>=<value>` line per write.

### D4. The merge-task loop (FR-007, FR-009, US2)

`tasks/merge.md` gets a section *Before arming: premerge-check* ahead of the wait recipe, and the
`VERDICT-REFUSED` row points to it. The loop: run the check; on a pass arm `wait-merge.sh`; else act
by slug, commit and push the ledger fast-forward, and run the check again. Three failed checks, or
a slug with no automatic action, stop the loop: validate a `blocked` message with
`schema.sh validate blocked` (`blocker: premerge-check reason=<slug>`), send it to the parent and
do not arm the wait. Action map:

| Slug | Action |
|---|---|
| `no-verdict`, `verdict-stale`, `head-invalid`, `head-unreachable` | fresh reviewer on the current head (the fix diff since the reviewed head when there is one), `record-verdict.sh`, commit, push |
| `ledger-repairable`, `pr-link-missing` | `ledger-repair.sh <ledger> <pr>`; exit 0: commit, push; else `blocked` |
| `verdict-not-approved` | the review-round fix loop of `review-rounds.md` (its round limit holds; a `CHANGES` from the loop's own re-review is not a pass) |
| `gh-failed` | `gh auth status`, run the check once more; a second `gh-failed` is `blocked` (infra, never a re-review) |
| `ledger-unreadable`, `heads-incomparable`, `ledger-invalid`, `ledger-mismatch`, `usage` | `blocked` |

### D5. Logs under the worktree (FR-012)

`wait-merge.sh`: `logdir="${AUTOPILOT_LOG_DIR:-$(git rev-parse --show-toplevel 2>/dev/null)/.autopilot/logs}"`,
falling back to `${TMPDIR:-/tmp}` outside a work tree, then `mkdir -p "$logdir"`. `/.autopilot/` is
already in `.gitignore`. The merge recipe writes `log=.autopilot/logs/pr-<n>.log` and drops
`AUTOPILOT_LOG_DIR="$SCRATCHPAD"`.

### D6. CLAUDE.md (FR-011, US4, SC-005)

One new section, *Merging and shared shells*, at most 8 lines. Candidate by candidate:

| Candidate | Decision | Evidence |
|---|---|---|
| Run `scripts/premerge-check.sh` before arming `wait-merge.sh` | add (FR-011 names it) | not stated before this change |
| Keep wait logs under the worktree | not added | `wait-merge.sh` default and the `tasks/merge.md` recipe (D5) state it after this change |
| `gh auth status` and one retry before calling `gh` unauthenticated | add | only `tasks/merge.md:59`, for a `TIMEOUT` |
| Confirm a merge from `git log origin/main` | add | no hit for `git log origin/main` in `.claude/skills` or `.claude/hooks` |
| Triage red CI as code, flaky or infra; infra goes to the parent as `blocked` | add | `flaky` appears only for reproducing flaky tests (`tasks/bug.md:20`, `tasks/chore.md:20`) and as a non-escalation (`rules/escalation.md:23`) |
| A new docs file needs its `docs/SUMMARY.md` entry | add | no hit in `.claude/skills` or `.claude/hooks` (only `scripts/tests/links.test.sh:7`, in CI) |
| i18n keys are dotted, not snake_case | add | no hit; `apps/client/src/i18n/en.json` keys are dotted (`signin.title`) |
| No broad `pkill`, kill by pid | add | no hit |
| Never unset or replace `PATH` | add, merged into the existing `PATH` paragraph (`CLAUDE.md:94`) | that paragraph only prepends |
| Never `cd` into another worktree | not added | the session environment rules (worktree note, cwd reset) |
| The verdict refusal itself | not added | `scripts/autopilot/verdict-guard.sh`, `tasks/merge.md:33` |
| Reviews run in a fresh subagent | not added | `rules/unit.md:17`, `rules/unit.md:57` |

## Requirement map

| Requirement | Where |
|---|---|
| FR-001, FR-002, FR-003, FR-004 | D2; [contracts/premerge-check.md](contracts/premerge-check.md) |
| FR-005, FR-006 | D1; [contracts/verdict-lib.md](contracts/verdict-lib.md) |
| FR-007, FR-009 | D4 |
| FR-007a | D1 (`vl_unlinked`), D2 step 7 |
| FR-008 | D3; [data-model.md](data-model.md) |
| FR-010 | Test strategy |
| FR-011 | D6 |
| FR-012 | D5 |
| FR-013 | quickstart §C: the PR of this feature runs the check before its `wait-merge.sh` |

## Test strategy

All in shell suites; no core, client, geometry or visual layer is touched.

| Layer | Suite | Covers |
|---|---|---|
| Fixtures | new `scripts/tests/lib/verdict-fixtures.sh`: the `gh` stub, `new_repo`, `write_ledger`, `pr_json` moved out of `verdict-guard.test.sh` (moved, not copied) | shared by both suites |
| Guard regression | `scripts/tests/verdict-guard.test.sh`, assertions unchanged | FR-005 (output and codes unchanged), FR-006 posting stays in the guard; new case: `wait-merge.sh` with `AUTOPILOT_LOG_DIR` unset logs under the clone's `.autopilot/logs/` (FR-012) |
| Check | new `scripts/tests/premerge-check.test.sh` | one case per failure slug and per passing slug, asserting exit code and last line (FR-002, FR-003, FR-010, SC-001); no comment logged, `git status --porcelain` empty, no push (FR-001, US1-7) |
| Parity | same suite | for each fixture in which both read the same inputs: check exit 0 iff guard prints `ALLOWED`/`CARRIED`/`UNGUARDED` (US3, SC-002). Excluded by name: the US3 exceptions (`ledger-invalid`, `ledger-repairable`, C10, C11) and `ledger-mismatch`, whose `<unit>` names another ledger than the guard reads, so the inputs differ (stricter by design, spec edge case "never a pass") |
| Guard carry | `verdict-guard.test.sh`, new case | two review rows on one carried `H`: one comment read, one comment, the `<review> round <n>: ` prefix on a carry failure (D1) |
| Repair | same suite | `ledger-repair.sh`: `worktree_branch` set; milestone link and design link set; two candidates, another open PR, detached head refused with exit 3 and the file unchanged; never a `reviews` edit (FR-008) |
| Static | same suite | `grep` that `verdict-guard.sh` and `premerge-check.sh` call none of `vl_approved`, `vl_is_sha`, `vl_identity`, `vl_ledger_diff`, and read the PR head only through `vl_read_pr` (the guard's carry-comment read in its callback is allowed): those run only inside `vl_read_pr` and `vl_evaluate` (US3-2) |
| Prose | review B of the milestone | `tasks/merge.md` maps every slug to one action with a bound (US2); `CLAUDE.md` diff within 10 lines (SC-005) |

Local runs: `scripts/tests/verdict-guard.test.sh` and `scripts/tests/premerge-check.test.sh` only.
CI's `shell suites` runs all suites because `scripts/tests/lib/` is a shared helper.

## Project Structure

### Documentation (this feature)

```text
specs/2673-premerge-check/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── premerge-check.md
│   └── verdict-lib.md
└── tasks.md             # tasks unit
```

### Source Code (repository root)

```text
scripts/
├── premerge-check.sh                 # new: the check (D2)
├── autopilot/
│   ├── verdict-lib.sh                # vl_evaluate, vl_unlinked, VL_LEDGER_REL (D1)
│   ├── verdict-guard.sh              # calls vl_evaluate with the carry callback (D1)
│   ├── ledger-repair.sh              # new: FR-008 repair (D3)
│   ├── schema.py                     # new subcommands `set`, `link-pr` (D3)
│   └── wait-merge.sh                 # log dir default (D5)
└── tests/
    ├── lib/verdict-fixtures.sh       # new: fixtures moved from verdict-guard.test.sh
    ├── verdict-guard.test.sh
    └── premerge-check.test.sh        # new
.claude/skills/speckit-autopilot/
├── tasks/merge.md                    # the loop and the log recipe (D4, D5)
└── README.md                         # script list names premerge-check.sh, ledger-repair.sh
CLAUDE.md                             # D6
```

**Structure Decision**: the check sits at `scripts/premerge-check.sh` as the issue names it and
sources `scripts/autopilot/verdict-lib.sh`; everything else stays in `scripts/autopilot/`.

## Complexity Tracking

None. One note on Constitution I: the suites stub `gh`, as `verdict-guard.test.sh` already does. The stub cannot hide a broken real component because the guard and check are thin over `gh pr view` output and `git`, which run for real in the throwaway repositories; the real `gh` path is exercised end to end by the dogfood run (FR-013, quickstart §C) on this feature's own PRs.
