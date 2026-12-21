# Plan drift, M1

`scripts/autopilot/plan-drift.sh specs/2377-markdown-session-view M1` reports 19 `UNPLANNED`
paths under `apps/client/` and `MISSING e.x/i.png`. Both are false positives: the script's path
pattern does not match `.ts`, `.tsx` or `.js` files, so it does not see the planned client paths.

- Every `UNPLANNED apps/client/...` path is named by a task of T001-T025 (checked by hand in review
  B M1): `package.json` T001, `jest.config.js` T002, `tests/support/legacyMarkdown.tsx` T003,
  `src/components/markdown/*` T004-T015, `platform/openLink.ts` and its test T008/T009,
  `tests/components/noColourLiterals.test.ts` T011, `TranscriptView.tsx` and `PermissionCard.tsx`
  T016, `e2e/markdown.spec.ts` T019, `i18n/*.json` T020.
- `e.x/i.png` is a URL in T018's text, not a path.
