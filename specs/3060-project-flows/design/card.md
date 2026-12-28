# The refusal on the card (T046)

Result of the `ui-design` skill for plan.md, design 5, and the annotated pictures. No deviation from
`docs/development/ui-design-rules.md`. The pictures were drawn before the code on the running board (mock build), 1280 and
390 px, light and dark; images are not committed (`scripts/ci/no-new-images.sh`), they go into the text of PR 2. The numbers below are their
labels: `a` is a refusal for mistakes, `b` for a flow that could not be read, `c` for an issue that is not ready.

| Label | Element | Drawn with | Rule |
|---|---|---|---|
| a1, b1, c1 | Title row: what failed. "Not started: …" for `a` and `b`, "Back in To do: …" for `c` | `AppIcon` `alert-circle-outline` 16 and `AppText` `caption` `danger` | R-STATE-3, R-COLOR-2, R-COLOR-4, R-ICON-2 |
| a2, a3 | One mistake, `file:line: reason`, the text that `check` prints and the coordinator reads; the file alone when it has no line | `AppText` `caption`, the place in `AppSpan` `code` | R-TYPE-3, FR-022 |
| a4 | How many more there are, and the command that prints all (D52); only when there are more | `AppText` `caption` `muted` | R-TYPE-4 |
| a5, b4, c4 | The next step. For mistakes also what is no mistake of a file, a variable that the project's workers lack, and the commit that was read, 7 characters | `AppText` `caption` `muted` | R-STATE-3 |
| b2 | Which of the six reasons, in the user's language | `AppText` `caption` | R-TYPE-1 |
| b3 | The server's own sentence: what was read and GitHub's answer | `AppText` `caption` `muted` | R-TYPE-4 |
| c2, c3 | Each thing that is missing | `AppText` `caption` | R-TYPE-1 |
| b5 | The project's settings, for a refused token, a repository that is not found, one that is not on GitHub, and labels that could not be read (the issue's repository may have left the project, or have no token) | `TextLink` | R-COLOR-1 |
| a6, b6, c5 | The user guide: what each mistake means, or when a task starts | `DocsLink` | R-COLOR-1 |

- One gap, `spacing.xs`, in the whole block (R-SPACE-3); no fill, border or card of its own (R-CARD-1).
- Every line wraps, a path without a space too; nothing is cut, folded or scrolled. The narrowest place is a column of the board, 200 px
  (`BOARD_COLUMN_MIN_WIDTH`), not the phone.
- No loading state: the field comes with the board. Without a refusal nothing is drawn. No `role=alert`, as for the refusal for access:
  the board is read again and again.
- `where` of a mistake is not shown: the coordinator's text has none, and the file and the reason name the step.
- A task may have both refusals; each has its own block.
- The next step does not promise a start by itself: after any of these Micold waits for the coordinator, or for **Run first** (FR-013).
