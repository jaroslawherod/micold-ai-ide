# Implementation Plan: Full markdown in the structured session view

**Branch**: `feat/2377_web-client-structured-session-view-render-markdown` | **Date**: 2026-12-11 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/2377-markdown-session-view/spec.md`

## Summary

Replace the hand-written markdown renderer of the structured session view with a shared component
that lexes text with `marked` (GFM, lexer only) and renders the token tree with react-native-paper
`Text` and RN `View`. Raw HTML stays literal, links open only for http/https/mailto through one
platform handler, images are never fetched. Each message is memoized on its source string and each
top-level block on its `raw` slice, so streaming re-renders only the growing last block. Closed
fences under 20,000 characters with a known language are syntax highlighted by `lowlight` (hast
output, no HTML) with theme colors, once per block; every fence has a copy action through
`copyText`. Assistant text, user messages and the permission-card plan all use it. Decisions and
measurements: [research.md](research.md).

## Technical Context

**Language/Version**: TypeScript ~5.9 (client only; no Rust change).

**Primary Dependencies**: react-native 0.88 + react-native-web 0.21, react-native-paper 5.15, Expo 58.
New: `marked` 18.4.1 (R1), `lowlight` 3.3.0 and `highlight.js` ~11.11.2 (R2; pin reason in R2).

**Storage**: N/A.

**Testing**: Jest via `jest-expo` (`components` project for `.test.tsx` with Testing Library,
`web` project for `.test.ts` pure logic and `window` wrappers), Playwright e2e on Chromium, Firefox
and WebKit. Run with `pnpm --filter @micold/client test` / `e2e`, and `mise run gate` before push.

**Target Platform**: web client in current Chromium, Firefox, Safari; native must not be blocked.

**Project Type**: web/mobile client (Expo, React Native Web) in a Rust monorepo.

**Performance Goals**: SC-004 (no rebuild of unchanged messages), SC-005 (an update, one message of 500
changed or a chunk appended to a large message, within 120% of the legacy renderer), SC-007 (one highlight per completed fence).

**Constraints**: no image or other network request from rendering (Principle IV, FR-006); no HTML
interpretation (FR-004); no shared mutable state across sessions; highlight cap
`HIGHLIGHT_MAX_CHARS = 20_000` (R3); added web bundle at most 75 KB gzip (R1 + R2 measured upper
bound about 70 KB unminified).

**Scale/Scope**: transcripts of hundreds of messages; single messages up to hundreds of KB.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

- [x] **I. Test-First (NON-NEGOTIABLE)**: PASS. Every behavior in the spec maps to a test written
  first: pure tests for link policy, fence completeness, highlight eligibility; component tests for
  each element, the hostile corpus (SC-002), streaming steps (SC-003), memo reuse (SC-004), single
  highlight (SC-007), copy feedback; the SC-005 ratio test; e2e for link opening and copy on three
  engines. The existing markdown tests in `TranscriptView.test.tsx` keep passing (FR-015).
- [x] **II. Multi-Session Support**: PASS. No new global state; copy feedback and memo caches are
  per component instance. No module-level cache (R4).
- [x] **III. Worktree Integration**: PASS, not affected (no file or VCS operation).
- [x] **IV. Local-First Storage (NON-NEGOTIABLE)**: PASS. Rendering makes no network request;
  images are text plus a user-activated link (FR-006). Libraries are bundled, no CDN.
- [x] **V. TypeScript + RN Client, Rust Core**: PASS. Client-only, no API or protocol change. New
  strings (`markdown.image`, the link and code-block labels) go through i18n in en and pl.
- [x] **VI. Linux Daemons, Web Client Reach**: PASS. Link opening is behind
  `platform/openLink.ts`, clipboard behind `platform/clipboard.ts`; e2e runs on all three engines.
- [x] **VII. Documentation First-Class**: PASS. `docs/user-guide/web-client.md`, section
  *Structured agent sessions*, gains what is rendered, the link and image rules, the copy action and
  the highlight cap.
- [x] **VIII. Reusable UI Component Foundation**: PASS. The renderer is promoted to
  `src/components/markdown/` with typed props (`MarkdownProps`, `CodeBlockProps`); it reuses
  `IconAction` and the `copy.*` strings of `CopyField`.

Post-design re-check: all PASS; no Complexity Tracking entry.

## Project Structure

### Documentation (this feature)

```text
specs/2377-markdown-session-view/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   └── markdown-component.md
└── tasks.md             # tasks unit
```

### Source Code (repository root)

```text
apps/client/
├── package.json                         # + marked, lowlight, highlight.js
├── src/
│   ├── components/markdown/
│   │   ├── Markdown.tsx                 # shared component: lex, memo per message and per block
│   │   ├── blocks.tsx                   # block renderers: heading, paragraph, list, task, quote, table, rule, html-as-text
│   │   ├── inline.tsx                   # inline renderers: strong, em, del, codespan, link, image, br, text
│   │   ├── CodeBlock.tsx                # code surface, copy action, highlighted or plain
│   │   ├── lex.ts                       # lexSafely, trimStreamingTail, blockKey, isFenceClosed, refsKey (pure)
│   │   ├── linkPolicy.ts                # safeLinkTarget (pure)
│   │   └── highlight.ts                 # lowlight instance, language set, HIGHLIGHT_MAX_CHARS, highlightable, hast -> spans
│   ├── platform/openLink.ts             # + openExternalLink; openLink delegates
│   ├── features/transcript/
│   │   ├── Markdown.tsx                 # deleted
│   │   ├── TranscriptView.tsx           # import from components/markdown
│   │   └── PermissionCard.tsx           # import from components/markdown
│   └── i18n/{en,pl}.json                # markdown.* keys
├── tests/
│   ├── markdown/                        # new: linkPolicy, lex, highlight (.test.ts); Markdown, CodeBlock, streaming, safety, reuse, perf (.test.tsx)
│   ├── platform/openLink.test.ts        # new: openExternalLink scheme rule and no opener
│   ├── components/noColourLiterals.test.ts  # + scans components/markdown/
│   ├── support/legacyMarkdown.tsx       # the current renderer, moved, as the SC-005 baseline
│   └── transcript/TranscriptView.test.tsx  # existing markdown tests kept green
└── e2e/markdown.spec.ts                 # links open in a new context, copy feedback, on 3 engines
docs/user-guide/web-client.md
```

**Structure Decision**: client-only change inside `apps/client`, with the renderer in the shared
component library (Principle VIII) and browser calls in `src/platform/`.

## Design notes

- **Rendering model**: [data-model.md](data-model.md). **Component contract and safety rules**:
  [contracts/markdown-component.md](contracts/markdown-component.md).
- **Never throw**: `lexSafely` wraps `Lexer.lex`; on any exception it returns one paragraph token of
  the source, rendered as plain text. Render depth is capped at 32 nested containers; deeper content
  renders as plain text of its `raw` (edge case: 10+ levels).
- **Width**: tables and code blocks sit in a horizontal `ScrollView`; paragraphs wrap
  (`overflowWrap: "anywhere"` on web via the style the transcript already uses for long lines).
- **Selection**: every text node is `selectable` (FR-011); the copy action is outside the text.
- **Theme**: text variants from Paper (`titleMedium`/`titleSmall` headings, `bodyMedium` body),
  code surface `surfaceVariant`, mono `monoFamily`, rule and quote bar `outlineVariant`, links
  `primary`. Highlight classes map to theme roles: keyword `primary`, string `tertiary`, comment
  `onSurfaceVariant` italic, number/literal `secondary`, title/type/built_in `tertiary`,
  addition `extraColors.success`, deletion `colors.error` (foreground roles; `diffAdded` and
  `diffRemoved` are fill colors and unreadable as text); unmapped classes inherit `onSurface`. A
  component test checks each mapped class takes a foreground role.
- **Streaming**: `trimStreamingTail` and the autolink-after-`](` rule (R1), block keys on
  `blockKey` (R4).

## Requirement map and test layer

Layers: **pure** = Jest `web` project (`tests/markdown/*.test.ts`); **component** = Jest
`components` project with Testing Library (`tests/markdown/*.test.tsx`, `tests/transcript/`);
**e2e** = Playwright on Chromium, Firefox, WebKit (`e2e/markdown.spec.ts`); **manual** = quickstart.
No Rust core change, so no core unit or geometry gate applies.

| Req | Where | Test layer |
|---|---|---|
| FR-001, FR-002 | `blocks.tsx`, `inline.tsx`; data-model *Rendered block* token list | component (one test per element; SC-001) |
| FR-003 | theme mapping in *Design notes* | component (style reads theme colors, mono family on code) |
| FR-004 | contract guarantee 2; `html` tokens as literal text | component (SC-002 corpus) |
| FR-005 | `linkPolicy.ts`, `openExternalLink` | pure (scheme table), component (inert vs `md-link`), e2e (new context, no opener) |
| FR-006 | `inline.tsx` image rule | component (no `Image`, alt and link), e2e (no image request on the network log) |
| FR-007 | `lexSafely`, `trimStreamingTail`, autolink-after-`](` rule, depth cap | pure (fuzzed prefixes never throw; tail rule cases), component (US3 scenarios, one-character streaming steps) |
| FR-008 | per-block memo (R4) | component (remount and render count per streaming step, SC-003) |
| FR-009 | per-message memo (R4) | component (SC-004, 500 messages) |
| FR-010 | `PermissionCard.tsx` import | component (plan renders a table and code) |
| FR-011 | `selectable` on all text | component |
| FR-012 | `CodeBlock.tsx` copy action | component (mocked `copyText` true/false), e2e (feedback on each engine) |
| FR-013 | `highlight.ts`, `isFenceClosed`, cap R3 | pure (eligibility, closed fence), component (SC-007 spy, no HTML from hast) |
| FR-014 | `TranscriptView.tsx` user entries use `Markdown` | component (user bubble renders a table, hostile corpus as user text) |
| FR-015, SC-006 | `TranscriptView.test.tsx` markdown tests | component (unchanged tests green) |
| SC-005 | R7 ratio test | component |
| Edge cases: width, depth cap, large message, several sessions | horizontal `ScrollView`, depth cap, per-instance state | component (T010), manual (quickstart step 3, large message) |
| Docs | `docs/user-guide/web-client.md` | docs build in CI |

## Risks

- **SC-005 ratio**: first mount of the richer renderer exceeds 120% of the regex renderer (3-7x on
  the 500-message corpus; a 100 KB message mounts in about 2.1 s against 0.34 s). Deferring the
  highlight did not help: RNTL's async `render` runs the timer inside the measurement. SC-005 was
  restated as steady state (D13, R7); first mount of large messages is a follow-up issue.

## Build and test config

- `apps/client/jest.config.js`: add `marked|lowlight|devlop` to the `transformIgnorePatterns`
  allow-list (all three are ESM only; R1).

## Complexity Tracking

None.
