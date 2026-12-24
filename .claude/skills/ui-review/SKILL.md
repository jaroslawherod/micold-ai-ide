---
name: "ui-review"
description: "Review a diff or a running screen of the micold client against the UI design rules: lint, raw values, off-scale spacing, primitives, before/after screenshots at four variants. Reports findings by rule id. Read-only."
argument-hint: "Paths of the spec/plan, the base ref and the screens touched"
user-invocable: true
disable-model-invocation: false
context: fork
model: sonnet
allowed-tools: Read, Bash(git diff:*), Bash(grep:*), Bash(scripts/autopilot/visual-change.sh:*), Bash(scripts/autopilot/ui-capture.sh:*), Bash(pnpm --filter @micold/client lint)
---

# ui-review

Review a visual change against `docs/development/ui-design-rules.md`. You only read and run the
listed commands; you never edit or write a file in the worktree.

## Steps

1. Run `scripts/autopilot/visual-change.sh`. On exit 1 return exactly `SKIP: no visual change`.
2. Read the rules doc, the diff (`git diff origin/main...HEAD`, file by file) and the plan's cited
   rule ids. Run `pnpm --filter @micold/client lint` and keep its output.
3. Capture the touched screens at the four variants (wide and narrow, light and dark) into a
   directory outside the worktree, for example the scratchpad: `scripts/autopilot/ui-capture.sh <out-dir>`.
   Look at the images and compare with the mockup `specs/2381-ui-design-rules/mockups/layout-1.html`.
   The caller pastes the paths into the PR body; screenshots are never committed.
4. Check: raw colours, font sizes, radii and off-scale spacing; Paper components used instead of the
   primitives; mismatch with the L1 regions; light/dark and narrow breakage (overflow, clipped text);
   missing empty/loading/error states; weakened assertions in tests.
5. Return only this contract (`tasks/review.md` of speckit-autopilot):
   ```
   VERDICT: CLEAN | CHANGES
   F1 [BLOCKER|MAJOR|MINOR] <file>:<line> — <what is wrong> (<rule id>)
      Evidence: <one line>
      Fix: <concrete change>
   SCREENSHOTS: <out-dir>
   ```
   `CHANGES` only for a BLOCKER or MAJOR that can be pointed at. At most 8 findings.
   An open BLOCKER or MAJOR fails closed: the unit's close step does not pass.
