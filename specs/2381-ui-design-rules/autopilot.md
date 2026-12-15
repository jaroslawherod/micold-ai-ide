# Autopilot ledger: 2381 UI design rules

- **Kind**: feature
- **Supervised**: yes
- **Issue**: #2381
- **Phase**: M0+M1 (audit and mockups; no spec/plan unit)
- **Previous PR**: none

## Goals as stated by the user
(1) UI clear to read; (2) written rules; (3) UI changes must not silently break how screens look: M4 Guards include
Playwright screenshot baselines of key screens (light/dark, wide/narrow, in CI) besides lint for raw values; reuse the
`audit/capture.mjs` screen list. Main-screen findings (sidebar tree, composer, Settings width) are in `audit.md`.

## Decisions
Theme A chosen by the user. Layout chosen by the user: L1 Focus with theme A (recorded on the issue). L2 Workbench and L3 Command-first are not chosen (`mockups/`).
The chosen layout plus theme A will be implemented: M5 restructures the main screen layout (sidebar tree, regions, composer
row, settings width), not only restyling; no functional change. PNGs stay git-ignored and uncommitted.

## Review rounds
None yet.

## Open escalation
None.

## Handover
None. M0+M1 done: audit (counts, 96 screenshots in `audit/*.png`, user findings), three mockup directions with PNGs in
`mockups/png/` (index.png, `{a,b,c}/sheet.png`, 16 boards each). PNGs were rendered with Debian libraries and fonts
extracted privately (user-authorized, outside the repo). Draft PR opened; the user chose L1 Focus with theme A; the rules doc (M2) is next.
