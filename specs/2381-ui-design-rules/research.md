# Research: UI design rules (#2381)

Each decision: choice, why, rejected alternatives. Evidence is from the repo at plan time.

## R1. Where visual baselines live (FR-010)

**Decision**: baselines are generated in CI from the merge base and cached in the GitHub Actions cache under
`visual-baseline-<merge-base-sha>-<playwright-version>`. Main pushes save the entry; a pull request restores it, and on a miss
builds the merge-base in a worktree and captures it in the same job. Nothing is committed and no artifact must be fetched.
The Playwright snapshot directory (`apps/client/e2e/visual-baseline/`) is git-ignored.

**Why**: the repo already runs Playwright in CI and uploads artifacts with 7-day retention; artifacts expire and need a
cross-workflow download, while the cache is addressable by key, scoped so a PR reads the default branch's entries, and a miss
degrades to "regenerate" rather than "fail". Same-job regeneration also removes machine drift (R3).

**Rejected**: committed PNGs (owner order). CI artifacts as the store (expire; a PR on an older base has no matching artifact).
Always capture base and head in every PR run (correct but doubles every run; kept only as the miss fallback). An external
service such as Chromatic or Percy (data leaves the repo's CI, new cost, new account; Principle IV spirit).

## R2. Engines

**Decision**: pixel diff on Chromium (the reference browser of the existing visual pass, `playwright.config.ts`). Firefox and
WebKit run `e2e/geometry.spec.ts` over the same screen list and four variants: bounding boxes of named regions (sidebar width,
conversation max width, composer one row, drawer side), no horizontal overflow, no clipped text in the tree, bundled-font
fallback renders without layout break. The default `playwright.config.ts` already runs all three engines for functional specs.

**Why**: Principle VI requires parity, not identical pixels. Playwright's WebKit is not Safari and Linux rasterization differs
per engine, so a pixel diff there flags the engine, not the change. Geometry fails for real parity breaks.

**Rejected**: pixel baselines for three engines (3x storage and runtime, SC-003 flake risk). Chromium only (leaves Principle VI
unverified for the new layout).

## R3. Flake control (SC-003)

Reduced motion; `animations: "disabled"`, `caret: "hide"`; `await document.fonts.ready` (fonts are bundled, so no system
font dependence); mock build and seeded data are deterministic; `page.clock` fixed so relative times do not move;
fixed viewports 1280x800 and 390x800, `colorScheme` light and dark; per-shot `maxDiffPixelRatio: 0.002`.

**Decision**: these controls plus the double-capture save and same-job re-verify. **Rejected**: a Playwright Docker image (adds an image pin to maintain; same-job re-verify already removes drift); retries until green (hides real diffs); a large pixel tolerance (hides a 1 px padding change). The main-push save
step captures twice and refuses to save when the two disagree. A PR failure against a cached baseline is re-verified against a
same-job fresh capture of the merge base before it fails, which excludes cross-runner drift. M4 acceptance: 10 reruns of an
unchanged commit pass and a seeded padding change fails (SC-003).

## R4. Intended look changes

**Decision**: a failing visual job uploads `visual-diff` (expected, actual, diff; 7 days) and writes the changed screens to the
job summary. A PR that changes the look on purpose carries the label `visual-update`: the job then reports the diff and passes.
Merge updates the baseline, because main's next push saves the new entry. The autopilot applies the label only after `ui-review`
is clean and the PR body holds before/after screenshots (FR-013).

**Rejected**: `--update-snapshots` commits (images in the repo). A manual re-baseline job (extra step, easy to forget).

## R5. Lint design (FR-008)

**Decision**: three local ESLint rules in `apps/client/eslint-rules/design-tokens.js`, scales read from `tokens.generated.ts`:
`no-raw-radius` (numeric `border*Radius` not in `shape`), `no-raw-spacing` (numeric padding, margin, gap, rowGap, columnGap
not 0 and not in `spacing`), `no-raw-type` (`fontSize`, `lineHeight`, `letterSpacing`, `fontWeight`, `fontFamily` literals
outside `src/theme/` and `src/platform/fonts.ts`). `no-restricted-imports` bans Paper `Button`, `TextInput`, `Dialog`, `Text`,
`Surface`, `Card` outside `components/ui/` and `src/theme/`. Colors stay on the existing `no-restricted-syntax` rule
(`eslint.config.js`, 2174 SC-014; already zero violations).

**Baseline**: ESLint 10's built-in bulk suppressions, `eslint-suppressions.json` (per file, per rule, a count). New code fails;
a file may only get cleaner, and an unused suppression fails the run unless pruned, so each M5 PR must prune its files
(`eslint --prune-suppressions`). A Jest test asserts the total never grows against the committed file's value at M4 and that
M6 leaves it absent. Result: CI green at M4 with all existing violations (17 radii, 8 spacings, 4 weights, 17 families, 132/44/43
Paper uses), zero at M6 (SC-002, SC-004).

**Rejected**: a hand-kept allowlist file (reimplements suppressions, no count, no prune). `--max-warnings` budget (a fix in one
file hides a new violation in another). Stylelint or a regex script (no AST, misses computed keys). Making violations warnings
(never reaches zero by force).

## R6. Primitives API

Wrap Paper, do not replace it: Paper supplies a11y, theming and the web fallbacks already in use (Principle VI). Each primitive
takes typed props, reads colors from `useTheme()` and scale values from tokens, and offers no free-form `style` color or
radius override. Full API: [contracts/primitives.md](contracts/primitives.md). `AppDialog` exists (overlay stack, Escape) and
keeps its behavior; `NoticeBanner` and `ConnectionBanner` presentation fold into `AppBanner`; `SettingsCard` becomes a use of
`AppCard`.

**Rejected**: a new design-system package (no second consumer, extra build). Replacing Paper (out of scope, large risk).
Style-prop escape hatches (the audit's 17 raw radii came from them).

## R7. Tokens and font

Radii become 6 / 10 / 16 (`shape.small/medium/large`; `extraSmall`, `extraLarge` stay only if a component needs them, else are
removed with the generator and drift test). Spacing moves to the mockup's 5 px unit (xs 5, sm 10, md 15, lg 20, xl 30; final in
the rules doc, M2). The UI font is chosen in M2 from open-licensed families already published as `@expo-google-fonts` (Inter, IBM
Plex Sans, Public Sans), compared on the mockup; Fira Mono stays for code. Roboto stays as a fallback only if the pick fails to
load.

**Rejected**: keeping the 4 px spacing scale and 4/8/12/16/28 radii (not theme A); a CDN or system-only font (breaks FR-005 and offline use); a variable font file (larger bundle, uneven web support). All bundled through the bundler as today (`platform/fonts.ts`), never from a CDN.

## R8. Skills (FR-012 to FR-014)

Both are forked, `model: sonnet`, read-only (no Edit/Write; `allowed-tools` read and shell for `git diff`, `grep`; `ui-review` also `scripts/autopilot/ui-capture.sh` and the client lint). Shape and wiring: [contracts/skills.md](contracts/skills.md). Visual-change test is path based, in one shell helper
shared by both skills and autopilot: `scripts/autopilot/visual-change.sh` (diff touches `apps/client/src/**`,
`crates/micold-core/src/tokens/**`, or `docs/development/ui-design-rules.md`). Everything else skips both.

**Rejected**: a diff classifier by model (cost, non-deterministic, SC-008 needs a testable rule); running both skills on every change (cost); `model: opus` (read-only checks against written rules do not need it).

## R9. M5 split

By area per FR-016 so each PR is reviewable by screenshots: sidebar first because it sets the tree pattern and tests most of the
primitives; shell second because later areas sit in its regions; dialogs and menus last because they sweep what remains.
Order and dependencies: plan.md, Milestones.

**Decision**: nine area PRs. **Rejected**: one M5 PR (unreviewable, FR-019); a split by layer such as tokens, then components (no screen to screenshot, no visible result per PR); the main screen as one PR (too large; sidebar, transcript, composer, changes and settings each stand alone).

## R10. Test layers

| Requirement | Layer |
|---|---|
| FR-001 to FR-003 | `scripts/tests/ui-rules-doc.test.sh`: headings per component, links from CLAUDE.md and client docs |
| FR-004 | existing `tokens-ts-drift.test.sh`, Rust token unit tests |
| FR-005 | Jest `fonts` test (fallback path exists), geometry spec font-fallback case |
| FR-006, FR-007 | Jest (RNTL) per primitive in light and dark; lint rule bans bypass |
| FR-008 | Jest ESLint child-process tests (pattern of `colourLiterals.test.ts`) |
| FR-009, FR-010 | Playwright visual (Chromium) and geometry (3 engines); `no-new-images.test.sh` |
| FR-011 | `pr.md` task text; `no-new-images.test.sh` |
| FR-012 to FR-014 | `scripts/tests/ui-skills.test.sh` (frontmatter, wiring greps, skip rule via `visual-change.sh`) |
| FR-015 to FR-017 | per-area Playwright (functional + geometry) and updated spec 019 assertions; quickstart section B visual pass |
| FR-018 | the whole existing Jest and e2e suites stay green; review rubric forbids weakened assertions |
