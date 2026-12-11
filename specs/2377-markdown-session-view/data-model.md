# Data model: Full markdown in the structured session view

Client-side view model only. No API, protocol or storage change.

## Message text

- **What**: the string rendered: `ContentEntry.text` for assistant and user entries (FR-014), the
  permission card's `ask.plan` (FR-010).
- **Identity for reuse**: the string value. Same string, same output (FR-009).
- **Validation**: any string, including empty, whitespace-only, partial (streaming) and hundreds of
  KB. Empty or whitespace-only renders nothing.

## Lexed message

Result of `lexSafely(source)`: marked's `TokensList`.

| Field | Meaning |
|---|---|
| `tokens: Token[]` | top-level blocks, in source order |
| `links` | reference definitions; reduced to `refsKey: string` (sorted `label=href` pairs, `""` when none) |

Before lexing, `trimStreamingTail` drops an unterminated last line that may be a partial fence
(research R1). `space` tokens are filtered out of the block list.

Invariant (streaming): for `a` a prefix of `b`, every non-space top-level token of `a` except the
last has the same `blockKey` (`type` plus `raw` with trailing newlines removed) at the same index
in `b`. The last token may change type (paragraph to table, paragraph to setext heading) or grow.

## Rendered block

One top-level token rendered by a memoized block component.

| Field | Meaning |
|---|---|
| `key` | block index among non-space tokens |
| `blockKey(token)` | memo comparison input |
| `refsKey` | memo comparison input |

Rule: re-render only when `blockKey` or `refsKey` changed (FR-008, SC-003).

Token types handled (marked names): `heading`, `paragraph`, `text`, `space` (renders nothing),
`code`, `blockquote`, `list` / `list_item` (with `ordered`, `start`, `task`, `checked`, `loose`),
`table` (`header`, `align`, `rows`), `hr`, `html` (literal `raw`), `def` (renders nothing). Inline:
`strong`, `em`, `del`, `codespan`, `br`, `link`, `image`, `text`, `escape`, `html` (literal `raw`).
An unknown type renders its `raw` as plain text.

## Code block

| Field | Source | Meaning |
|---|---|---|
| `text` | `token.text` | exact code, no fences; what copy places on the clipboard |
| `lang` | first word of `token.lang`, lower-cased | language id or alias |
| `closed` | `isFenceClosed(token.raw)` | the closing fence has arrived; always true for indented code |
| `highlighted` | derived | `closed && registered(lang) && text.length <= HIGHLIGHT_MAX_CHARS` |
| `copyOutcome` | component state | `idle` / `copied` / `failed` |

State transitions while streaming: `open (plain)` to `closed (highlighted or plain)`; once closed,
its `raw` no longer changes, so `highlighted` is computed once (SC-007). `copyOutcome` goes
`idle` to `copied` or `failed` on each press.

## Link target

`safeLinkTarget(href: string): string | null`. Non-null only for `http:`, `https:`, `mailto:`
schemes. A null target renders the label as plain text with no handler. Images: alt text (or the
`markdown.image` placeholder), plus a link only when `safeLinkTarget(src)` is http or https.
