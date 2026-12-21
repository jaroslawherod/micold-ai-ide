# Research: Full markdown in the structured session view (#2377)

Sizes below were measured on 2026-12-11 from the published npm tarballs (gzip -9 of the shipped,
unminified files, so an upper bound; Metro minifies the web export). Versions and publish dates are
from `npm view`.

## R1. Markdown library

**Decision**: `marked` 18.4.1, used only as a **lexer** (`Lexer.lex(source, { gfm: true })`). Its
token tree is rendered by our own React Native components (react-native-paper `Text`, RN `View`).
The marked HTML parser/renderer is never called.

**Rationale**:

- Maintained: release 18.4.1 published 2026-12-08, MIT.
- GFM built in: tables, task lists (`task`/`checked` on list items), strikethrough (`del`), bare-URL
  autolinks, with no plugins. CommonMark block and inline set (FR-001, FR-002).
- RN Web support is not a question for a lexer: it is pure JS with no DOM use. Rendering is ours,
  so it runs on react-native-web and on native alike (spec assumption: native not blocked).
- Bundle: `lib/marked.esm.js` is 17.7 KB gzip unminified, including the HTML renderer that tree
  shaking can drop; no dependencies.
- Safety by construction (FR-004): raw HTML becomes `html` tokens whose `raw` we render as literal
  text. Nothing produces an HTML string, so there is no `dangerouslySetInnerHTML` path to guard.
- Streaming (FR-007, FR-008): every block token carries its exact `raw` source slice. Rendering the
  whole current text on each chunk gives the same tokens, with the same `raw`, for every block
  before the last one, so per-block memoization on `raw` keeps complete blocks from re-rendering.
  CommonMark semantics then give US3 outcomes directly:
  - unclosed fence: the fence runs to the end of the document as a `code` token whose `text`
    excludes the opening fence line (AS3.1). A chunk can also end inside a fence line itself; the
    tail rule below covers that (SC-003);
  - table header without delimiter row: a paragraph until the delimiter arrives (AS3.6);
  - a partial last table row is one more row of the table; rows above keep their cells (AS3.2);
  - `**x` with no closer is plain text, shown as written (AS3.5).
  - `[text](http://ex` with no `)` is not a link, but GFM's bare-URL autolink would turn the
    `http://ex` part into a live link to a truncated URL. **Rule (AS3.4)**: in the inline
    renderer, an autolink (a `link` token whose `raw` does not start with `[` or `<`: the bare
    `http://`, `https://` and `www.` forms) that directly follows a text token ending in `](`
    renders as plain text. The whole run then shows as written, literally, with no link; the label
    `text` is plain. Tested with the `[text](http://ex` and `[text](www.ex` prefixes: zero
    `md-link`.
- **Streaming tail rule (AS3.1, SC-003)**: a chunk may end inside a fence line. Before lexing,
  `trimStreamingTail(source)` looks only at the last line when it has no terminating newline:
  - outside a fence, a last line of only 1 or 2 backticks or tildes (up to 3 spaces of indent) is
    dropped: it may be the start of an opener and must not flash as a literal paragraph;
  - inside an open fence, a last line made only of the fence character and shorter than the opener
    is dropped: it may be the start of the closing fence and must not show in the code.
  Any other text is shown exactly as received. The SC-003 test streams one character at a time.
- Jest: marked, lowlight and lowlight's `devlop` ship ESM only. Under pnpm the path holds a second
  `node_modules/<name>/` segment, which `apps/client/jest.config.js`'s `transformIgnorePatterns`
  matches, so they are not transformed today. Planned change: add `marked|lowlight|devlop` to that
  allow-list.

**Alternatives considered**:

- `react-native-markdown-display` 7.0.2: last published 2023-12-11, pins `markdown-it` ^10 (2019),
  and its default image rule uses `react-native-fit-image`, which fetches the image (violates FR-006
  unless every rule is overridden). Rejected: unmaintained and unsafe by default.
- `react-markdown` 10.1.0 (last release 2025-03-07): renders HTML element names through
  `components` mapping; on RN every element must be remapped, and the unified/remark/micromark chain
  is larger than marked. Rejected: DOM-shaped API, more weight, older release.
- `markdown-it` 15.0.3: maintained and fast, but emits a flat open/close token stream that we would
  have to re-nest, and task lists need a plugin. Rejected: more glue code for the same result.
- Keep and extend the hand-written parser: tables, nested blocks, link and HTML edge cases and
  CommonMark streaming rules are exactly what a hand parser gets wrong. Rejected.

## R2. Syntax highlighter

**Decision**: `lowlight` 3.3.0 over `highlight.js` core with a fixed language set registered
explicitly: bash (alias sh, shell, zsh), typescript (ts, tsx), javascript (js, jsx), json, rust (rs),
python (py), yaml (yml), ini (toml), diff (patch), go, xml (html, svg), css, sql, markdown (md).

**Rationale**:

- `lowlight.highlight(lang, code)` returns a **hast tree** (plain data: elements with `className`
  such as `hljs-keyword`, and text nodes). We render it as nested `Text` spans with colors from the
  theme. No HTML string exists at any point, so highlighting cannot create HTML elements (FR-013,
  FR-004). `highlight.js` alone returns an HTML string; reading its token tree needs the internal
  `__emitter` API. lowlight is the maintained public wrapper for exactly that.
- Weight: lowlight 3.2 KB, highlight.js core 22.4 KB, the 14 grammars 27.1 KB (all gzip
  unminified). The full `common` bundle is not imported.
- Language set covers what agents in this project write most: shell, Rust, TS/TSX, JSON, YAML,
  TOML, diffs. `lowlight.registered(lang)` false means "unknown language", shown as plain mono
  (FR-013).
- License: lowlight MIT, highlight.js BSD-3-Clause; both OSI-compatible.

**Version note (constitution, Dependencies)**: highlight.js latest is 11.12.0, but lowlight 3.3.0
depends on `highlight.js ~11.11.0`. The client pins `highlight.js` `~11.11.2` (latest 11.11 patch)
so the grammars we import and the core lowlight uses are one copy. Reason recorded here as the
constitution requires.

**Alternatives considered**:

- `prism-react-renderer` 2.4.1: React-idiomatic token API, 33.4 KB gzip with about 40 grammars
  bundled, but no bash, diff or TOML, and adding one means mutating a global `Prism`. Rejected.
- `shiki`: WASM regex engine and TextMate grammars, far over "light". Rejected.
- `highlight.js` alone: HTML string output (would need HTML parsing, FR-004 risk). Rejected.

## R3. Highlighting cap and memoization

**Decision**: a fenced block is highlighted only when all hold:

1. the fence is **closed** (`isFenceClosed(raw)`: its last non-blank line is a fence of the
   opener's character, at least the opener's length, with no info string; indented code is always
   closed);
2. its info string's first word is a registered language;
3. its text is at most **20,000 UTF-16 code units** (`HIGHLIGHT_MAX_CHARS = 20_000`).

Otherwise it is plain mono text on the code surface. Highlighting runs inside `useMemo` keyed on
`(lang, text, closed)` in the code block component, and the block component itself is `React.memo` on its
token `raw`, so a completed fence is highlighted once and never again while later chunks stream in
(FR-013, SC-007).

**Rationale**: highlight.js grammars run in the low MB/s range; 20 K chars stays in the
single-digit-to-low-tens of milliseconds on one block, below a noticeable frame hitch, while
covering normal code blocks (a 400-line file at 50 chars/line). Bigger blocks are logs or dumps
where color adds little. The value is a named constant so tests and the docs cite it.

**Alternatives considered**: a line cap (lines vary too much in length); a time budget (not
deterministic, untestable); highlighting in a worker (more machinery than the CPU goal needs).

## R4. Per-message and per-block reuse (FR-008, FR-009, SC-004)

**Decision**:

- `Markdown` (shared component) is `React.memo` with a primitive `source: string` prop, and lexes in
  `useMemo([source])`. An unchanged message's text is the same string, so the transcript re-rendering
  around it reuses its output whatever the identity of its entry object.
- Each top-level block renders through a `React.memo` block component, keyed by block index, whose
  props are the token and a `refsKey` (see below), compared on `blockKey(token)` and `refsKey`.
  `blockKey` is `type` plus `raw` with trailing newlines removed: marked folds a following
  one-character `space` token's `\n` into the previous token's `raw`, so a complete block's `raw`
  alternates between ending in `\n` and not as newlines arrive after it. `space` tokens render
  nothing and are filtered out before indexing, so a block's index does not move either. Index
  keys are then stable for complete blocks because the lexer output before the last block does not
  change (modulo those trailing newlines) when text is appended.
- `refsKey`: a reference-style link (`[x]` defined by a later `[x]: http://...` line) changes an
  earlier block's inline tokens without changing its `raw`. The block comparison therefore also
  compares a string signature of the lexer's `links` map. It is the empty string in nearly all
  messages, so the cost is nil.

**Alternatives considered**: hashing each block (a string compare on `raw` is already O(length) and
needs no hash); a module-level cache of lexed messages (shared mutable state across sessions, spec
edge case forbids it).

## R5. Links, images and the platform handler (FR-005, FR-006, US2)

**Decision**:

- A pure `safeLinkTarget(href): string | null` accepts only `http:`, `https:` and `mailto:`
  (scheme compared case-insensitively after trimming; control characters and whitespace inside the
  scheme reject). Relative and anchor links reject (spec assumption).
- `apps/client/src/platform/openLink.ts` gains `openExternalLink(uri: string): void`: it re-checks
  the scheme, then `window.open(uri, "_blank", "noopener,noreferrer")`. The existing xterm
  `openLink(event, uri)` delegates to it (http/https only, unchanged behavior). One handler, one
  rule (Principle VI: browser specifics behind the platform layer).
- A safe link renders as `Text` with `accessibilityRole="link"` and `onPress` calling
  `openExternalLink`; an unsafe one renders its label as plain text with no handler. No `href` is
  set on the element, so the browser never navigates on its own.
- An image renders as text: its alt text (or the i18n placeholder `markdown.image` when empty) and,
  only for an http/https source, a link to the source through the same rule. No `Image` element is
  ever created, so no request is made.

## R6. Copy button (FR-012)

**Decision**: the code block shows an `IconAction` (shared, `content-copy` icon, label
`copy.action`) that calls `copyText(token.text)` and shows `copy.copied` or `copy.failed` below the
block, the same outcomes and strings `CopyField` uses. The copied text is the token's `text` (the
code without fences), exact. Feedback state lives in the code block component (per block, per
session; no shared state).

## R7. Performance check (SC-005)

**Decision** (restated by D13): Jest tests mount the same content with the new `Markdown` and
with the legacy renderer, kept as a test fixture (`apps/client/tests/support/legacyMarkdown.tsx`,
the current `Markdown.tsx` moved there), then time an update of the mounted transcript: one
message of a fixed 500-message corpus (mixed paragraphs, lists, code, a table) changed, and a word
appended to one 100 KB message. Each takes the median of 5 updates after a warm-up and asserts
new <= 1.2 x legacy; the append must also stay under 1 s. Highlighting is on. Each case runs in
its own jest process, so that both renderers fit a 768 MB heap.

**Why steady state, not first mount**: the first version measured fresh mounts of the 500-message
corpus, and the new renderer took 3-7x the legacy time (lexing alone costs about a third of the
legacy total; the copy action and the highlight cost about 1.4 ms per code block). A 100 KB message
mounts in about 2.1 s against 0.34 s, and a 300 KB one does not fit a 768 MB test heap. The
fallback planned for that, highlighting in a `setTimeout(…, 0)` after mount, moved nothing: RNTL's
async `render` runs the timer inside the measurement, and the ratio got worse. Updates are what
#2370 is about, and there the memo design wins (one of 500 changed: 10 ms against 74 ms; append to
100 KB: about 60 ms against 230 ms). First mount of large messages is a follow-up issue.

## R8. Where the code lives (Principle VIII)

**Decision**: the renderer is promoted from `features/transcript/Markdown.tsx` to the shared
library as `apps/client/src/components/markdown/` (the component, the code block, and pure modules
for lexing helpers, link policy and highlighting). Transcript entries (assistant and user, FR-014)
and the permission card plan (FR-010) import it from there. `features/transcript/Markdown.tsx` is
deleted.
