# Feature Specification: Full markdown in the structured session view

**Feature Branch**: `feat/2377_web-client-structured-session-view-render-markdown`

**Created**: 2026-12-11

**Status**: Closed 2026-12-14 — shipped in PRs #2380, #2389, #2398, #2560 and the close PR

**Input**: User description: "Web client structured session view: render markdown with a proper component (#2377)"

## Clarifications

### Session 2026-12-11

- Q: Copy button on code blocks? → A: Yes, via the platform clipboard handler, with feedback on failure. _(decided by user)_
- Q: Syntax highlighting? → A: Yes, light library; highlight only completed fences, memoize per block, never re-highlight unchanged blocks while streaming; keep the #2370 CPU goal. _(decided by user)_
- Q: User messages as markdown? → A: Yes, same renderer as assistant text. _(decided by user)_
- Q: Unknown or missing fence language, or oversized block? → A: plain mono text; the size cap is a plan decision. _(agent-resolved: spec.md#FR-013, SC-005)_
- Q: Do the safety rules apply to user messages? → A: Yes, identically. _(agent-resolved: spec.md#User Story 2)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Read agent text with its full formatting (Priority: P1)

A developer follows an agent in the structured session view. The agent writes tables, links, blockquotes, task lists, nested lists, strikethrough, horizontal rules and fenced code. Today the view shows these as raw markup characters. The developer wants them shown as formatted text.

**Why this priority**: This is the whole point of the issue. Without it nothing else changes for the user.

**Independent Test**: Render one message that holds a table, a link, a blockquote, a task list and a nested list; check each shows as its formatted element and no raw markup characters remain.

**Acceptance Scenarios**:

1. **Given** an agent message with a GFM table, **When** it is shown, **Then** the table appears as rows and columns with a header row.
2. **Given** a message with a link, a blockquote, a task list and a two-level nested list, **When** it is shown, **Then** each renders as that element (link, quoted block, checkbox items with checked state, indented sub-list).
3. **Given** a message with `~~struck~~` text, a horizontal rule, a hard line break and a numbered list starting at 3, **When** it is shown, **Then** the text is struck through, a rule is drawn, the break is kept and the list counts from 3.
4. **Given** a message with a fenced code block, **When** it is shown, **Then** it appears in the mono font on a code surface, using the app theme.
5. **Given** a plan shown on a permission card, **When** it is shown, **Then** it renders with the same formatting as assistant text.

---

### User Story 2 - Agent text can never run or navigate unsafely (Priority: P1)

Agent output is untrusted. The developer must be safe from script, raw HTML and dangerous links in it.

**Why this priority**: Security. The current component's safety rules must survive the change.

**Independent Test**: Render a message with `<script>alert(1)</script>`, `<img onerror=...>` and `[x](javascript:alert(1))`; check that nothing executes and the text is inert.

**Acceptance Scenarios**:

1. **Given** a message with raw HTML or a `<script>` tag, **When** it is shown, **Then** the markup appears as literal text and no HTML element is created.
2. **Given** a link whose target scheme is not http, https or mailto (for example `javascript:`, `data:`, `vbscript:`), **When** it is shown, **Then** it shows as plain text and activating it does nothing.
3. **Given** a link with an http, https or mailto target, **When** the developer activates it, **Then** it opens only through the platform's link handler, in a new context, without giving the opened page access to the app.
4. **Given** a message with an image (any source), **When** it is shown, **Then** no network request is made; the alt text shows with a link to the image that follows the link rules above (http and https only).

---

### User Story 3 - Streaming text stays steady (Priority: P2)

While the agent is still writing, text arrives in chunks. The developer wants the view to stay readable and not jump.

**Why this priority**: Streaming is the normal case for assistant text; flicker makes the feature worse than the old one.

**Independent Test**: Feed a message in small chunks, cutting inside a code fence, a table, a link and an emphasis span; check each intermediate state is sensible and earlier, already complete blocks do not change.

**Acceptance Scenarios**:

1. **Given** a message streaming with an unclosed code fence, **When** each chunk arrives, **Then** the partial code shows as a code block that grows, never as stray backticks.
2. **Given** a table whose rows are still arriving, **When** each chunk arrives, **Then** the complete rows show as a table and the partial row does not corrupt the rows above.
3. **Given** a streaming message, **When** a chunk arrives, **Then** blocks that are already complete keep their position and are not re-created.
4. **Given** the text ends in an unclosed link such as `[text](http://ex`, **When** it is shown, **Then** `text` shows as plain text with no link until the closing parenthesis arrives.
5. **Given** the text ends in an unclosed emphasis such as `**x`, **When** it is shown, **Then** it shows as written, literally, until the closing marker arrives.
6. **Given** a table header row has arrived but not its delimiter row, **When** it is shown, **Then** it shows as a plain paragraph until the delimiter row arrives, then as a table.

---

### User Story 4 - Long transcripts stay fast (Priority: P2)

A long session holds hundreds of messages. Re-rendering must not parse every message again each time one changes (see #2370).

**Why this priority**: A CPU problem in the client is already known; this feature must not add to it.

**Independent Test**: Render a transcript of many messages, update one, and count rebuilds: only the changed message is rebuilt.

**Acceptance Scenarios**:

1. **Given** a transcript of N messages, **When** one message's text changes, **Then** the output of the other N-1 is reused.
2. **Given** an unchanged message, **When** its parent re-renders, **Then** its output is reused.

---

### Edge Cases

- Empty or whitespace-only text renders nothing and does not fail.
- Very long single lines, wide tables and long code lines scroll or wrap inside the message and do not widen the page.
- Text that looks like markdown but is not (a lone `*`, `1)` inside a sentence, `<` in prose) shows as written.
- Malformed or unclosed constructs (bracket without target, unclosed emphasis, unclosed fence or table) show sensibly and never throw.
- Deeply nested lists and quotes (10+ levels) render without failing or freezing.
- A very large message (hundreds of KB) does not block the page for a noticeable time.
- Several sessions open at once each render their own text independently; no shared mutable state leaks between them.
- Browser differences (Chromium, Firefox, Safari): link activation, text selection and layout behave the same. Links open without giving the opened page access to the app on each engine. If a copy action exists and the clipboard is unavailable (plain-http LAN access), it shows visible failure feedback.
- An image with empty alt text or an unsafe source shows a neutral placeholder text and layout does not break.
- Text is still selectable and copyable.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The system MUST render the CommonMark set (headings, paragraphs, emphasis, strong, inline code, fenced and indented code, blockquotes, ordered and unordered lists with nesting and start numbers, horizontal rules, links, images (shown per FR-006), hard and soft line breaks) as formatted text.
- **FR-002**: The system MUST render GFM tables, task lists and strikethrough.
- **FR-003**: The system MUST style all rendered text with the app theme tokens and show code in the mono font.
- **FR-004**: The system MUST NOT interpret raw HTML; HTML in the source MUST show as literal text.
- **FR-005**: The system MUST open links only for http, https and mailto targets, only through the platform link handler; any other scheme MUST render as inert text.
- **FR-006**: The system MUST NOT fetch any image automatically when a message renders (Principle IV: no transmission off-device without opt-in, and no exfiltration through image URLs). An image MUST show its alt text plus a link that follows FR-005, where the link target is shown only for http and https sources.
- **FR-007**: The system MUST render a partial message while it streams without throwing, with the outcomes of User Story 3 for an unclosed fence, table, link and emphasis span.
- **FR-008**: The system MUST keep already complete blocks of a streaming message stable when a chunk arrives (no re-creation of any complete block). A block is complete once another block follows it; the last block may still grow or change kind (a paragraph becoming a table).
- **FR-009**: The rendered output of an unchanged message MUST be reused, not rebuilt, when its transcript or parent re-renders.
- **FR-010**: The same rendering MUST apply to assistant text and to the plan on the permission card.
- **FR-011**: The system MUST keep rendered text selectable.
- **FR-012**: Every fenced code block MUST offer a copy action that places the block's exact text on the clipboard through the app's platform clipboard handler, and MUST show visible feedback on success and on failure (clipboard unavailable).
- **FR-013**: Fenced code blocks MUST be syntax highlighted in the app theme colors. Only completed fences are highlighted; a still-open fence shows plain mono text. Highlighting MUST be memoized per block and MUST NOT re-run for an unchanged block while later chunks stream in. A block with no or an unknown language, or one over a size cap set in the plan, shows plain mono text. Highlighting MUST NOT make any block's output interpret HTML or create unsafe elements (FR-004).
- **FR-014**: The user's own messages MUST render as markdown with the same renderer and the same safety rules (FR-004 to FR-006) as assistant text.
- **FR-015**: The existing markdown tests MUST still pass or be replaced by tests covering the same behaviors.

### Key Entities

- **Message text**: the string an agent (or plan) provides; the unit that is rendered and cached.
- **Rendered block**: one top-level piece (paragraph, table, code block, list) of a message; the unit that must stay stable while streaming.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A message holding a table, link, blockquote, task list and nested list shows all five as formatted elements, with zero raw markup characters left visible.
- **SC-002**: A corpus of at least 10 hostile inputs (script tags, event-handler HTML, `javascript:`, `data:` and `vbscript:` links, bad image sources) produces zero executed code, zero active unsafe links and zero created HTML elements.
- **SC-003**: While a message streams, in 100% of chunk steps of a streaming test run no complete block is re-created, and a still-open fence never shows its fence characters.
- **SC-004**: Updating one message in a 500-message transcript rebuilds the output of none of the other 499.
- **SC-005**: Once a transcript is shown, an update is not measurably slower than with the current renderer for the same update (at most 1.2x): one message of a 500-message transcript changed, or a chunk appended to a large message. First mount is not part of this criterion (D13).
- **SC-006**: Every behavior the existing tests check (headings, fenced code, lists, numbering, inline styles, safety) is still checked and passing.
- **SC-007**: Streaming a message with a completed fence highlights that fence once; later chunks trigger no re-highlight of it.

## Assumptions

- The library choice is a plan decision: it must work in React Native Web with react-native-paper, be maintained, and have a small bundle cost.
- Safe link schemes are http, https and mailto; relative and anchor links are treated as unsafe and shown as text.
- Streaming is handled by rendering the current text as a whole each time, with per-block stability, not by a separate streaming protocol.
- The transcript feed and daemon protocol do not change; this is a client-only change.
- Mobile (non-web) clients are not a target of this feature, but the chosen component should not block them.

## Out of scope

- Rich embeds (video, math, diagrams), footnotes and raw HTML support.
- The CPU problem in #2370 beyond not adding to it.
