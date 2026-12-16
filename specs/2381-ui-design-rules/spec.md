# Feature Specification: UI design rules

**Feature Branch**: `feat/2381_ui-define-clean-consistent-design-rules-for-the`

**Created**: 2026-12-15

**Status**: Draft

**Input**: GitHub issue #2381 ("UI: define clean, consistent design rules for the micold app and refactor the client to
match") and the owner decisions recorded on it: theme A and layout L1 Focus.

Epic. M0 (audit, `audit.md`) and M1 (mockups, `mockups/`, PR #2603) are done. This spec covers the whole epic, M2 to M6.
The approved mockups are `mockups/layout-1.html` and `mockups/README.md`; the user's findings are in `audit.md`, section
*User findings and goals*. Rules and primitives follow the mockups exactly; a deviation needs the user's approval.

## Decided (owner decisions, not open)

- **Theme A**: warm neutrals, one muted green accent, soft radii (6 / 10 / 16 px), relaxed spacing, a bundled UI font, light and dark.
- **Layout L1 Focus**: a slim tree (daemon > project > worktree > session) on the left; a conversation centered at a readable
  width with tool cards folded; one composer row; changes in a right drawer that opens on demand; Settings as a full-width
  card grid. L2 Workbench and L3 Command-first are not chosen.
- **No functional change.** Every behavior, route, setting and shortcut stays; only look and layout change.
- **No screenshots in the repo.** Screenshots for review go in PR bodies or attachments, never committed.

## Clarifications

### Session 2026-12-15

- Q: What viewport sizes are "wide" and "narrow" for the visual baselines and screenshots? → A: wide 1280x800, narrow 390x800, light and dark, reduced motion (the existing capture setup). _(agent-resolved: specs/2381-ui-design-rules/audit/capture.mjs)_
- Q: Which engines, and where baselines live? → A: left to the plan (FR-009, FR-010), per owner instruction. _(agent-resolved: spec.md#Decisions for the plan)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Contributor follows written rules (Priority: P1)

A contributor or agent building a screen opens one document and finds the scales (spacing, type roles, radii, elevation),
color roles, and per-component rules (buttons, inputs, dialogs, lists, cards, menus, chips, banners, toolbars, composer,
transcript cards) that match theme A and layout L1.

**Why this priority**: every later milestone cites the rules; without them the refactor has no target.

**Independent Test**: open `docs/development/ui-design-rules.md` and, for each listed component, find a rule and a mockup
reference without reading any code.

**Acceptance Scenarios**:

1. **Given** the rules doc, **When** a contributor needs a button for a destructive action, **Then** it states which emphasis to use and where it may appear.
2. **Given** CLAUDE.md and the client's contributor docs, **When** a reader looks for design guidance, **Then** both link to the rules doc.
3. **Given** the doc, **When** compared with `mockups/layout-1.html`, **Then** every scale value, color role and region matches the mockup.

---

### User Story 2 - Primitives and skills encode the rules (Priority: P1)

A small kit (button with primary, tonal, text and destructive emphasis; text field; dialog; card/surface; list row;
banner; text with roles) is the only way screens draw those elements. A `ui-design` skill guides design work and a
read-only `ui-review` skill checks a change against the rules.

**Why this priority**: rules that only live in prose drift; primitives and skills make the right thing the easy thing (Principle VIII).

**Independent Test**: render each primitive in light and dark and compare with the rules doc; run `ui-review` on a diff that breaks a rule and see a finding; check a plan for a visual change cites rules-doc sections through `ui-design`.

**Acceptance Scenarios**:

1. **Given** a screen using a primitive, **When** the theme switches light/dark, **Then** colors, radii and spacing follow theme A with no per-screen overrides.
2. **Given** a visual change in the autopilot feature flow, **When** the plan step runs, **Then** it invokes `ui-design` and the plan cites the rules doc.
3. **Given** a diff touching no UI file, token source or rules doc, **When** autopilot runs, **Then** neither skill runs.
4. **Given** a visual change before its PR, **When** autopilot runs review rounds, **Then** a `ui-review` round runs, its screenshots go in the PR body, and any open finding fails the gate.

---

### User Story 3 - Guards stop silent visual drift (Priority: P1)

CI fails when new code uses a raw color, raw font size, off-scale spacing or off-scale radius in the client, and when a key
screen's appearance changes without an intended baseline update.

**Why this priority**: the third user goal is that UI changes must not silently break how screens look.

**Independent Test**: add a raw color or an off-scale radius in a throwaway change and see lint fail; change a key screen's padding and see the visual regression job fail.

**Acceptance Scenarios**:

1. **Given** a change adding `borderRadius: 7` outside the token layer, **When** CI runs, **Then** lint fails naming the file and line.
2. **Given** a change altering a key screen, **When** the visual regression job runs in light and dark, wide and narrow, **Then** it fails and shows the diff unless the baseline is intentionally updated.
3. **Given** the screens listed in `audit/capture.mjs`, **When** the baselines are defined, **Then** the key screens reuse that list.

---

### User Story 4 - Main screen is clear to read (Priority: P1)

A user sees daemon, project, worktree and session as visibly different levels in a slim sidebar tree, a centered
conversation with folded tool cards, one composer row, and changes in a right drawer.

**Why this priority**: the user named the main screen the worst (hard to follow, cluttered); it is the point of the epic.

**Independent Test**: compare the running app with `mockups/layout-1.html` at wide and narrow widths, light and dark.

**Acceptance Scenarios**:

1. **Given** the sidebar, **When** it shows a daemon, a project and a worktree, **Then** the three differ by badge, weight, indent and guide line, and its buttons are compact.
2. **Given** the composer, **When** displayed, **Then** Model, Mode, Effort and Attach are the same chip in one row and no `+` menu repeats them.
3. **Given** a long transcript, **When** shown on a wide window, **Then** the conversation is centered at a readable width and tool cards are folded; a failing tool card is open.
4. **Given** changes exist, **When** the user opens the changes drawer, **Then** it appears on the right on demand and closes without losing the conversation.
5. **Given** Settings on a wide window, **When** opened, **Then** sections fill the full width as a card grid with no tall column beside an empty area.

---

### User Story 5 - Every other screen matches (Priority: P2)

Navigation shell, overview, review and changes, settings, setup and onboarding, dialogs and menus, empty and error states
all use the primitives and theme A, delivered one area per PR with before/after screenshots in the PR body.

**Why this priority**: consistency across the app, after the main screen sets the pattern.

**Independent Test**: for each area, its PR shows before/after screenshots in light and dark, wide and narrow, and existing tests pass.

**Acceptance Scenarios**:

1. **Given** an area PR, **When** reviewed, **Then** its body holds before/after screenshots and `ui-review` reports no open finding.
2. **Given** all area PRs merged, **When** the lint guard runs, **Then** no raw colors, font sizes, off-scale spacing or radii remain in `apps/client/src` outside the token layer.

---

### User Story 6 - Cleanup (Priority: P3)

Dead styles and one-off components are removed; the docs match the new UI (e2e and layout-parity tests were updated in each M5 PR).

**Independent Test**: full unit and e2e suites pass; no unused style or component remains (lint or dead-code check).

**Acceptance Scenarios**:

1. **Given** M5 is merged, **When** cleanup runs, **Then** removed code has no remaining references and all tests pass.

### Edge Cases

- Narrow window: the sidebar tree and right drawer collapse without hiding any action; Settings grid reduces columns.
- Light and dark: every rule holds in both; status colors stay distinguishable in each.
- Empty, loading and error states each have a defined look (banner above the conversation, failing tool card open).
- Long names (worktree, session, daemon) truncate in the tree without breaking the level cues.
- A bundled font fails to load: text falls back to a system font without layout breakage.
- Concurrent sessions (Principle II): many sessions under a worktree remain scannable in the tree.
- Browser parity (Principle VI): theme A rules and the bundled font hold on current Chromium, Firefox and Safari; engine differences in font rendering must not break layout.
- Visual baselines differ across machines (font rasterization): the guard must be stable, not flaky (SC-003).
- An intended look change: the baseline update path is explicit and reviewed.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The repository MUST contain `docs/development/ui-design-rules.md` with spacing scale, type scale with roles, radii (6 / 10 / 16) and elevation, color roles, density, iconography, motion, light and dark, empty/loading/error states, and per-component rules (buttons, inputs, dialogs, lists, cards, menus, chips, banners, toolbars, composer, transcript cards).
- **FR-002**: The rules MUST match theme A and layout L1 as drawn in `mockups/layout-1.html`; any deviation needs the user's recorded approval.
- **FR-003**: CLAUDE.md and the client's contributor docs MUST link to the rules doc.
- **FR-004**: The token source (`crates/micold-core/src/tokens/`) MUST change only where a scale changes, and the generated tokens MUST be regenerated from it.
- **FR-005**: The client MUST bundle its UI font and fall back to a system font when it cannot load.
- **FR-006**: A primitive kit MUST exist: button (primary, tonal, text, destructive), text field, dialog, card/surface, list row, banner, text with roles, each light/dark aware with typed props (Principle VIII).
- **FR-007**: Screens MUST stop using the underlying Paper components directly where a primitive exists.
- **FR-008**: A lint or test MUST fail CI on raw colors, raw font sizes, and off-scale spacing or radii in `apps/client/src` outside the token layer.
- **FR-009**: Playwright visual regression MUST cover key screens (reusing the `audit/capture.mjs` screen list) in light and dark, wide and narrow, and MUST run in CI on Chromium; the plan MUST state whether Firefox and Safari (WebKit) are covered too and justify any engine left out, since Principle VI requires parity on all three.
- **FR-010**: Baseline images for visual regression MUST NOT be committed to the repository. How they are produced and kept (for example generated in CI, or stored as CI artifacts) is a decision for the plan.
- **FR-011**: Screenshots for refactor PRs MUST go in PR bodies or attachments, never committed.
- **FR-012**: A new `ui-design` skill (forked via `context: fork`, on a cheaper model, read-only) MUST exist, built after the rules and encoding them; speckit-autopilot MUST invoke it in the plan step for visual changes. A **visual change** is a diff touching UI files under `apps/client/src`, the token source `crates/micold-core/src/tokens/`, or the rules doc; a diff touching none of these skips both skills.
- **FR-013**: A new `ui-review` skill MUST exist: forked, on a cheaper model, read-only; speckit-autopilot MUST run it as a review round before the PR for visual changes, put its screenshots in the PR body, and fail closed while findings are open.
- **FR-014**: CLAUDE.md's model-pinning list MUST name the new skill types, and CLAUDE.md MUST link the rules doc.
- **FR-015**: The main screen MUST be restructured to L1: slim tree with distinct daemon, project, worktree and session levels, compact sidebar buttons, labelled regions, centered conversation with folded tool cards, one composer row (Model, Mode, Effort, Attach as the same chip, no `+` menu), changes in a right drawer on demand, Settings as a full-width card grid.
- **FR-016**: Remaining areas MUST be refactored one PR per area: shell and navigation, session list and sidebar, transcript and tool cards, composer, review and changes, settings, setup and onboarding, overview, dialogs and menus.
- **FR-017**: Each M5 area PR MUST update the e2e and layout-parity (spec 019) assertions its restructure breaks, keeping the behavior tested unchanged. M6 MUST remove dead styles and one-off components and update docs.
- **FR-018**: No functional change: no behavior assertion is removed or weakened, and the unit and e2e suites are green at every merge.
- **FR-019**: Each milestone M2 to M6 MUST be its own PR (M5 one per area), each with the documentation Principle VII requires.

### Key Entities

- **Design rules doc**: the written scales, roles and per-component rules; the source of truth for the skills and lint.
- **Token layer**: Rust-sourced, generated TypeScript values the client reads; the only place raw values may live.
- **Primitive**: a shared component with typed props that screens use instead of raw Paper components.
- **Key screen**: a screen in the capture list with a visual baseline per theme and width (wide 1280x800, narrow 390x800).
- **Baseline**: the reference image set for visual regression, kept outside the repository (FR-010).

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: The rules doc is linked from CLAUDE.md and the client docs, and covers every component named in FR-001.
- **SC-002**: Zero raw colors, font sizes, off-scale spacing or radii in `apps/client/src` outside the token layer, enforced by CI (audit baseline: 17 raw radii, 8 raw spacings).
- **SC-003**: Visual regression covers every key screen in four variants (light/dark, wide/narrow); an unintended change fails CI in 100% of seeded trials, and an unchanged commit passes in 10 of 10 reruns.
- **SC-004**: Count of direct Paper `Button`, `TextInput` and `Dialog` uses outside the primitives falls from 132 / 44 / 43 to 0.
- **SC-005**: Every refactor PR body holds before/after screenshots; the repo holds none added by this epic.
- **SC-006**: Unit and e2e suites are green at every milestone merge, with no behavior assertion removed or weakened.
- **SC-007**: A reviewer comparing the running main screen with `layout-1.html` finds every region and the composer row as drawn.
- **SC-008**: `ui-design` and `ui-review` skills exist, both with frontmatter forked, cheaper model and read-only; the autopilot feature flow invokes them on a visual change and skips them otherwise.

## Milestones

| M | Scope | PR |
|---|---|---|
| M0 | Audit (`audit.md`) | #2603, merged |
| M1 | Mockups, owner picked theme A and L1 | #2603, merged |
| M2 | Rules doc; token changes where a scale changes; `ui-design` and `ui-review` skills wired into speckit-autopilot (after the rules, encoding them); CLAUDE.md model-pinning list and rules-doc link | one PR |
| M3 | Primitives kit | one PR |
| M4 | Guards: lint for raw values; Playwright visual regression of key screens (light/dark, wide/narrow) in CI | one PR |
| M5 | Refactor by area (FR-016); the main-screen restructure (FR-015) is delivered by the sidebar, transcript, composer, changes and settings area PRs, sidebar first | one PR per area |
| M6 | Cleanup and docs | one PR |

## Out of Scope

- Any functional, data, protocol or daemon change.
- Layouts L2 and L3, other themes, new features.
- Committing screenshots or baseline images.
- Redesign of the mockups; changes to the approved look need the user.

## Assumptions

- The bundled UI font is chosen in M2 from open-licensed options and recorded in the rules doc.
- The key-screen list starts from `audit/capture.mjs` and is trimmed in the plan.
- The mockups use a 5 px unit, 14 px base text and 6/10/16 radii; the rules doc fixes final scale values.

## Decisions for the plan

- **Visual baseline storage** (owner order: no screenshots in the repo): generate baselines in CI on the target branch and compare against them, or store them as CI artifacts. The plan picks one, with how an intended change updates the baseline and how font-rendering flakiness is avoided.
