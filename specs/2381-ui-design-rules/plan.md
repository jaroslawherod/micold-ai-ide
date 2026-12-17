# Implementation Plan: UI design rules

**Branch**: `feat/2381_ui-define-clean-consistent-design-rules-for-the` | **Date**: 2026-12-15 | **Spec**: [spec.md](spec.md)

**Input**: `specs/2381-ui-design-rules/spec.md` (clarified). Owner-fixed: theme A, layout L1 Focus, no screenshots committed.

## Summary

Epic M2 to M6: write the rules, encode them in a primitive kit, two skills and CI guards, then restyle and restructure the
client area by area. Technical approach (decisions and rejected alternatives in [research.md](research.md)):

- **Rules first (M2)**: `docs/development/ui-design-rules.md`; Rust token changes only where a scale changes (radii 6/10/16,
  spacing on the 5 px unit); a bundled UI font; skills `ui-design` and `ui-review` wired into speckit-autopilot and CLAUDE.md.
- **Primitives (M3)**: `apps/client/src/components/ui/` exports `AppButton`, `AppTextField`, `AppDialog`, `AppCard`,
  `AppListRow`, `AppBanner`, `AppText` ([contracts/primitives.md](contracts/primitives.md)).
- **Guards (M4)**: three local ESLint rules plus a `no-restricted-imports` rule for Paper; existing violations baselined with
  ESLint bulk suppressions that only shrink ([contracts/lint.md](contracts/lint.md)). Visual regression in a new
  `client-visual` CI job: Chromium pixel diff against baselines generated in CI from the merge base (never committed), plus a
  geometry-parity spec on Chromium, Firefox and WebKit ([contracts/visual-regression.md](contracts/visual-regression.md)).
- **Refactor (M5)**: nine area PRs, sidebar first; each converts its files to primitives, restyles to theme A, restructures to L1
  where the area owns a region, and removes its suppressions.
- **Cleanup (M6)**: dead styles and one-offs, empty the suppression file, docs.

## Technical Context

**Language/Version**: TypeScript 5 / React 19 / React Native 0.88 (Expo 58, web export); Rust 1.x for `micold-core` tokens.

**Primary Dependencies**: `react-native-paper` 5 (wrapped by the primitives), `eslint` 10.15 (bulk suppressions built in), `@playwright/test` 1.65, `@expo-google-fonts/*` (OFL fonts), `jest` + `@testing-library/react-native`.

**Storage**: N/A at runtime. CI baselines live in the GitHub Actions cache keyed by the merge-base SHA, never in the repository.

**Testing**: Jest (lint rules, primitives), Playwright (geometry on 3 engines, pixel diff on Chromium), shell tests under `scripts/tests/`, existing e2e and layout-parity (spec 019) suites kept green.

**Target Platform**: web client on current Chromium, Firefox, Safari (WebKit); phone and desktop widths via one 600 px breakpoint (`theme/layout.ts`).

**Project Type**: web client (TypeScript) in a Rust workspace.

**Performance Goals**: `client-visual` job under 15 minutes, one extra export on a cache miss.

**Constraints**: no functional change (FR-018); no images committed (FR-010, FR-011); the existing committed `apps/client/e2e/screenshots/` set predates this epic and is neither extended nor touched.

**Scale/Scope**: 200 client files, 113 import Paper, 132 Button, 44 TextInput, 43 Dialog uses; 24 capture states.

## Constitution Check

| Principle | Status |
|---|---|
| I. Test-First | PASS. Each lint rule and primitive is preceded by a failing Jest test; the visual job is seeded with a failing change (SC-003); skills get a frontmatter shell test first. Test layers: [research.md](research.md) R10. |
| II. Multi-Session Support | PASS. No state added. L1 keeps many sessions under a worktree scannable (edge case); checked by the sidebar geometry spec. |
| III. Worktree Integration | PASS. Sidebar keeps daemon > project > worktree > session and the "Default" root location; no behavior change. |
| IV. Kubernetes Runtime | PASS. Nothing runs outside pods; CI-only cache; no new service. |
| V. TypeScript + RN client, Rust core | PASS. Client stays the only UI; tokens remain Rust-sourced and generated; primitives take typed props. |
| VI. Web client reach | PASS with a stated split: pixel baselines on Chromium only, geometry assertions on all three engines for every key screen and variant (R2). Justified in Complexity Tracking. |
| VII. Documentation | PASS. Rules doc (M2), `client.md` and `client-theme.md` updates, user-guide screenshots untouched, each PR documents its area. |
| VIII. Reusable UI foundation | PASS. This epic implements it: one kit, lint banning direct Paper use outside it. |

Post-design re-check: unchanged.

## Project Structure

### Documentation (this feature)

```text
specs/2381-ui-design-rules/
├── spec.md, audit.md, autopilot.md, mockups/, audit/   # existing
├── plan.md  research.md  data-model.md  quickstart.md
└── contracts/
    ├── primitives.md           # AppButton ... AppText props
    ├── lint.md                 # rules, scale source, baseline file
    ├── visual-regression.md    # job, baselines, update path, flake controls
    └── skills.md               # ui-design and ui-review shape and wiring
```

### Source code

```text
docs/development/ui-design-rules.md                  # M2 (new); linked from CLAUDE.md, client.md, client-theme.md
crates/micold-core/src/tokens/{shape,tables,...}.rs  # M2: radii 6/10/16, spacing unit; regenerate tokens.generated.ts
apps/client/src/theme/tokens.generated.ts            # generated, drift-checked
apps/client/src/platform/fonts.ts                    # M2: bundled UI font, system fallback
apps/client/src/components/ui/                       # M3 (new): the kit + index.ts; existing AppDialog moves here
apps/client/eslint-rules/design-tokens.js            # M4 (new): no-raw-radius, no-raw-spacing, no-raw-type
apps/client/eslint.config.js                         # M4: register rules, restricted Paper imports
apps/client/eslint-suppressions.json                 # M4 (new): baseline, shrinks per M5 PR, deleted in M6
apps/client/tests/lint/designTokens.test.ts          # M4: rules, suppressions only shrink
apps/client/playwright.visual.config.ts              # M4 (new): Chromium pixel project
apps/client/e2e/visual/                              # M4 (new): screens.ts (from capture.mjs), visual.spec.ts
apps/client/e2e/geometry.spec.ts                     # M4 (new): 3-engine layout parity
.github/workflows/ci.yml                             # M4: client-visual job (labeled trigger reused), added to `ci complete` needs
scripts/tests/ui-rules-doc.test.sh, ui-skills.test.sh   # M2 (capture list from audit/capture.mjs; M4 repoints to screens.ts)
scripts/tests/no-new-images.test.sh                     # M4
scripts/autopilot/{visual-change,ui-capture}.sh         # M2 (ui-capture lists screens from audit/capture.mjs; M4 repoints to screens.ts)
.claude/skills/ui-design/SKILL.md, .claude/skills/ui-review/SKILL.md   # M2 (new)
.claude/skills/speckit-autopilot/tasks/{plan,verify,pr}.md             # M2: wiring
CLAUDE.md                                            # M2: pin list, rules link
```

**Structure Decision**: primitives in `components/ui/` (not a new package) because `components/` is the existing shared
library (Principle VIII) and a sub-folder gives the lint a single allow-path for Paper imports.

## Milestones

| M | Content | Depends on |
|---|---|---|
| M2 | Rules doc; tokens (6/10/16, 5 px unit) regenerated; font; `ui-design`, `ui-review`, wiring, CLAUDE.md | none |
| M3 | Kit in `components/ui/` with Jest tests; `AppDialog` and banners moved; docs of the API in rules doc | M2 |
| M4 | Lint + suppressions baseline; `client-visual` job; geometry spec; no-new-images test | M3 (rules ban Paper outside the kit) |
| M5.1 | Session list and sidebar (L1 tree, compact buttons) | M4 |
| M5.2 | Shell and navigation (regions, top bar, narrow collapse, right-drawer host) | M5.1 |
| M5.3 | Transcript and tool cards (centered column, folded cards, error card open) | M5.2 |
| M5.4 | Composer (one chip row, no `+` menu) | M5.3 |
| M5.5 | Review and changes (right drawer, diff) | M5.2 |
| M5.6 | Settings (full-width card grid) | M5.2 |
| M5.7 | Setup and onboarding | M5.2 |
| M5.8 | Overview | M5.2 |
| M5.9 | Dialogs and menus (remaining Paper `Dialog`/`Menu` uses) | M5.1 to M5.8 |
| M6 | Dead styles, one-offs, empty suppressions, docs | M5.* |

Each M5 PR: before/after screenshots in the body (light/dark, wide/narrow), `ui-review` clean, its e2e and spec 019 edits
(FR-017), its suppression entries removed, the visual job label applied for the intended change.

## Complexity Tracking

| Deviation | Why needed | Simpler alternative rejected because |
|---|---|---|
| Pixel baselines on Chromium only (Principle VI) | Cross-engine pixel diffs flake on font rasterization and WebKit on Linux is not Safari | Three-engine pixel baselines triple cost and flake (SC-003); geometry on all three covers parity (R2) |
