# TDD cycle log: 2377 M1 (T001-T025)

There is no `tdd/test-list.md` for this feature: tasks.md orders each test before its code (T004-T005
before T006-T007, T008 before T009, T010-T013 before T014-T016, T017-T019 before T021-T023). Each
entry is one layer's cycle, recorded from the runs as they happened. The full-suite baseline run was
lost to a daemon restart (OOM); targeted runs only, the full suite runs in `mise run gate`.

## Link policy and lexing (T004-T007)

- **Tests**: `apps/client/tests/markdown/linkPolicy.test.ts`, `apps/client/tests/markdown/lex.test.ts`.
- **Red** (`pnpm --filter @micold/client test -- tests/markdown/linkPolicy.test.ts tests/markdown/lex.test.ts`, stubs returning `null`, `[]`, `""`):
  `Tests: 10 failed, 21 passed` — `Expected: "http://example.com/a" Received: null`; `Expected length: 1 Received length: 0`.
  `marked` imported under Jest with the T002 allow-list (the file compiled).
- **Green**: `safeLinkTarget` (scheme regex after trim, any control character rejects), `lexSafely`, `blockKey`, `refsKey`; 31 passed.
- **Refactor**: none needed.

## openExternalLink (T008-T009)

- **Test**: `apps/client/tests/platform/openLink.test.ts` `describe("openExternalLink")`.
- **Red** (`pnpm --filter @micold/client test -- tests/platform/openLink.test.ts`, empty stub): `Tests: 3 failed, 6 passed` — `Expected number of calls: 1 Received number of calls: 0`.
- **Green**: `openExternalLink` re-checks with `safeLinkTarget`; `openLink` keeps its http/https check and delegates; 9 passed.
- **Refactor**: none needed.

## Renderer (T003, T010-T016)

- **Tests**: `apps/client/tests/markdown/Markdown.test.tsx` (elements, edge cases, theme and selection),
  `apps/client/tests/transcript/TranscriptView.test.tsx` (user message as markdown, plan table and code).
- **Red** (`pnpm --filter @micold/client test -- tests/markdown/Markdown.test.tsx tests/transcript/TranscriptView.test.tsx`,
  `Markdown` stub returning `null` after the T003 move): `Tests: 31 failed, 22 passed` —
  `Unable to find an element with testID: md-table`; the three kept markdown cases of TranscriptView failed too.
- **Green**: `inline.tsx`, `blocks.tsx` (depth cap 32, horizontal `ScrollView` for code and tables),
  `Markdown.tsx` (`React.memo`, `useMemo` over `lexSafely`); 20 of 21 passed, the SC-001 case waiting on
  `md-link` (T022). TranscriptView: all passed, the three kept markdown cases unchanged (FR-015).
- **Refactor**: the RNTL 14 host tree replaced `UNSAFE_queryAllByType` in the test helpers; inline
  nodes flattened so a `text` token's spans join their parent `Text`; logical `borderStart*`/`paddingStart` (lint FR-016).
- **Deferred**: T010's "pressing copy in one shows feedback only in that one" needs the copy action of
  M2; T027 covers it ("each block keeps its own feedback state").

## Safety, links and images (T017-T023)

- **Tests**: `apps/client/tests/markdown/safety.test.tsx`, `apps/client/e2e/markdown.spec.ts`.
- **Red** (`pnpm --filter @micold/client test -- tests/markdown/safety.test.tsx`, links rendered as their
  label only): `Tests: 4 failed, 15 passed` — `Unable to find an element with testID: md-link`;
  `Expected substring: "Image"`. The 12-input hostile corpus and the user-entry path passed already (T021 confirmed).
- **Green**: `linkText` (no `href`, `onPress` → `openExternalLink`), images as alt text plus an
  http(s) source link, i18n `markdown.image`/`markdown.imageLink`; `tests/markdown tests/transcript tests/platform
  tests/components/noColourLiterals.test.ts tests/i18n`: 446 passed.
- **E2E**: the browsers cannot start on this host (`libglib-2.0.so.0: cannot open shared object file`,
  Playwright "Host system is missing dependencies"); `markdown.spec.ts` runs in CI's client-e2e job.

## Bundle growth (T025)

`pnpm --filter @micold/client web:export:mock` on this branch and with `apps/client/src` of `origin/main`
(same `node_modules`), every JS bundle gzipped with `gzip -9`: 738,739 B against 718,618 B, so
**+20,121 B (19.6 KB) gzip** for M1 (`marked` plus the renderer). Budget: 75 KB for the whole feature.
