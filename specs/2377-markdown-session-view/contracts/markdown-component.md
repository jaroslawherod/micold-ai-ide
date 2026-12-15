# Contract: shared markdown component

Module: `apps/client/src/components/markdown/`.

## `Markdown`

```ts
export interface MarkdownProps {
  /** Untrusted markdown: agent text, a user message or a plan. */
  source: string;
  /** The text will not grow (a user message, a plan): no streaming tail is held back. */
  final?: boolean;
  testID?: string;
}
export const Markdown: React.NamedExoticComponent<MarkdownProps>; // React.memo
```

Guarantees:

1. Renders CommonMark and GFM tables, task lists, strikethrough (FR-001, FR-002) with Paper `Text`
   and RN `View` only, themed from `useTheme()` (FR-003).
2. Never creates an HTML element from the source, never sets `href`, never renders `Image`, never
   throws (FR-004, FR-006, FR-007).
3. Same `source` string: no re-render (FR-009). Appended text: blocks whose `blockKey` and the
   message's `refsKey` are unchanged do not re-render or remount (FR-008). A still-open fence never
   shows fence characters at any one-character streaming step (unless `final`: then a last line of
   1 or 2 fence characters shows as written); an unclosed inline link shows no
   link, including its partial URL (FR-007).
4. All text is `selectable` (FR-011).

Test ids (kept from the current component, FR-015): `md-code-block` on each code text,
`md-list-item` on each list item. Added: `md-table`, `md-blockquote`, `md-link` (safe link),
`md-code-copy` (copy action), `md-code-feedback`.

## `CodeBlock`

```ts
export interface CodeBlockProps {
  text: string;
  lang?: string;
  /** The closing fence has arrived (always true for indented code). */
  closed: boolean;
}
```

Highlights only when `closed`, `lang` registered and `text.length <= HIGHLIGHT_MAX_CHARS`
(20,000). Copy action: `IconAction` labelled `copy.action`; on press `copyText(text)`, then shows
`copy.copied` or `copy.failed` (FR-012).

## Pure helpers

| Function | Contract |
|---|---|
| `safeLinkTarget(href: string): string \| null` | trimmed href when its scheme is http, https or mailto (case-insensitive); else null. Relative, anchor, `javascript:`, `data:`, `vbscript:`, `file:`, obfuscated schemes (embedded tab, newline, NUL) are null. |
| `isFenceClosed(raw: string): boolean` | true when the last non-blank line is a fence of the opener's character with at least the opener's length and no info string; true for indented code. |
| `highlightable(lang: string \| undefined, text: string, closed: boolean): boolean` | rule above. |
| `highlight(lang: string, text: string): HastRoot` | lowlight output; called only when `highlightable`. |
| `trimStreamingTail(source: string): string` | drops an unterminated last line of 1-2 backticks or tildes outside a fence, or of the open fence's character shorter than its opener inside one; otherwise returns `source`. |
| `blockKey(token: Token): string` | `type` + `raw` with trailing newlines removed. |
| `refsKey(links: TokensList["links"]): string` | sorted `label=href` pairs of the reference definitions, joined; `""` when none. |
| `lexSafely(source: string): TokensList` | `Lexer.lex(source, { gfm: true })`; on exception a single paragraph token of `source`. |

## Platform

`apps/client/src/platform/openLink.ts`:

```ts
/** Opens an http, https or mailto URI in a new context with no opener and no referrer; ignores anything else. */
export function openExternalLink(uri: string): void;
```

`openLink(event, uri)` (xterm) keeps accepting http and https only and delegates.

## i18n keys (en, pl)

`markdown.image` (placeholder for an image with empty alt), `markdown.imageLink` (accessible name
of an image's source link, with `{alt}`), `markdown.codeLanguage` (accessible label of a code block,
with `{lang}`). Copy strings reuse `copy.action`, `copy.copied`, `copy.failed`.
