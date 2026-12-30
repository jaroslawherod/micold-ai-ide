# Task: close the spec (close unit, feature flow)

When: every milestone in the ledger is merged.

1. **Checks.** `speckit-tdd-verify` always (through an `autopilot-worker`, see
   [../rules/waiting.md](../rules/waiting.md)). `speckit-converge` first, unless `reviews`
   holds a `CLEAN` review B for every milestone in the ledger: B already checked each milestone's
   tasks and scenarios against its diff.
   Also run `scripts/autopilot/plan-drift.sh <feature-dir> M<K>` for each merged milestone, with
   the commit before its PR and its merge commit as the base and end arguments, and treat unrecorded drift as unbuilt or unplanned
   work: record it in `drift-M<K>.md` with a reason, or update tasks.md.
1a. **UI review.** If any merged milestone touched a visual path (`scripts/autopilot/visual-change.sh`),
   its `reviews` must hold a `ui-review` verdict bound to the milestone's head. An open BLOCKER or
   MAJOR from `ui-review` fails this step: return `FAILED` naming the findings.
2. **Unbuilt behaviour** found by either: cut it into a new milestone per
   [milestones.md](milestones.md), add it to the ledger, commit, and return `DONE` with
   `NEW MILESTONES: M<n>…` (do not push; they ship in the first new milestone's PR). The
   orchestrator runs them, then a new close unit.
3. Otherwise do the tasks of a code-free Polish phase ([milestones.md](milestones.md), rule 4:
   record quickstart results, doc wording), and fix test-strength and docs findings that add no
   behaviour, and set the spec's
   `**Status**` to `Closed <date> — shipped in PRs #…`. Test-strength findings go to
   `autopilot-worker` subagents on `"sonnet"`, one per crate: give each its findings from
   `tdd/verification.md` by ID, the test files, and the test command that must pass. Run that
   command yourself afterwards.
4. A fresh subagent (`model: "sonnet"`) reviews the diff ([review.md](review.md), no rubric file: correctness of the
   tests and truth of the docs).
5. Cheap checks that fit the diff ([gate.md](gate.md)); CI is the full gate.
6. **Finish the ledger** in the PR's last commit: `phase: done`, `next_step: handoff`, the
   close PR in `prs`; run `checkpoint.sh` before the commit, which records the close phase
   ([tokens.md](tokens.md)). The run ends when this PR merges; there is no further PR.
7. Open the close PR per [pr.md](pr.md).

Hands on: return `DONE` with the PR number, or with `NEW MILESTONES: …` and `PR: none`.
