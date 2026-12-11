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
