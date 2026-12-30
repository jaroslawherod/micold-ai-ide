# Contract: the page *Token use*

Mockup: [../mockups/token-use.html](../mockups/token-use.html) (project, wide and narrow, light and dark). Rules: `docs/development/ui-design-rules.md` (layout L1, theme A).

## Address and ways in

`/token-use?of=task|session|project|coordinator&id=<id>&period=d30`: route `apps/client/app/(app)/token-use.tsx`, code `apps/client/src/features/sessions/tokenUse/`. A reload keeps it; Back returns to the list with its period and sorting (both in the address: `sort=total|started|<part>`).

| From | Control |
|---|---|
| Board card, worker row | item **Token use** in the task's `OverflowMenu` (`BoardItem.tsx`, `WorkerList.tsx`) |
| Session (also a worker's) | item **Token use** in the session's menu |
| Coordinator's desk | item in the desk's overflow menu (*What has no column or tab*) |
| Project | link **Token use** on its card in settings |
| A task's token use | link to the coordinator that handed it out, also a removed one |

Board → task page is one step, and the most expensive part, source and tool stand on it (SC-003).

## Content, in this order

1. Top bar: *Token use: {name}* and the period (`SelectField`; not for a task or session). At phone width a page with a period has the name alone, on up to two lines, and the period without its visible label. R-PRIN-2: one bar, no header row under it.
2. Notes (`AppBanner`): *incomplete* (warning), *at least*, removed.
3. **Total**: one card, `titleLarge` number, then written out: new input, written to the cache, read from the cache, output, weighted tokens. One line *Of these, subagents: 2.1 M tokens* when there were any (US1.4). What stands beside (`beside`) as one line with a link: *Tasks it handed out: 12.4 M tokens, not part of this total*.
4. **Suggested changes** (M3): up to 5 cards, then *Show all*. A card: what and where (`bodyStrong`), what to change, owner as `AppPill`, *would have saved about 168,000 tokens (26,000 weighted)*, link *Show the evidence* to the row below; menu: *Mark as done…*, *Not useful*. None: *Nothing stands out.* Under them *Done* and *Not useful*, folded (`FoldToggle`).
5. **By part**: table: part, turns (coordinator), models and efforts, tokens, weighted. CI fixes has a row for each round under it.
6. **By source**: four rows, each opens its named parts (`FoldToggle`), the word *estimate* at each estimated figure. Under Micold: *Its tools' outputs, 34,000 tokens, count as conversation.*
7. **Tool outputs**: tools; the largest outputs; files read again. With a period, a line above the two lists: *An entry belongs to the day it began; its figures are whole, also where they go on after the period.* Line above: *A second view of the same tokens; do not add it to the sources.* The help says that the model's reasoning about an output cannot be separated.
8. **Measurements** (M2): startup with *not used*, context peak and compactions, cache rebuilds, subagents, failed calls, CI fix rounds. With a period, the same line as in 7 stands above its lists (FR-018).
9. **Tasks and sessions** (project, coordinator; a task's sessions): name, started, total, and the parts as sortable columns; a row opens its page.

Each section is a card with one `titleMedium` heading and a help button (`IconAction` with `AppPopover`), whose text says what the figure means and what is an estimate.

## Rules to follow

| Rule | Here |
|---|---|
| R-PRIN-2, R-PRIN-3 | tables use the whole pane; one title in the bar; the one primary action is in the *Mark as done* dialog |
| R-SPACE-1/2 | `md` in cards, `lg` between cards, page gutter `xl` (narrow: `md`) |
| R-TYPE-1/2 | numbers `bodyMedium`, right-aligned with tabular figures; helper text `bodySmall` |
| R-CARD-1 | cards flat, not nested: a suggestion is a row group in its section when the section is a card |
| R-TABLE-1 | `AppTable`; under `BREAKPOINT` its rows stack and each value has its name |
| R-COLOR-1/2/4 | the bar is `outline` on `surfaceContainer`: no accent, no status colour; *estimate*, *not used*, *incomplete* are words |
| R-STATE-1/2/3 | `EmptyState` per `nothing`, `ReadNote` while loading and on failure with retry; old figures stay on a refresh |
| R-DENS-1 | rows 30 px, stacked 40 px; period and menus reachable by keyboard |
| R-CHIP-1 | sorting is a button in the column's head with `aria-sort`; narrow: a `SelectField` *Sort by* |

New in the kit: **`ShareBar`** (`apps/client/src/ui/ShareBar.tsx`): `{ share: number, label: string }`, `spacing.xs` high, `shape.full`, decorative (`aria-hidden`), since the number and percentage stand beside it; with its row in *Primitives kit* and in `tests/ui/kit.test.tsx`. No deviation from the rules.

## States

| `nothing` | Text (English; Polish beside it in `pl.json`) |
|---|---|
| `not_yet` | Nothing recorded yet. The figures come when the first turn ends. |
| `before_recording` | No token use was recorded: its worker was gone before recording began. |
| `other_cli` | Token use is recorded for Claude Code only. |
| `old_daemon` | Its daemon is of an older version. The figures come once it is updated. |
| `none_in_period` | No requests in this period. Under it *Done* and *Not useful*, when they have entries. |

Never a zero or an empty table in their place. A section without rows says so in one line. A part without tokens has no row.

Numbers: `Intl.NumberFormat(locale)`, whole up to 999,999, then compact with one decimal and the whole number as the accessible name and tooltip.
