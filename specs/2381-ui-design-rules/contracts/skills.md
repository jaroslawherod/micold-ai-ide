# Contract: `ui-design` and `ui-review` skills (M2)

Both in `.claude/skills/<name>/SKILL.md`, frontmatter: `context: fork`, `model: sonnet`, `allowed-tools: Read, Bash(git diff:*),
Bash(grep:*), Bash(scripts/autopilot/visual-change.sh:*)` (no Edit, no Write in either), `user-invocable: true`. `ui-review` adds exactly `Bash(scripts/autopilot/ui-capture.sh:*)` and `Bash(pnpm --filter @micold/client lint)`. They take paths and a
change description as arguments, like `speckit-analyze` (CLAUDE.md, forked skills). Both start with `scripts/autopilot/visual-change.sh`
and return `SKIP: no visual change` when it exits 1.

**`ui-design`** (plan step): reads `docs/development/ui-design-rules.md` and `mockups/layout-1.html` sections for the planned
screens; returns a list of rules to cite (section anchors), the primitives to use or the missing one to add, the token values,
the states to define (empty, loading, error), and the narrow behavior. The plan or tasks file must quote its section anchors.

**`ui-review`** (before the PR): reads the diff, the rules doc and the lint output; runs the area's Playwright capture at the four
variants into the scratchpad; reports findings as the reviewer contract of `tasks/review.md` (`VERDICT`, `F<n> [BLOCKER|MAJOR|MINOR]`).
Checks: rule violations, bypassed primitives, mismatch with L1 regions, light/dark and narrow breakage, weakened assertions.
Screenshots are written outside the worktree and pasted into the PR body by the unit (never committed). Any BLOCKER or MAJOR open
fails closed (counts as a review round: `review-rounds.md`).

**Wiring** (M2 edits):
- `.claude/skills/speckit-autopilot/tasks/plan.md` step 1: for a visual change, invoke `ui-design` and cite its anchors.
- `tasks/verify.md` step 2: for a visual change, run `ui-review` in place of the plain visual pass; open findings block the PR.
- `tasks/pr.md`: PR body holds before/after screenshots for a visual change; apply label `visual-update` when the look changes on purpose.
- `scripts/autopilot/visual-change.sh`: exit 0 when `git diff --name-only origin/main...HEAD` touches `apps/client/src/`,
  `crates/micold-core/src/platform/tokens/` or `docs/development/ui-design-rules.md`, else exit 1.
- `CLAUDE.md`: pin list names `ui-design` and `ui-review` (forked, sonnet); a "UI changes" line links the rules doc.
- `scripts/autopilot/ui-capture.sh <out-dir>` (M2): exports the mock build and captures the screen list at the four variants into `<out-dir>` outside the worktree; no baseline compare, nothing committed. In M2 it reads the screen list of `specs/2381-ui-design-rules/audit/capture.mjs`; M4 repoints it to `apps/client/e2e/visual/screens.ts` and `ui-skills.test.sh` then asserts that path.
- `scripts/tests/ui-skills.test.sh`: frontmatter fields, exact tool lists, no write tools, wiring greps, `visual-change.sh` on sample diffs (SC-008).
