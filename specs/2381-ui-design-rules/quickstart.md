# Quickstart: verify the epic

A. Automated (per milestone, then at M6)
1. `pnpm --filter @micold/client lint` - zero new violations; at M6 no suppressions file.
2. `pnpm --filter @micold/client test` - Jest incl. `designTokens.test.ts` and primitive tests.
3. `scripts/tests/tokens-ts-drift.test.sh`, `ui-rules-doc.test.sh`, `ui-skills.test.sh`, `no-new-images.test.sh`.
4. `mise run client-e2e` - 3-engine functional and geometry specs.
5. `mise run client-visual` - Chromium pixel diff against a baseline built from `origin/main`.
6. SC-003 trial: change a screen's padding; the visual job must fail. Rerun an unchanged commit 10 times; all pass.

B. Visual pass (reviewer, per M5 PR)
1. Run the mock build (`pnpm --filter @micold/client start:mock`); open the area at 1280x800 and 390x800, light and dark.
2. Compare with `specs/2381-ui-design-rules/mockups/layout-1.html` (region labels, tree levels, composer row, drawer, settings grid).
3. Confirm the PR body holds before/after screenshots and `ui-review` reported no open finding.
