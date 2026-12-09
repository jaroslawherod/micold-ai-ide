# Quickstart: validating #2296

## A. Automated
1. `cd apps/client && npm ci` (cloud has no `node_modules`).
2. `mise run test` is heavy; for client logic: `pnpm --filter ./apps/client test -- transcript` (jest).
3. Mock-build e2e: `cd apps/client && npx playwright test transcript-state composer composer-enter background-subagent long-transcript pseudo rtl phone` in all three browsers.
4. `mise run gate` before pushing.

## B. Visual pass (SC-002, SC-004)
Run `e2e/screenshots.spec.ts` and compare the transcript shots with [mockups/intended.png](mockups/intended.png) for layout and hierarchy only (colours come from theme tokens, not the mockup's exact values; the app is used in dark mode): conversation bubbles, one avatar per assistant run, collapsed tool cards, header with pill and figures without scrolling, pill composer with "+" and Send (no chevron), Raw events toggle in the header. Check light, dark, high-contrast, pseudo-locale, rtl and phone width.

## C. Behaviour
Push a tool call then its result through the mock: one card, running then done. Open it: monospace input and result. Toggle Raw events: raw lines return. Hold a permission prompt: header says "needs your answer"; the attention card keeps its buttons.
