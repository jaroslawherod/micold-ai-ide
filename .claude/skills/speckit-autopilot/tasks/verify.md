# Task: check and review a milestone's diff (milestone unit)

When: [implement.md](implement.md) is done and every task in the range is ticked.

| Flow | Review A (`code-review` skill) | Review B | Visual pass |
|---|---|---|---|
| feature | `high` | yes, once | if anything visible changed |
| bugfix | `medium` | no | if anything visible changed |

1. **Scoped gate, with review A in its shadow.** Start the scoped gate detached ([gate.md](gate.md)).
   While it builds, run review **A** on `origin/main...HEAD` at your flow's level, in a fresh subagent
   (`model: "sonnet"`; a scoped round on the fix diff when A has run before). A builds nothing, so it does not wait on the build
   lock. Then wait for the gate ([../rules/waiting.md](../rules/waiting.md)).
   - **A found a real BLOCKER or MAJOR, or the gate is red:** fix, and repeat step 1.
2. **Review B and the visual pass, together.** B: dispatch it in the background per
   [review.md](review.md) with [../rubrics/conformance.md](../rubrics/conformance.md), once per
   milestone. Run it again only after fixing a BLOCKER or MAJOR of B's own; fixes for A or the
   visual pass do not re-run it. Visual pass: the web client's Playwright
   screenshots (`mise run client-e2e`); there is no `visual-pass` skill any more. When
   `scripts/autopilot/visual-change.sh` exits 0, run the `ui-review` skill instead of the plain
   visual pass, as a review round ([review.md](review.md), *UI review*): it runs the lint guards and
   captures the screens into a directory outside the worktree. **An open BLOCKER or MAJOR from
   `ui-review` blocks the PR and fails the close step** ([close.md](close.md)).
   - **B or the visual pass found something real:** fix, run the scoped gate, and go on.
3. **No full gate locally.** CI on the PR runs it; a red CI comes back as [red-ci.md](red-ci.md).
4. Update the ledger, commit, push and open the PR: [pr.md](pr.md). When this PR is the run's last
   (a bugfix), finish the ledger in it: `phase: done`, `next_step: handoff`.

Findings and rounds: [review-rounds.md](review-rounds.md). Red checks for one cause: after the third
failed fix, escalate (category 5). A unit on a **Tier** `light` or `docs` milestone instead
writes `handover` after the second failed fix and returns `FAILED`, so the orchestrator retries it
once as a fresh `"sonnet"` unit at `full` effort ([dispatch.md](dispatch.md)); that unit counts as `full`.

Hands on: return `DONE` with the PR number. Continued later with a red CI log:
[red-ci.md](red-ci.md).
