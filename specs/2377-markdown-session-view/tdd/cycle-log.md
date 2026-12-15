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

## Code block copy and highlighting (T026-T034)

- **Tests**: `apps/client/tests/markdown/highlight.test.ts` (T026), `apps/client/tests/markdown/CodeBlock.test.tsx`
  (T027), `apps/client/e2e/markdown.spec.ts` copy cases (T028), T010's deferred per-instance copy case in
  `apps/client/tests/markdown/Markdown.test.tsx`, `CodeBlock.tsx` in `noColourLiterals.test.ts`.
- **Red** (`pnpm --filter @micold/client test -- tests/markdown/highlight.test.ts tests/markdown/CodeBlock.test.tsx
  tests/markdown/Markdown.test.tsx tests/components/noColourLiterals.test.ts`, stubs: `HIGHLIGHT_MAX_CHARS = 0`,
  `highlightable` false, `isFenceClosed` false, `CodeBlock` returning `null`): `Tests: 46 failed, 45 passed` —
  `Expected: 20000 Received: 0`; `Expected value: "hljs-keyword" Received array: []`;
  `Unable to find an element with testID: md-code-copy`; `Unable to find an element with accessibility label: Code block, rust`.
- **Green**: `highlight.ts` (lowlight with 14 grammars and the R2 aliases, `classStyle` theme mapping),
  `isFenceClosed` in `lex.ts`, `CodeBlock.tsx`, `blocks.tsx` renders `code` through it; `tests/markdown`: 132 passed.
  Two fixes on the way: highlighted spans are React Native `Text` (Paper's `Text` reset the inherited mono
  font and color, so an unmapped class did not inherit), and the "every Text selectable" case skips the copy
  button's icon glyph (plan, *Selection*: the copy action is outside the text).
- **Refactor**: none needed. `tsc --noEmit` and eslint clean.
- **E2E**: browsers cannot start on this host (as in M1); the T028 cases run in CI's client-e2e job.

## Bundle growth (T034)

`pnpm --filter @micold/client web:export:mock` on this branch and with `apps/client/src` of `origin/main`
(M1 merged, same `node_modules`), JS gzipped with `gzip -9`: 764,172 B against 738,265 B, so **+25,907 B
(25.3 KB)** for M2. Feature total with M1's +20,121 B: **46,028 B (44.9 KB)**, within the 75 KB budget.
First try was +327 KB: `lowlight`'s only export re-exports all of highlight.js's grammars and Metro does
not drop unused exports; `apps/client/metro.config.js` resolves `lowlight` to `lowlight/lib/index.js` (D12).

## Review A fixes (M2)

- Highlighter errors: `CodeBlock` catches a `highlight` throw and shows plain text (test: `highlight` mocked to throw).
- Copy outcome shared with `CopyField` as `useCopyOutcome` (`apps/client/src/components/useCopyOutcome.ts`); it clears
  when the text changes and on each press (test: feedback gone after the block's text grows).
- `isFenceClosed` reads closers as marked does (`[~`]*` after the fence, a trailing tab is not a closer; two cases added).
- `tests/markdown tests/components tests/settings tests/i18n`: 595 passed; `tsc --noEmit`, eslint clean.

## Streaming and transcript reuse (T035-T043, T046)

- **Red** (each run alone, `jest -w 1`, 768 MB heap): `lex.test.ts` `trimStreamingTail is not a function`;
  `streaming.test.tsx` one `md-link` for `[text](http://ex` (expected 0); `reuse.test.tsx` `renderBlock`
  calls `[]` against the changed message's raw, and SC-007 counted 39 highlight calls (a new theme on each
  rerender re-rendered every block; `tests/support/renderWithApi.tsx` now builds it once); `CodeBlock.test.tsx`
  a stale **Copied.** after the text changed during a press (carry-in from review A M2).
- **Green**: `trimStreamingTail` in `lex.ts`, called before `lexSafely` in `Markdown.tsx`; the autolink rule
  after `](` in `inline.tsx`; a memo `Block` keyed by `blockKey` and `refsKey` in `Markdown.tsx`; a per-press
  token in `useCopyOutcome`. `lex`, `streaming`, `reuse`: 39 passed.
- **SC-005**: the first `perf.test.tsx` timed fresh mounts and failed reproducibly (500 messages 3.85x;
  3.08x at best with fake timers and the copy action mocked; deferred highlight 6.60x; a 100 KB message
  2138 ms against 343 ms; 300 KB out of the 768 MB heap). The user restated SC-005 as steady state (D13).
  The deferral in `CodeBlock.tsx` was reverted; `CodeBlock`, `Markdown`, `safety`, `reuse`, `streaming`,
  `lex` re-run after it: 100 passed.
- **Green (T042, steady state)**: `perf.test.tsx` (update 1 of 500) and `perfLarge.test.tsx` (append to
  100 KB), sharing `tests/support/updateCost.tsx`: written after the code they measure, so they passed on
  their first run (characterization, not test-first): see the PR body for the ratios.
- **E2E** (T046): browsers cannot start on this host; the two cases run in CI's client-e2e job.
- **Review A M3 F1** (a final text lost a last line of 1 or 2 fence characters): **red** `streaming.test.tsx`
  "shows a last line of 1 or 2 fence characters in a final text": Expected "~", Received "". **Green**: a
  `final` prop on `Markdown` skips `trimStreamingTail`; `TranscriptView` passes it for user and system
  messages, `PermissionCard` for a plan. `tests/markdown` 170 passed, `tests/transcript` 188 passed.

## Test-strength remediation (T047-T054, from `tdd/verification.md`)

All mutations below were made in `apps/client/src`, run alone, and restored (`git diff --stat apps/client/src` empty).

- **T047 (finding 1)**: `linkPolicy.test.ts` rejects `https://e.x/\u0001a`, `mailto:a@b.c\u0000`, `http://e.x/a\tb`,
  `http://e.x/a\nb`, `https://e.x/a\u007fb`. **Red by mutation**: `CONTROL.test(target) ||` deleted from
  `linkPolicy.ts`: 5 failed, 24 passed. Restored: `linkPolicy` + `safety` 52 passed.
- **T048 (finding 2)**: `Block` memo comparator replaced by `() => false`, each file in its own process.
  `perfLarge.test.tsx`: **red** (ratio 2.61 against 1.2). `perf.test.tsx` **could not catch it**: 500 one-block
  messages, and the `Markdown` memo already spares the 499 others (ratio 0.16, 0.35 with a 40-block message,
  1.04 with a 400-block one, all inside 1.2). A tighter bound (ratio <= 0.5 on a 400-block message) was tried
  and dropped: green at 0.20 alone, it measured 0.63 on a loaded host, so it would flake in CI. `perf.test.tsx`
  is unchanged; the comparator is guarded by counts instead. **Red by mutation**: with `() => false`,
  `streaming.test.tsx` "never re-renders a complete block" fails (1 failed, 15 passed with `reuse.test.tsx`).
  Steady state only (D13); first mount stays out of scope (#2557).
- **T049 (finding 3)**: the Review A fixes of M1 (`0112be3f2`) and M2 (`7ab4cdad4`) were tested **after the
  code**, not test-first, so their evidence is **red by mutation (after the code)**, one mutation per fix:
  | Fix | Mutation | Failing test |
  |---|---|---|
  | Enter on a link | `inline.tsx` handler returns for every key | `safety` "opens a focused link on Enter" |
  | Decoded destinations | `safeLinkTarget(link.href)` without `decodeEntities` | `safety` "decodes character references in a destination..." |
  | Badge image in a link | `{ ...ctx, inLink: true }` -> `ctx` | `safety` "shows an image inside a link as alt text..." |
  | Alt text | `decodeEntities(image.text)` for `plainText(image.tokens)` | `safety` "takes an image's alt from its parsed text..." |
  | Highlighter throw | `catch (e) { throw e; }` in `CodeBlock.tsx` | `CodeBlock` "shows plain text when the highlighter throws" |
  | Stale copy outcome | `useCopyOutcome` effect that clears on a changed value removed | `CodeBlock` "clears the feedback when the block's text changes" and "drops a copy still pending..." |
  | `isFenceClosed` closers | closer regex without `[~`]*` | `highlight` "is true for a closer followed by fence characters, as marked reads it" |
- **T050 (finding 4)**: new case in `reuse.test.tsx`, "does not run the component body again for equal props":
  counts the `useMemo([source, final])` calls of `Markdown` (react's `useMemo` wrapped by `jest.mock`, since a spy
  on the module does not reach named imports) during an equal-text re-render. **Red by mutation**: `React.memo`
  dropped from `Markdown`: 20 calls instead of 0. Restored: `reuse` 4 passed. The sentence at `tasks.md:20` stays true.
- **T051 (finding 5)**: `streaming.test.tsx` (SC-003) asserts block 0's host node (`getByText("Plan")`) is the same
  instance at every step after block 0 completes; `reuse.test.tsx` asserts a neighbor's host node is the same
  instance after the update and after an equal-text re-render. The spies stay: they count renders, which a
  surviving host node does not show. **Red by mutation**: `<Block key={Math.random()}>` fails the streaming case
  on the node check ("block 0 at length 10", ...); that plus `Markdown` unmemoized fails `reuse` on both checks.
- **T052 (finding 6)**: three runs each, separate processes: `perf` ratio 0.16, 0.16, 0.16 (the unchanged M3 file); `perfLarge` 0.26,
  0.26, 0.26. None above 1.2: the pair stays in the gate; no `quickstart.md` change.
- **T053 (finding 7)**: the 300 KB case moved to `tests/markdown/largeMessage.test.tsx` with `jest.setTimeout(30_000)`;
  `Markdown.test.tsx` (22 passed) runs at `NODE_OPTIONS=--max-old-space-size=768` with the default timeout.
- **T054 (findings 8, 9)**: `e2e/markdown.spec.ts`: `waitForTimeout(300)` replaced by `settle(page)` (two animation
  frames after the input, so the click's handlers and any request they start have run); the "some feedback on
  every engine" case keeps accepting either outcome: which one an engine gives with no grant and no stub depends
  on its clipboard policy, which no run has shown (close review F1); the two cases above it pin each outcome
  where the engine allows it. Not run here (no browser on this host); CI's client-e2e on the close PR runs it.
