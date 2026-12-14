---

description: "Task list for full markdown in the structured session view (#2377)"
---

# Tasks: Full markdown in the structured session view

**Input**: Design documents from `/specs/2377-markdown-session-view/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/markdown-component.md, quickstart.md

**Tests**: Per Constitution Principle I (Test-First Development, NON-NEGOTIABLE), test tasks are MANDATORY. Every test task is written and seen failing before the implementation task that makes it pass.

**Documentation**: Per Constitution Principle VII, each milestone updates `docs/user-guide/web-client.md`, section *Structured agent sessions*, in the same change.

**Platform**: Per Constitution Principle VI, link opening stays behind `apps/client/src/platform/openLink.ts` and copying behind `apps/client/src/platform/clipboard.ts`; e2e runs on Chromium, Firefox and WebKit.

**Organization**: Tasks are grouped by user story. Code blocks (FR-012, FR-013) extend US1 scenario 4 and get their own phase.

**Red evidence for characterization tests**: T017, T021, T041 and some cases of T010 guard behavior an earlier task already produces (inert HTML, the per-message memo), so they may pass on first run. For each, show Red by mutation instead: temporarily break the guard (render `html` tokens through a stub that returns an element, drop `React.memo` from `Markdown`, drop the `safeLinkTarget` check), see the test fail, restore, and record the mutation in the commit message.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: Which user story this task belongs to (US1 to US4)
- All paths are relative to the repository root. Client paths are under `apps/client/`.

Test layers (plan.md, *Requirement map*): **pure** = Jest `web` project, `apps/client/tests/markdown/*.test.ts`; **component** = Jest `components` project with Testing Library, `apps/client/tests/markdown/*.test.tsx` and `apps/client/tests/transcript/`; **e2e** = Playwright, `apps/client/e2e/markdown.spec.ts`. Run one file with `pnpm --filter @micold/client test -- <path>`.

---

## Phase 1: Setup (Shared Infrastructure)

**Purpose**: dependencies and test config for the renderer.

- [X] T001 Add `marked` `18.4.1` to `dependencies` in `apps/client/package.json` (research R1) and run `pnpm install` at the repository root so `pnpm-lock.yaml` updates.
- [X] T002 Add `marked|lowlight|devlop` to the allow-list group of `transformIgnorePatterns` in `apps/client/jest.config.js` (all three ship ESM only; research R1). Prove it with T005 importing `marked` under Jest.
- [X] T003 Move the current renderer `apps/client/src/features/transcript/Markdown.tsx` to `apps/client/tests/support/legacyMarkdown.tsx` with `git mv` (kept as the SC-005 baseline, research R7) and rename its export `Markdown` to `LegacyMarkdown`; rewrite its imports to `../../src/platform/fonts` and `../../src/theme/tokens.generated`. This breaks the two imports in `TranscriptView.tsx` and `PermissionCard.tsx`, which T016 repoints: do T003 as the first step of T016 and commit them together (the only Setup task done late).

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: the pure helpers every story uses (contract, *Pure helpers*). No UI.

**⚠️ CRITICAL**: no user story work begins until this phase is complete.

- [X] T004 [P] Pure test `apps/client/tests/markdown/linkPolicy.test.ts` for `safeLinkTarget(href)`: returns the trimmed href for `http:`, `https:`, `mailto:` in any case (`HTTPS://x`, `  http://x  `); returns `null` for relative (`foo/bar`, `/x`), anchor (`#a`), `javascript:`, `JaVaScRiPt:`, `data:`, `vbscript:`, `file:`, empty string, and obfuscated schemes with an embedded tab, newline or NUL (`java\tscript:`, `java\nscript:`, `java\0script:`), and a leading control character.
- [X] T005 [P] Pure test `apps/client/tests/markdown/lex.test.ts` for `lexSafely` and `blockKey`: `lexSafely("")` and whitespace-only give no non-space token; a GFM table, task list and `~~x~~` lex to `table`, `list` with `task: true`, and `del`; when `Lexer.lex` throws (mock it with `jest.spyOn`), `lexSafely` returns exactly one `paragraph` token whose `raw` and `text` are the source; `blockKey` is `type` + `raw` with trailing newlines removed, so `"para\n"` and `"para\n\n"` give the same key and a `paragraph` and a `heading` with the same `raw` do not; `refsKey` is `""` with no reference definitions and the sorted `label=href` pairs otherwise.
- [X] T006 [P] Implement `safeLinkTarget` in `apps/client/src/components/markdown/linkPolicy.ts` (research R5: scheme compared case-insensitively after trimming; any control character or whitespace inside the scheme rejects) until T004 passes.
- [X] T007 [P] Implement `lexSafely(source)` (`Lexer.lex(source, { gfm: true })`, catch-all fallback to one paragraph token), `blockKey(token)` and `refsKey(links)` in `apps/client/src/components/markdown/lex.ts` until T005 passes.
- [X] T008 Extend the existing pure test `apps/client/tests/platform/openLink.test.ts` (Jest `web` project, mock `window.open`; keep its two `openLink` cases): `openExternalLink` calls `window.open(uri, "_blank", "noopener,noreferrer")` for `http:`, `https:` and `mailto:` URIs and does nothing for `javascript:`, `data:` and a relative URI; `openLink(event, uri)` still opens only `http`/`https` (a `mailto:` URI does nothing through it) and delegates to `openExternalLink`.
- [X] T009 Implement `openExternalLink(uri: string): void` in `apps/client/src/platform/openLink.ts` (re-checks the scheme with `safeLinkTarget`, then `window.open(uri, "_blank", "noopener,noreferrer")`) and make `openLink` keep its http/https-only check and delegate, until T008 passes.

**Checkpoint**: helpers ready; `pnpm --filter @micold/client test -- tests/markdown tests/platform` green.

---

## Phase 3: User Story 1 - Read agent text with its full formatting (Priority: P1) 🎯 MVP

**Goal**: agent text, the user's own messages and the permission-card plan render CommonMark and GFM as formatted, themed, selectable text.

**Independent Test**: one message holding a table, a link, a blockquote, a task list and a nested list shows each as its element, with no raw markup characters left (SC-001).

### Tests for User Story 1 (MANDATORY — Constitution Principle I) ⚠️

> Write these first and see them fail.

- [X] T010 [P] [US1] Component test `apps/client/tests/markdown/Markdown.test.tsx`, one `it` per element (FR-001, FR-002, US1 scenarios 1 to 3): a GFM table has a header row and body rows under `md-table` with cell text in order; a blockquote is under `md-blockquote`; a task list shows a checked and an unchecked item with their state exposed (`accessibilityState.checked`); a two-level nested list gives `md-list-item` items with the inner list indented under its parent; `~~struck~~` has `textDecorationLine: "line-through"`; a horizontal rule renders a rule view; a hard line break (two trailing spaces and `\` forms) keeps the break; `3. a\n4. b` numbers from 3; headings level 1 to 6; emphasis, strong and inline code; an indented code block and a fenced block show under `md-code-block` in `monoFamily`. Plus SC-001: the combined message of the Independent Test leaves none of `|`, `> `, `- [ ]`, `[x]`, `](` visible in the rendered text. Plus: empty and whitespace-only source render nothing; a lone `*`, `1)` mid-sentence and `<` in prose show as written; a 12-level nested list and a 12-level nested quote render without throwing; a 34-level nested quote renders without throwing and its content past the 32-container depth cap shows as its plain `raw` text (plan, *Never throw*). Plus the edge cases: a wide table and a long code line sit inside a horizontal `ScrollView` (they do not widen the page); a 300 KB message of mixed blocks renders without throwing; two `Markdown` instances with different sources render their own text, and pressing copy in one shows feedback only in that one (no shared state).
- [X] T011 [US1] Component test in `apps/client/tests/markdown/Markdown.test.tsx` for theme and selection (FR-003, FR-011): body text color is `theme.colors.onSurface`, the code surface is `theme.colors.surfaceVariant`, code uses `monoFamily`, rules and the quote bar use `theme.colors.outlineVariant`; every rendered `Text` has `selectable` true. Add `components/markdown/Markdown.tsx`, `components/markdown/blocks.tsx` and `components/markdown/inline.tsx` to the `FILES` list of `apps/client/tests/components/noColourLiterals.test.ts` (paths relative to `src/`) so no colour literal enters the new files; T027 adds `components/markdown/CodeBlock.tsx`.
- [X] T012 [US1] Component test `apps/client/tests/transcript/TranscriptView.test.tsx`: add a case where a **user** entry holding a table and a fenced block renders `md-table` and `md-code-block` inside the user bubble (FR-014), and keep the three existing markdown cases (`renders markdown: headings, code blocks, list items, bold and inline code`, `numbers a list from its first number`, `numbers a nested list on its own`) unchanged and passing (FR-015).
- [X] T013 [US1] Component test for the permission card plan (FR-010, US1 scenario 5) in `apps/client/tests/transcript/TranscriptView.test.tsx`, beside `answers a plan and a question prompt` (same file as T012: write them in sequence): a plan holding a table and a fenced block renders `md-table` and `md-code-block`.

### Implementation for User Story 1

- [X] T014 [P] [US1] Implement the inline renderers in `apps/client/src/components/markdown/inline.tsx` for `strong`, `em`, `del`, `codespan`, `br`, `text`, `escape`, `html` (its `raw` as literal text) and any unknown inline type (its `raw` as plain text), nested `Text` with `selectable`, colors from `useTheme()`. Links and images are added in T022 and T023; in this task a `link` renders its label as plain text and an `image` its alt text, never an `Image`.
- [X] T015 [US1] Implement the block renderers in `apps/client/src/components/markdown/blocks.tsx` for `heading` (`titleMedium` for levels 1 to 2, `titleSmall` for 3 to 6), `paragraph`, `text`, `space` and `def` (nothing), `code` (mono text on a `surfaceVariant` surface, testID `md-code-block`, in a horizontal `ScrollView`), `blockquote` (testID `md-blockquote`, `outlineVariant` bar), `list` / `list_item` (testID `md-list-item`, `ordered` + `start` numbering, `task` + `checked` as a checkbox glyph with `accessibilityState.checked`, nesting by indent), `table` (testID `md-table`, header row, `align`, inside a horizontal `ScrollView`), `hr` (`outlineVariant` rule), `html` (literal `raw`), unknown types (plain `raw`); cap render depth at 32 nested containers, deeper content as plain `raw` text.
- [X] T016 [US1] Implement `Markdown` in `apps/client/src/components/markdown/Markdown.tsx` per the contract: `React.memo`, props `MarkdownProps { source: string; testID?: string }`, `useMemo([source])` over `lexSafely`, `space` tokens filtered, each top-level block rendered through `blocks.tsx`; export it from `apps/client/src/components/markdown/index.ts`. Switch `apps/client/src/features/transcript/TranscriptView.tsx` and `apps/client/src/features/transcript/PermissionCard.tsx` to import it, in the same commit as T003, until T010 to T013 pass.

**Checkpoint**: US1 works on its own; links and images are inert text until Phase 4.

---

## Phase 4: User Story 2 - Agent text can never run or navigate unsafely (Priority: P1)

**Goal**: raw HTML stays literal, only http/https/mailto links open and only through `openExternalLink`, images are never fetched.

**Independent Test**: `<script>alert(1)</script>`, `<img onerror=...>` and `[x](javascript:alert(1))` render inert (SC-002).

### Tests for User Story 2 (MANDATORY — Constitution Principle I) ⚠️

- [X] T017 [P] [US2] Component test `apps/client/tests/markdown/safety.test.tsx`, the SC-002 hostile corpus of at least 10 inputs: `<script>alert(1)</script>`, `<img src=x onerror=alert(1)>`, `<iframe src="https://e.x">`, `<a href="javascript:alert(1)">x</a>`, `[x](javascript:alert(1))`, `[x](JaVaScRiPt:alert(1))`, `[x](data:text/html,<script>alert(1)</script>)`, `[x](vbscript:msgbox(1))`, `[x](java&#9;script:alert(1))`, `![a](javascript:alert(1))`, `![a](data:image/png;base64,AAA)`, `<style>*{display:none}</style>`. For each, rendered as assistant text: zero `md-link`, no `Image` element (`UNSAFE_queryAllByType(Image)` empty), the HTML appears as literal text, and no element has an `href` prop. Also run the corpus through the user-entry path of `TranscriptView` (FR-014).
- [X] T018 [US2] Component test in `apps/client/tests/markdown/safety.test.tsx` for safe links and images (FR-005, FR-006, US2 scenarios 2 to 4): `[x](https://e.x)` renders one `md-link` with `accessibilityRole="link"`, color `theme.colors.primary` (FR-003) and no `href`; pressing it calls a mocked `openExternalLink` once with `https://e.x`; `[m](mailto:a@b.c)` is a link; `[r](./rel)` and `[a](#top)` are plain text with no handler; `![alt](https://e.x/i.png)` shows `alt` and one link to the source with accessible name from `markdown.imageLink`; `![](https://e.x/i.png)` shows the `markdown.image` placeholder; `![alt](mailto:a@b.c)` and `![alt](javascript:x)` show `alt` with no link; a GFM bare autolink `https://e.x` is a link.
- [X] T019 [P] [US2] E2E test `apps/client/e2e/markdown.spec.ts` (mock API, send a prompt and read the echo, following `apps/client/e2e/composer.spec.ts`): clicking a safe `https` link opens a new page (`context.waitForEvent("page")`) whose `window.opener` is `null`; clicking a `javascript:` link opens no page and runs nothing (a `page.on("dialog")` handler fails the test); a message with `![a](https://e.x/i.png)` makes no request to `e.x` (`page.on("request")` log). Runs on Chromium, Firefox and WebKit.

### Implementation for User Story 2

- [X] T020 [P] [US2] Add i18n keys `markdown.image` (placeholder for an image with empty alt) and `markdown.imageLink` (accessible name of an image's source link, with `{alt}`) to `apps/client/src/i18n/en.json` and `apps/client/src/i18n/pl.json`.
- [X] T021 [US2] Confirm `html` block and inline tokens render their `raw` as literal text and that nothing in `apps/client/src/components/markdown/` sets `href`, uses `dangerouslySetInnerHTML` or imports `Image`, until T017 passes.
- [X] T022 [US2] Render `link` tokens in `apps/client/src/components/markdown/inline.tsx`: when `safeLinkTarget(href)` is non-null, a `Text` with testID `md-link`, `accessibilityRole="link"`, `theme.colors.primary`, `onPress` calling `openExternalLink`, and no `href`; else the label as plain text with no handler. Until T018's link cases pass.
- [X] T023 [US2] Render `image` tokens in `apps/client/src/components/markdown/inline.tsx` as text: alt text (or `t("markdown.image")` when empty) plus, only when `safeLinkTarget(src)` starts with `http:` or `https:`, a link to the source with accessible name `t("markdown.imageLink", { alt })`; never an `Image`. Until T018's image cases and T019 pass.
- [X] T024 [US1] [US2] Update `docs/user-guide/web-client.md`, section *Structured agent sessions*: assistant text, your own messages and the permission-card plan render markdown (tables, task lists, strikethrough, quotes, nested lists, code); raw HTML shows as text; only http, https and mailto links open, in a new tab; images are never loaded, shown as their alt text with a link.
- [X] T025 Measure the web bundle growth from `marked`: `pnpm --filter @micold/client web:export` on `origin/main` and on the branch, gzip the JS bundles, and record the difference for the PR body (budget: at most 75 KB gzip for the whole feature; plan, *Constraints*).

**Checkpoint**: US1 and US2 together: the renderer is swapped and safe.

---

## Phase 5: User Story 1 (code blocks) - copy and syntax highlighting (FR-012, FR-013)

**Goal**: every fenced code block has a copy action with feedback; closed fences in a known language under the cap are highlighted with theme colors.

**Independent Test**: a closed ` ```ts ` fence shows colored spans and a copy action that says *Copied.*; an unknown language, an open fence and a 20,001-character block show plain mono text.

### Tests (MANDATORY — Constitution Principle I) ⚠️

- [X] T026 [P] [US1] Pure test `apps/client/tests/markdown/highlight.test.ts`: `isFenceClosed(raw)` is true for ` ```ts\nx\n``` `, for a closer longer than the opener, for `~~~` closing `~~~`, and for indented code; false for an open fence, a closer shorter than the opener, a closer of the other character, and a "closer" with an info string. `highlightable(lang, text, closed)` is true only when `closed`, `lang` registered and `text.length <= HIGHLIGHT_MAX_CHARS`; `HIGHLIGHT_MAX_CHARS === 20_000`; a 20,000-character text is highlightable and a 20,001-character one is not; each of the 14 languages and every alias of research R2 (`sh`, `shell`, `zsh`, `ts`, `tsx`, `js`, `jsx`, `rs`, `py`, `yml`, `toml`, `patch`, `html`, `svg`, `md`) is registered; `cobol` and `undefined` are not. `highlight("ts", "const a = 1")` returns a hast root with at least one element whose `className` includes `hljs-keyword`.
- [X] T027 [P] [US1] Component test `apps/client/tests/markdown/CodeBlock.test.tsx`: with `copyText` mocked to resolve `true`, pressing `md-code-copy` (labelled `copy.action`) calls it once with the block's exact text (no fences, trailing whitespace of lines kept) and `md-code-feedback` shows `copy.copied`; mocked to `false`, it shows `copy.failed`; each block keeps its own feedback state (two blocks, press one). A closed `ts` fence renders nested `Text` spans whose colors map per plan *Design notes* (keyword `primary`, string `tertiary`, comment `onSurfaceVariant` italic, number and literal `secondary`, title, type and built_in `tertiary`, addition `extraColors.success`, deletion `colors.error`), each a foreground role; an unmapped class inherits `onSurface`. An open fence, an unknown language, no language and a 20,001-character block render one plain mono `Text` (no spans). The code block's accessible label is `markdown.codeLanguage` with `{lang}`. No element created from hast has an `href` or is an HTML element (FR-013, FR-004). Add `components/markdown/CodeBlock.tsx` to `FILES` in `apps/client/tests/components/noColourLiterals.test.ts`.
- [X] T028 [P] [US1] E2E test in `apps/client/e2e/markdown.spec.ts`: an echoed ` ```ts ` block shows its copy action; pressing it shows *Copied.* when the context grants `clipboard-write` (Chromium) and the failure text where the clipboard is refused; on each of the three engines some visible feedback appears.

### Implementation

- [X] T029 [US1] Add `lowlight` `3.3.0` and `highlight.js` `~11.11.2` to `dependencies` in `apps/client/package.json` (pin reason: research R2, *Version note*) and run `pnpm install`.
- [X] T030 [US1] Implement `apps/client/src/components/markdown/highlight.ts`: a `createLowlight()` instance with exactly the 14 grammars and aliases of research R2 imported one by one from `highlight.js/lib/languages/*` (not `common`), `HIGHLIGHT_MAX_CHARS = 20_000`, `highlightable`, `highlight`, and a hast-to-`Text` mapper taking theme colors; add `isFenceClosed(raw)` to `apps/client/src/components/markdown/lex.ts`. Until T026 passes.
- [X] T031 [P] [US1] Add i18n key `markdown.codeLanguage` (accessible label of a code block, with `{lang}`) to `apps/client/src/i18n/en.json` and `apps/client/src/i18n/pl.json`.
- [X] T032 [US1] Implement `CodeBlock` in `apps/client/src/components/markdown/CodeBlock.tsx` per the contract (`CodeBlockProps { text; lang?; closed }`): mono text on the `surfaceVariant` surface with testID `md-code-block`, highlighted spans inside `useMemo([lang, text, closed])` when `highlightable`, else plain; an `IconAction` (`content-copy`, label `copy.action`, testID `md-code-copy`) calling `copyText(text)` from `apps/client/src/platform/clipboard.ts` and showing `copy.copied` or `copy.failed` under testID `md-code-feedback`, state local to the component. Render `code` tokens in `apps/client/src/components/markdown/blocks.tsx` through it with `lang` = first word of `token.lang` lower-cased and `closed = isFenceClosed(token.raw)`. Until T027, T028 and T010 pass.
- [X] T033 [US1] Update `docs/user-guide/web-client.md`, section *Structured agent sessions*: code blocks have a copy button (and what happens when the browser refuses, as over plain http on a LAN address); closed blocks in the listed languages are colored; blocks over 20,000 characters and unknown languages stay plain.
- [X] T034 Measure the web bundle growth again as in T025 (now with `lowlight` and the 14 grammars) and record it for the PR body; it must stay within 75 KB gzip over `origin/main` before T001.

**Checkpoint**: code blocks complete; streaming steadiness and reuse come next.

---

## Phase 6: User Story 3 - Streaming text stays steady (Priority: P2)

**Goal**: partial text renders sensibly at every chunk; complete blocks never re-render or remount.

**Independent Test**: stream a message one character at a time through a fence, a table, a link and an emphasis span; no complete block re-creates, no fence characters flash (SC-003).

### Tests (MANDATORY — Constitution Principle I) ⚠️

- [X] T035 [P] [US3] Pure test in `apps/client/tests/markdown/lex.test.ts` for `trimStreamingTail` (research R1, *Streaming tail rule*): outside a fence, a last unterminated line of `` ` ``, ` `` `, `~`, `~~` (with up to 3 spaces of indent) is dropped; ` ``` ` and `x`` ` are kept; inside an open ` ```` ` fence, a last unterminated line of ` `` ` or ` ``` ` is dropped and ` ```` ` is kept; any line ending in `\n` is kept; every other source is returned unchanged. Plus a fuzz case: every prefix of a fixed mixed document (fence, table, link, emphasis, nested list, reference link) passes through `trimStreamingTail` and `lexSafely` without throwing, and for every pair of prefixes `a` ⊂ `b` each non-space top-level token of `a` except the last has the same `blockKey` at the same index in `b` (data-model, *Invariant*).
- [X] T036 [P] [US3] Component test `apps/client/tests/markdown/streaming.test.tsx`, re-rendering `Markdown` with growing prefixes of one document, one character at a time (SC-003): count renders and mounts per block (wrap the block component with a `jest.mock` spy or a render counter on a `testID` prop); at every step no block before the last re-renders or remounts; at no step does the rendered text contain a fence line (` ``` ` or `~~~`); US3 scenarios: an open fence shows as a growing `md-code-block` (scenario 1); complete table rows keep their cells while the last row arrives (scenario 2); `[text](http://ex` and `[text](www.ex` render zero `md-link` and show as written (scenario 4); `**x` shows `**x` literally (scenario 5); a header row without its delimiter row is a paragraph, then a `md-table` once the delimiter arrives (scenario 6); a reference definition arriving later turns an earlier `[x]` into a link (`refsKey`, research R4).

- [X] T046 [P] [US3] E2E test in `apps/client/e2e/markdown.spec.ts` through the mock API on the three engines: send a prompt that ends inside an unclosed fence (`` ```ts\nconst a = 1\n` ``) and one that ends in `[text](http://ex`; the echo shows a `md-code-block` holding `const a = 1` and no fence characters anywhere in the transcript, and `text` with zero `md-link`. This is the last-chunk state of a stream through the real path (the mock agent echoes whole messages, so it cannot stream).

### Implementation

- [X] T037 [US3] Implement `trimStreamingTail(source)` in `apps/client/src/components/markdown/lex.ts` and call it before `lexSafely` in `apps/client/src/components/markdown/Markdown.tsx`. Until T035 passes.
- [X] T038 [US3] Implement the autolink-after-`](` rule in `apps/client/src/components/markdown/inline.tsx` (research R1; US3 scenario 4): a `link` token whose `raw` starts with neither `[` nor `<` and that directly follows a text token ending in `](` renders as plain text.
- [X] T039 [US3] Make each top-level block a `React.memo` component in `apps/client/src/components/markdown/blocks.tsx`, keyed by its index among non-space tokens, with props `token` and `refsKey`, and a comparator equal when `blockKey(token)` and `refsKey` are unchanged (research R4); compute `refsKey` once per message in `Markdown.tsx`. Until T036 passes.
- [X] T040 [US3] Update `docs/user-guide/web-client.md`, section *Structured agent sessions*: while the agent writes, an open code block grows as code, and a link or emphasis shows as typed until it is complete.

**Checkpoint**: streaming steady.

---

## Phase 7: User Story 4 - Long transcripts stay fast (Priority: P2)

**Goal**: unchanged messages reuse their output; a 500-message transcript is no slower than the legacy renderer, highlighting included.

**Independent Test**: update one message of 500 and count rebuilds: zero for the other 499 (SC-004).

### Tests (MANDATORY — Constitution Principle I) ⚠️

- [X] T041 [P] [US4] Component test `apps/client/tests/markdown/reuse.test.tsx` (FR-009, SC-004, US4 scenarios 1 and 2): render 500 `Markdown` elements from an array of strings, then change one string and re-render the parent: the lexer (spy on `lexSafely`) runs once and the block renderers of the other 499 messages do not render; re-rendering the parent with an equal but newly built array of the same strings renders none. Plus SC-007: stream a message whose first block is a closed ` ```ts ` fence followed by growing text; `highlight` (spied) is called exactly once for that fence over all steps.
- [X] T042 [P] [US4] Component tests `apps/client/tests/markdown/perf.test.tsx` and `perfLarge.test.tsx` (SC-005 as restated by D13, research R7), sharing `apps/client/tests/support/updateCost.tsx`: mount a fixed 500-message corpus (paragraphs, nested lists, a table, inline styles, fenced `ts` and `rust` code under the cap), or one 100 KB message, with `Markdown` and with `LegacyMarkdown`, then time updates with `performance.now()` around `act(rerender)`: one discarded warm-up, 5 measured updates each (change message 250 of 500; append a word to the 100 KB message); assert median new <= 1.2 x median legacy, and an append to 100 KB under 1 s (edge case: a very large message). Highlighting is on. Each file runs in its own jest process. First-mount numbers go in the PR body as information. A failure that does not reproduce on two reruns is noise: record the three ratios in the PR body and keep the test.

### Implementation

- [X] T043 [US4] Make T041 and T042 pass with the memo design already in place (T016, T032, T039). The deferred-highlight fallback (plan, *Risks*) was tried and reverted (D13): RNTL's async `render` runs its timer inside the measurement, and it measured worse.

**Checkpoint**: all user stories complete.

---

## Phase 8: Polish & Cross-Cutting Concerns

**Purpose**: validation that changes no code; done by the close unit in the close PR.

- [x] T044 Run every row of `specs/2377-markdown-session-view/quickstart.md`, *Automated*, and the *Manual (mock API)* steps, and record the results in the close PR.
- [x] T045 Confirm the user guide section *Structured agent sessions* in `docs/user-guide/web-client.md` reads as one description after T024, T033 and T040.

---

## Dependencies & Execution Order

### Phase Dependencies

- **Setup (Phase 1)**: none. T003 is committed with T016.
- **Foundational (Phase 2)**: depends on T001, T002. Blocks every story.
- **US1 (Phase 3)**: depends on Phase 2.
- **US2 (Phase 4)**: depends on Phase 3 (it extends `inline.tsx`).
- **Code blocks (Phase 5)**: depends on Phase 3 (`blocks.tsx`).
- **US3 (Phase 6)**: depends on Phases 3 and 5 (`isFenceClosed`, `CodeBlock`).
- **US4 (Phase 7)**: depends on Phases 5 and 6 (memo design, highlighting in the corpus).
- **Polish (Phase 8)**: depends on all.

### Within Each Story

- Tests first, seen failing; then the implementation that turns them green.
- Pure helpers before components; components before the transcript wiring.
- The user-guide task is in the same milestone as the behavior it describes.

### Parallel Opportunities

- T004 and T005 together; T006 and T007 together.
- T010 and T011 (one file, in sequence) beside T012 then T013 (one file, in sequence).
- T017 then T018 (one file, in sequence), beside T019 and T020.
- T026, T027, T028, T031 together.
- T035, T036 and T046 together; T041 and T042 together.

## Parallel Example: User Story 2

```bash
Task: "Component test apps/client/tests/markdown/safety.test.tsx (hostile corpus)"
Task: "E2E test apps/client/e2e/markdown.spec.ts (link opening, no image request)"
Task: "i18n keys markdown.image, markdown.imageLink in en.json and pl.json"
```

---

## Implementation Strategy

### MVP First

1. Phase 1 and 2: dependency, Jest config, pure helpers.
2. Phases 3 and 4 together: the renderer swap is shipped only with its safety rules (US1 alone would put links and images on `main` without FR-005 and FR-006).
3. Validate: `pnpm --filter @micold/client test -- tests/markdown tests/transcript tests/platform` and the e2e spec.

### Incremental Delivery

1. M1: the safe renderer (US1 + US2).
2. M2: code block copy and highlighting.
3. M3: streaming steadiness and transcript reuse (US3 + US4).
4. Close: quickstart validation (Phase 8).

---

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Safe markdown renderer 🎯 MVP

- **Tasks**: T001–T025
- **Deliverable**: assistant text, the user's own messages and the permission-card plan render tables, task lists, strikethrough, quotes, nested lists, links and code as formatted, themed text, with raw HTML literal, only http/https/mailto links opening in a new tab with no opener, and no image ever fetched.
- **Satisfies**: US1 acceptance scenarios 1–5; US2 acceptance scenarios 1–4; FR-001, FR-002, FR-003, FR-004, FR-005, FR-006, FR-007 (never throws: `lexSafely`, depth cap), FR-010, FR-011, FR-014, FR-015; SC-001, SC-002, SC-006
- **Verify**: `pnpm --filter @micold/client test -- tests/markdown tests/transcript tests/platform tests/components/noColourLiterals.test.ts` and `pnpm --filter @micold/client e2e -- markdown.spec.ts`
- **Depends on**: —
- **Tier**: full

### M2 — Code block copy and highlighting

- **Tasks**: T026–T034
- **Deliverable**: every fenced code block has a copy button that reports *Copied.* or the failure text, and closed blocks in the 14 registered languages under 20,000 characters are colored with theme roles.
- **Satisfies**: US1 acceptance scenario 4; FR-012, FR-013 (except the streaming single-highlight check, SC-007, in M3)
- **Verify**: `pnpm --filter @micold/client test -- tests/markdown/highlight.test.ts tests/markdown/CodeBlock.test.tsx tests/markdown/Markdown.test.tsx` and `pnpm --filter @micold/client e2e -- markdown.spec.ts`
- **Depends on**: M1
- **Tier**: full

### M3 — Steady streaming and transcript reuse

- **Tasks**: T035–T043, T046
- **Deliverable**: while a message streams, complete blocks never re-render, an open fence never shows fence characters, partial links and emphasis show as written; updating one message of 500 rebuilds none of the others, and an update (one message of 500, or an append to a 100 KB message) costs at most 120% of the legacy renderer's time for the same update.
- **Satisfies**: US3 acceptance scenarios 1–6; US4 acceptance scenarios 1–2; FR-007 (streaming outcomes), FR-008, FR-009, FR-013 (memoized highlight); SC-003, SC-004, SC-005, SC-007
- **Verify**: `pnpm --filter @micold/client test -- tests/markdown/lex.test.ts tests/markdown/streaming.test.tsx tests/markdown/reuse.test.tsx tests/markdown/perf.test.tsx tests/markdown/perfLarge.test.tsx` (one jest process per file) and `pnpm --filter @micold/client e2e -- markdown.spec.ts`
- **Depends on**: M1, M2
- **Tier**: full

Phase 8 (T044, T045) changes no code: the close unit does it in the close PR.

---

## Notes

- [P] tasks = different files, no dependencies.
- Commit after each task or red-green pair; the test commit precedes its implementation commit (Principle I).
- M1 holds two stories and 25 tasks, over the split size: US1 cannot ship without US2 (links and images would reach `main` without their safety rules), and US2 has nothing to protect without US1's renderer.
- M3 holds US3 and US4 (10 tasks) instead of one milestone each: US4's SC-007 check (T041, one highlight per fence while streaming) needs the streaming path of T037 and T039, and US4 alone would be T041 to T043, a test-and-measure milestone with no code of its own unless the fallback triggers.

---

## Phase 9: TDD remediation

**Source**: `tdd/verification.md` (verdict FAIL, audited at `77c90c7d2`). The feature is not done until T047 and T048 are cleared; the rest are MED or LOW and are worth doing before the close PR.

- [x] T047 [US2] (finding 1, HIGH) Add cases to `apps/client/tests/markdown/linkPolicy.test.ts` for a control character after a valid scheme (`https://e.x/\u0001a`, `mailto:a@b.c\u0000`, `http://e.x/a\tb`) that return `null`. Prove it with a mutant: delete `CONTROL.test(target) ||` in `apps/client/src/components/markdown/linkPolicy.ts:12`, see the new case fail, restore. Command: `pnpm --filter @micold/client test -- tests/markdown/linkPolicy.test.ts tests/markdown/safety.test.tsx`.
- [x] T048 [US4] (finding 2, HIGH) Give `perf.test.tsx` and `perfLarge.test.tsx` a recorded red by mutation: disable the `Block` memo comparator in `apps/client/src/components/markdown/Markdown.tsx` (return `false`), run each file in its own jest process, record the ratios that now fail in `tdd/cycle-log.md`, restore. If the ratio does not fail, record that the test cannot catch it and replace the assertion (for example an absolute budget) with one that does.
- [x] T049 [P] (finding 3, MED) Record a red by mutation in `tdd/cycle-log.md` for the Review A fixes of M1 (`0112be3f2`: Enter on a link, decoded destinations, badge images, alt text) and M2 (`7ab4cdad4`: highlighter throw, stale copy outcome, `isFenceClosed` closers); one mutation per fix, restored.
- [x] T050 [P] [US4] (finding 4, MED) Resolve the `React.memo` on `Markdown` (`apps/client/src/components/markdown/Markdown.tsx:47`): either add a case to `tests/markdown/reuse.test.tsx` that fails without it (the component body does not re-run for equal props) or correct the red-evidence sentence at `tasks.md:20`, which names this mutation. Command: `pnpm --filter @micold/client test -- tests/markdown/reuse.test.tsx`.
- [x] T051 [P] [US3] (finding 5, MED) In `tests/markdown/streaming.test.tsx:29-39` and `tests/markdown/reuse.test.tsx:32-39`, assert block stability on what survives in the tree (the host node of block 0 is the same instance after the update) in addition to or instead of the `renderBlock` and `lexSafely` spies.
- [x] T052 [P] [US4] (finding 6, MED) Run `perf.test.tsx` and `perfLarge.test.tsx` three times each, record the ratios in `tdd/cycle-log.md` and the close PR body; if any run exceeds 1.2 without a code change, move the pair out of the merge gate and say so in `quickstart.md`.
- [x] T053 [P] (finding 7, MED) Move the 300 KB case out of `tests/markdown/Markdown.test.tsx` into its own file so the file passes at the 768 MB heap: `NODE_OPTIONS=--max-old-space-size=768 pnpm --filter @micold/client test -- tests/markdown/Markdown.test.tsx`.
- [x] T054 (second half declined, see ledger *Declined review findings*) [P] (findings 8, 9, LOW to MED) In `apps/client/e2e/markdown.spec.ts` replace `waitForTimeout(300)` (line 44) with a wait on a condition, and make the "some feedback on every engine" case (line 73) assert one outcome per engine instead of either.
- [ ] T055 (open until the close PR's `web client e2e` is green; the orchestrator's merge gate checks it) (finding 10, MED) Attach the passing CI client-e2e run for `apps/client/e2e/markdown.spec.ts` on Chromium, Firefox and WebKit to the close PR (T044), since no browser starts on the authoring host.
- [ ] T056 (not done in this flow: `.specify/memory/tdd-profile.md` is shared; ledger *Follow-ups not done*) [P] (finding 12) Add a `typescript` stack to `.specify/memory/tdd-profile.md` (single, suite, exemplar, helpers `apps/client/tests/support/*`) and a `tdd/test-list.md` for this feature, then re-run `/speckit-tdd-verify specs/2377-markdown-session-view`.
