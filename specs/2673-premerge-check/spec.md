# Feature Specification: Self-healing pre-merge gate (premerge-check)

**Feature Branch**: `feat/2673_feat-premerge-check-sh-self-healing-pre-merge-gate`

**Created**: 2026-12-17

**Status**: Closed 2026-12-18 — shipped in PRs #2688, #2698, #2701

**Input**: Issue #2673, "feat: premerge-check.sh self-healing pre-merge gate, plus the CLAUDE.md rules from the insights report" (folds in #2668).

## Background

An autopilot unit arms `wait-merge.sh` on its PR. When CI turns green, `wait-merge.sh` runs
`verdict-guard.sh`, which refuses the merge (`VERDICT-REFUSED`, exit 7) unless the ledger holds an
approved review verdict that covers the PR's current head. In the last week at least 8 sessions
(#2552, #2441, #2482, #2485, #2484, #2532, #2641, #2610) waited out a full CI run only to be refused
at the end for a gap that was knowable before arming the wait: no verdict, a verdict for an older
head, or a ledger the guard could not read. Each refusal costs a CI cycle and a continuation of the
unit.

This feature moves that check in front of the wait, names each failure precisely, repairs what can
be repaired without guessing, and routes the rest (a re-review, or an escalation).

### Refusal conditions today (from `verdict-guard.sh`, `verdict-lib.sh`, `wait-merge.sh`)

The ledger is YAML (`schema:ledger` in `schemas/formats.md`). The retired Markdown "Head column"
maps to `reviews[].head`; the "Review rounds" section maps to the `reviews` list. Every condition
below produces `VERDICT-REFUSED` (exit 7) unless noted.

| # | Condition | Guard's `re-review:` text | YAML field involved |
|---|---|---|---|
| C1 | `gh pr view` fails, or the head is not a 40-hex SHA, or the branch is empty | `PR head unreadable` | none (GitHub) |
| C2 | No ledger in the branch's checkout (or no checkout at all), and no ledger on the fetched branch has `worktree_branch: <branch>` | `UNGUARDED` (exit 0, merge proceeds unguarded) | `worktree_branch` |
| C3 | Fetching the branch or reading a candidate ledger fails | `ledger unreadable` | none |
| C4 | No `reviews` row whose `scope` names the PR (the PR number, a `milestones[].id` whose `pr` is the PR, or `design` when a `prs[]` entry for the PR has purpose `design`) | `no verdict recorded for this PR` | `reviews[].scope`, `milestones[].pr`, `prs[].purpose` |
| C5 | The latest round of a required review is `CHANGES` or `pending` (or any text not starting `CLEAN`/`MINOR-ONLY`) | `<review> round <n> is not approved (<verdict>)` | `reviews[].verdict` |
| C6 | The latest round's head is not a 40-hex SHA (missing or malformed field) | `<review> round <n> has no valid head` | `reviews[].head` |
| C7 | The reviewed head or the current head cannot be found locally even after a fetch | `reviewed head or current head unreachable` | `reviews[].head` |
| C8 | The heads differ outside ledger files and the PR's work changed (code changed since the review, a conflict resolution included, or an empty diff on either side). A replay or a conflict-free merge of the base is not a change (#2725) | `head changed since the review`, `... has no change` | `reviews[].head` |
| C9 | The heads cannot be compared, or the base branch cannot be fetched | `heads cannot be compared`, `base unreadable` | none |
| C10 | `gh` fails while reading PR comments or posting the `verdict carried` comment | `comments unreadable (gh failed)`, `carry comment not posted (gh failed)` | none |
| C11 | The guard itself exits non-zero without a `VERDICT-REFUSED` line, or prints no head | `guard failed: ...`, `guard gave no head` | none |
| C12 | The ledger does not parse or fails `schema.sh validate ledger` (a missing required field such as `reviews[].round`), so `schema.sh reviews` yields wrong or no rows | surfaces as C4, C5 or C6 | any required field |

## Clarifications

### Session 2026-12-17

- Q: Which ledger states make the PR-to-milestone link derivable without guessing (FR-008)? → A:
  Only when the PR is the unit's only open PR and exactly one target fits (one milestone in state
  `open`, `in-review` or `ci` with no `pr`, or for `design` no `prs[]` entry of purpose `design`);
  otherwise escalate. _(agent-resolved: .claude/skills/speckit-autopilot/schemas/enums.yml#state,
  spec.md#FR-008 "without guessing")_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Know before arming the wait whether the merge will be allowed (Priority: P1)

A unit with an open PR runs `scripts/premerge-check.sh <unit> <pr>` before it arms `wait-merge.sh`.
The check answers in seconds, without waiting for CI, with either a pass or exactly one named
failure reason that the unit can act on.

**Why this priority**: The refusal itself is the cost. A pass/fail answer before the CI wait is the
whole value even with no automatic repair.

**Independent Test**: Run the script against fixture ledgers and fixture PR states, one per
failure slug of FR-003, and check the exit code and the `reason=` line.

**Acceptance Scenarios**:

1. **Given** a ledger with an approved verdict whose head equals the PR head, **When** the check
   runs, **Then** it exits 0 and prints `reason=ok`.
2. **Given** an approved verdict whose head differs from the PR head only in ledger files, **When**
   the check runs, **Then** it exits 0 (the guard would allow it).
3. **Given** no `reviews` row whose scope names the PR, **When** the check runs, **Then** it exits
   with the code for `no-verdict` and prints `reason=no-verdict`.
4. **Given** an approved verdict for an older head with code changes since, **When** the check
   runs, **Then** it exits with the code for `verdict-stale`.
5. **Given** the latest round is `CHANGES` or `pending`, **When** the check runs, **Then** it exits
   with the code for `verdict-not-approved`.
6. **Given** each other condition in the table above, **When** the check runs, **Then** it exits
   with that condition's distinct code and slug.
7. **Given** any outcome, **When** the check runs, **Then** it posts no PR comment, writes no file
   in the repository and pushes nothing.
8. **Given** an approved verdict and a head that differs from the reviewed one only by a
   conflict-free merge of `main`, **When** the check runs, **Then** it exits 0 and prints
   `reason=carried`, and the guard carries the verdict (#2725).
9. **Given** a merge of `main` whose conflict resolution edits the PR's own lines, **When** the check
   runs, **Then** it exits with the code for `verdict-stale` (#2725).

---

### User Story 2 - The autopilot repairs the gap itself before the wait (Priority: P1)

The merge task of the autopilot skill runs the check before arming `wait-merge.sh` and acts on the
reason: a missing or stale verdict dispatches a fresh reviewer against the current head and records
its verdict; a repairable ledger gap is repaired and revalidated; then the check runs again. After
3 failed attempts the unit sends a `blocked` message to its parent instead of arming the wait.

**Why this priority**: Without it the check only moves the refusal earlier; the unit still has to
improvise the fix, which is how the refused sessions went wrong.

**Independent Test**: Read the updated merge task and follow it for each reason slug: every slug
maps to exactly one action, and the loop has a bound and an escalation.

**Acceptance Scenarios**:

1. **Given** `reason=no-verdict` or `reason=verdict-stale`, **When** the unit follows the merge
   task, **Then** it dispatches a fresh reviewer on the current head (the fix diff since the
   reviewed head, when there is one), records the round with `record-verdict.sh`, commits and
   pushes the ledger, and runs the check again.
2. **Given** a schema gap whose value can be derived (see FR-008), **When** the unit follows the
   merge task, **Then** it writes the value, runs `schema.sh validate ledger`, and runs the check
   again.
3. **Given** `reason=verdict-not-approved`, **When** the unit follows the merge task, **Then** it
   fixes the findings and re-reviews under the existing review-round rules (round limit included).
4. **Given** 3 attempts that do not end in a pass, or a reason with no automatic action, **When**
   the unit follows the merge task, **Then** it does not arm `wait-merge.sh` and sends a `blocked`
   message naming the last reason.
5. **Given** the check passes, **When** the unit arms `wait-merge.sh`, **Then** the guard allows
   the merge unless the head moved after the check.

---

### User Story 3 - One implementation of the verdict rules (Priority: P2)

The check and the guard decide from the same code, so a change to the verdict rules changes both.
A future hook (#2670, dropped for now) would call the same check rather than a third copy.

**Why this priority**: A second copy of the rules drifts, and a drifted check is worse than none:
it passes PRs the guard then refuses.

**Independent Test**: For every fixture, the check's pass/fail matches what `verdict-guard.sh`
decides on the same state.

**Acceptance Scenarios**:

1. **Given** any fixture in which both decide from the same inputs (a schema-valid ledger, `gh`
   answering), **When** both the check and the guard evaluate it, **Then** the check passes exactly
   when the guard prints `ALLOWED`, `CARRIED` or `UNGUARDED`. The known exceptions are by design:
   the check is stricter on a schema-invalid ledger (`ledger-invalid`, `ledger-repairable`),
   and C10/C11 happen only at merge time (posting the carry comment, the
   `wait-merge.sh` wrapper), so the check cannot reproduce them.
2. **Given** the shared verdict logic, **When** a reviewer greps the scripts, **Then** the
   scope/approval/head/carry decisions exist once.

---

### User Story 4 - CLAUDE.md states the few rules the insights report found missing (Priority: P3)

Folded in from #2668. `CLAUDE.md` gains a few lines, only for rules the skills and hooks do not
already state: run the check before arming `wait-merge.sh`; keep wait logs under the worktree; check
`gh auth status` and retry once before calling `gh` unauthenticated; confirm a merge from
`git log origin/main`; triage a red CI job as code, flaky or infra before acting, infra going to the
parent as `blocked`; a new docs file needs its `docs/SUMMARY.md` entry; i18n keys are dotted, not
snake_case; no broad `pkill` (kill by pid); never unset or replace `PATH`. Candidates checked and
found already stated, so not added: never `cd` into another worktree (the session environment
rules and the shell's cwd reset), the verdict refusal itself (`verdict-guard.sh`, `tasks/merge.md`),
reviews run in a fresh subagent (`rules/unit.md`, *Reviews* and *Red flags*).

**Why this priority**: Cheap and independent of the script, but `CLAUDE.md` is re-read on every
call, so each line has a running cost.

**Independent Test**: Diff `CLAUDE.md`: each added line states one rule not found by `grep -rn` in
`.claude/skills` or `.claude/hooks`, and the whole addition is at most about 10 lines.

**Acceptance Scenarios**:

1. **Given** a candidate rule, **When** `CLAUDE.md` is updated, **Then** the plan records for
   each candidate either the file and line that already states it (not added) or the line added.
2. **Given** a rule already stated (the three named above), **When** `CLAUDE.md` is updated,
   **Then** it is not repeated.
3. **Given** `AUTOPILOT_LOG_DIR` is unset, **When** `wait-merge.sh` runs in a worktree, **Then** its
   log files land under `<worktree>/.autopilot/logs/`, not `/tmp`; the merge task's recipe uses
   the same directory.

### MINOR-only rounds (#2725)

A round whose findings are all MINOR and whose fix touches only the files those findings name is
approved without a reviewer round. `record-verdict.sh ... MINOR-ONLY --files <f1,f2>` compares
`git diff --name-only` from the snapshot's reviewed head to the recorded head (ledger files excluded)
with the list, and exits 2 naming the first file outside it. A BLOCKER or MAJOR finding, or a fix that
touches another file, needs a scoped re-review.

**Acceptance Scenarios**:

1. **Given** a `MINOR-ONLY` verdict and a fix of the named files only, **When** it is recorded with
   `--files`, **Then** the row is written.
2. **Given** a fix that touches another file, **When** it is recorded with `--files`, **Then** the
   command exits 2 naming that file and writes no row.

### Edge Cases

- The PR head moves between the check and the guard: the guard still refuses; the check is advice
  for the moment it ran, and the merge task runs it again on the next attempt.
- The PR has no ledger at all (a branch outside an autopilot flow): pass with `reason=unguarded`,
  matching the guard.
- The `<unit>` argument's ledger is not the ledger the guard would pick for the PR's branch:
  `reason=ledger-mismatch`, never a pass.
- `gh` is unauthenticated or rate-limited: an infra reason (`gh-failed`), not a review action; it
  is retried once and then escalated, never answered with a re-review.
- The check runs from a clone that lacks the reviewed head: it fetches once before reporting
  `head-unreachable`.
- A verdict row was written by hand with a free-text verdict: treated as not approved, as today.
- Two sessions run the check or the repair loop on the same ledger at once (Principle II): the
  check itself only reads, so concurrent checks agree; a repair or a recorded verdict is committed
  and pushed as a fast-forward only, and a rejected push means the unit merges `origin/<branch>`,
  re-runs the check and counts that as an attempt, never a force push.
- An empty or missing `<unit>` or `<pr>` argument: the usage slug, nothing read.
- Browser differences (Principle VI) do not apply: this is shell tooling with no UI.
- The re-review dispatched by the loop itself returns `CHANGES`: the review-round rules take over;
  the merge loop does not count it as a repair attempt that "passed".

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: `scripts/premerge-check.sh <unit> <pr>` MUST evaluate the PR against the same rules
  the merge guard applies, without waiting for CI and without side effects (no PR comment, no file
  in the repository, no push).
- **FR-002**: Its last output line MUST be exactly one `reason=<slug>` line, and its exit code MUST
  be distinct per slug: 0 for the passing slugs (`ok`, `carried`, `unguarded`) and one non-zero code
  per failure slug. The slug and code table MUST be documented in the script header.
- **FR-003**: There MUST be one failure slug per condition C1, C3 to C9 and C12 of the Background
  table (C12 is `ledger-invalid`), plus `ledger-repairable`, `pr-link-missing`, `ledger-mismatch` and a usage error. C2 is
  the passing slug `unguarded`. C10 and C11 are merge-time only (FR-006) and get no slug. A human-readable
  detail line (the guard's `re-review:` text) MAY precede the `reason=` line.
- **FR-004**: `<unit>` MUST identify the unit's ledger (a ledger path or a worktree whose ledger
  `ledger-of.sh` resolves). The check MUST validate that ledger with `schema.sh validate ledger`
  and report a failure with the first invalid field in the detail line: `ledger-repairable` when
  every invalid field is one FR-008 can derive, otherwise `ledger-invalid`.
- **FR-005**: The scope, approval, head-validity, ledger-only-diff and clean-replay decisions MUST
  live in one place shared by the check and `verdict-guard.sh` (`verdict-lib.sh` or a shared
  script); neither may keep its own copy. The guard's output lines and exit codes MUST not change.
- **FR-006**: The check MUST report a clean replay as passing (`carried`) without posting the
  `verdict carried` comment; posting stays with the guard at merge time.
- **FR-007**: The autopilot merge task (`tasks/merge.md`) MUST run the check before arming
  `wait-merge.sh` and map every failure slug to one action: dispatch a re-review on the current
  head and record it (`no-verdict`, `verdict-stale`, `head-invalid`, `head-unreachable` after a
  fetch), repair and revalidate (`ledger-repairable`, and `pr-link-missing` when FR-008 derives the
  link), the review-round fix
  loop (`verdict-not-approved`), or escalate (everything else, `ledger-invalid` included).
- **FR-007a**: The check MUST report `pr-link-missing`, not `no-verdict`, when no row's scope names
  the PR but a `reviews` row exists whose scope is a `milestones[].id` with no `pr`, or `design`
  with no `prs[]` entry of purpose `design`: the verdict is there, only the link is missing.
- **FR-008**: Ledger repair MUST be limited to required fields whose value is derivable without
  guessing: `worktree_branch` from `git branch --show-current`, and a missing link between the PR
  and the ledger (`prs[].pr` or `milestones[].pr`) only when the PR is the unit's only open PR and
  exactly one target fits: for a milestone, exactly one `milestones[]` entry in state `open`,
  `in-review` or `ci` with no `pr`; for `design`, no `prs[]` entry of purpose `design` and a `reviews` row with scope `design` exists. Any other
  state (none or several candidates, or another open PR) is `pr-link-missing` with no automatic
  action and escalates. It MUST never write or edit a `reviews` row by hand, never invent a verdict or a head,
  and MUST revalidate with `schema.sh validate ledger` after every repair.
- **FR-009**: The loop MUST stop after 3 attempts that do not pass, or at the first slug with no
  automatic action, and send a `blocked` message (schema `blocked`, validated with `schema.sh`)
  to the parent naming the last slug; it MUST NOT arm `wait-merge.sh` in that case.
- **FR-010**: Each failure slug MUST have a regression test in the shell suite
  (`scripts/tests/*.test.sh`) built from fixture ledgers and a stubbed `gh`, plus at least one
  passing case for each passing slug, and a parity test that the check and the guard agree on
  every fixture outside the exceptions of User Story 3.
- **FR-011**: `CLAUDE.md` MUST gain only the rules listed in User Story 4 that no skill or hook
  already states, in a few lines; the merge-gate line names `scripts/premerge-check.sh`.
- **FR-012**: `wait-merge.sh` MUST write its logs under the worktree (`.autopilot/logs/`, already
  git-ignored) by default instead of `/tmp`, and the merge task's recipe MUST use that directory.
- **FR-013**: The PR that ships this feature MUST get its review verdict through the new flow
  (dogfood): the check is run on it before `wait-merge.sh` is armed.

### Key Entities

- **Ledger** (`schema:ledger`): the unit's YAML ledger; the check reads `worktree_branch`,
  `prs[]`, `milestones[]` and `reviews[]` (`review`, `round`, `scope`, `head`, `verdict`).
- **Reason slug**: one machine-readable token per outcome, paired with one exit code.
- **Repair attempt**: one pass of check, action, check in the merge task; at most 3 per PR head
  sequence before escalation.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: For every failure slug of FR-003, a regression test exists and passes, and the check's
  exit code and slug match the condition.
- **SC-002**: On every fixture outside the exceptions of User Story 3, the check passes if and
  only if the guard allows the merge (0 disagreements).
- **SC-003**: The check answers in under 30 seconds on a PR whose heads are local (no CI wait).
- **SC-004**: After rollout, no autopilot PR whose check passed when `wait-merge.sh` was armed ends
  in `VERDICT-REFUSED`, except when its head moved after the check.
- **SC-005**: `CLAUDE.md` grows by at most 10 lines.

## Out of scope

- A `PreToolUse` hook refusing `wait-merge.sh` without a fresh verdict (#2670), and #2671, #2672:
  dropped by the issue.
- Changing the guard's rules, output lines or exit codes; the carry-over rules stay as they are
  (changed later by #2725, C8).
- Merging past a refusal, or any change to CI.

## Assumptions

- `<unit>` is the unit's ledger path or worktree path, not the bot's unit id (`u2673`); the bot id
  does not locate a ledger.
- The check lives at `scripts/premerge-check.sh` as the issue names it, and sources the
  `scripts/autopilot/` libraries.
- Whole-workspace tests are not needed; only the changed `scripts/tests/*.test.sh` suites run.
- i18n keys in `apps/client/src/i18n/*.json` are dotted (`signin.title`), which the CLAUDE.md line
  states.
