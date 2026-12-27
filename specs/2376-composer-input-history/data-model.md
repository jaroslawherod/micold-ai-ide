# Data model: composer input history

Client only, in memory. Nothing is persisted and no wire type changes.

## History

`string[]`, oldest first. Built when browsing starts: the texts of the entries that qualify
([research.md](research.md) R1) in `seq` order, each own send with a `before` in front of that entry, then
the other own sends; line breaks made `\n`, then equal neighbours merged.

## OwnSend

| Field | Meaning |
|---|---|
| `id` | Which send it is, so that a refused one can be removed after its `after` moved |
| `text` | The text as sent |
| `after` | The newest entry held when Send was pressed (a reference), or none |
| `before` | The entry of a message sent later that arrived first (a reference), or none |

Added when Send is pressed, if the text qualifies; removed when the prompt is refused, or when its entry
arrives. An entry that settles an own send becomes the `after` of the later ones with the same text, and the `before` of the older ones that have
none (R2). An own send whose `before` is no longer held is removed, and so is one with a `before` when a
later own send has the same text.

## Browsing

`null` when the draft is shown.

| Field | Meaning |
|---|---|
| `texts` | The history as it was at the first Up (R5); never empty |
| `at` | Index into `texts` of the message shown |
| `edits` | Changed texts by index (FR-008) |
| `draft` | The field's text at the first Up (FR-007) |
| `untouched` | The message has been neither edited nor its caret moved since the step (R4) |

| Event | From | To |
|---|---|---|
| Up | `null`, history not empty | `at` = newest, `draft` = the field's text, `untouched` |
| Up | `at` > 0 | `at` - 1, `untouched` |
| Up | `at` = 0 | unchanged |
| Down | `at` < newest | `at` + 1, `untouched` |
| Down | `at` = newest | `null`; the field shows `draft` |
| Edit | browsing | `edits[at]` = the new text, not `untouched` |
| Caret moved or text selected (reported, or read at a key press) | browsing | not `untouched` |
| Send accepted | any | `null`; `draft` is dropped |
| Send refused | any | unchanged |

The text shown at `at` is `edits[at]`, else `texts[at]`. Pictures are not part of this state. Which key
presses become Up and Down is the table in [plan.md](plan.md), *Keys*.
