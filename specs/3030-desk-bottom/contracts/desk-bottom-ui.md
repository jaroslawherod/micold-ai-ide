# UI contract: message box and status

Test ids are the tests' interface; texts are ids in `en.json` and `pl.json`.

## Width

`composer-scroll`, `composer-notes` and `composer-box` are as wide as `transcript-view`; the content of `transcript-scroll` is at most 720 px
wide and centred.

## Row (`composer-actions`, inside `composer-box`)

| Form | Start | End |
|---|---|---|
| wide | `composer-attach`, `composer-commands`, `mode-chip`, `effort-chip`, `model-chip` | `composer-expand`, `composer-send` |
| narrow | `composer-menu` ("+"), `model-chip` | `composer-send` |

- DOM and Tab order: field, then the row from start to end. Gap `spacing.xs`. In the wide form the chips at the start wrap to a
  second line when they do not fit; the end group and the narrow form never wrap.
- Unavailable as today: attach and expand while disconnected or sending; commands also while there is text; each choice while disconnected or
  while its request runs; Send also without text. The field stays writable while disconnected.
- Gone: `composer-bar`, `composer-pill`.

- **While a turn runs** (#3001): `turn-stop` before expand and Send, with its word from `COMPOSER_STOP_MIN` where a row of one line has room for it, else its icon named "Stop";
  then `turn-stopping` in its place, or in the status line where a wide row has no room for it. The box keeps its height at any width of the words: in the wide form
  Stop takes no width of the row, and the model chip is cut with an ellipsis where the icon needs its place. The queue
  card (`queue-card`) and the notice of a turn that does not stop (`turn-notice`) are above the notes, as wide as the box.

## "+" menu (narrow)

`composer-menu-attach`, `composer-menu-commands`, `composer-menu-mode` ("Mode: Default"), `composer-menu-effort` ("Effort: Default"),
`composer-menu-expand`. Mode and effort show their choices in the same place: `composer-menu-mode-<value>`, `composer-menu-effort-<value>`,
the current one selected and ticked.

## Notes (`composer-notes`, above the box)

In this order, each only when it applies: failed send (`composer-failed`, alert), `composer-attach-refused` (alert), refused command (alert),
`mode-auto-unavailable` (alert), refused choice (alert), `composer-pictures`, `command-palette`, status line (disconnected text; `composer-hint`
while the field has the focus and Enter sends).

The area scrolls. It is never lower than its content, 96 px or what the box leaves of the view, whichever is least, and takes at most half of `transcript-view`; what
appears, and the highlighted command, is scrolled into view. While it holds more than the status line, or `transcript-banner` shows, the
transcript has no least height. In a low view (`TRANSCRIPT_LOW_HEIGHT`), also at rest, the transcript has none, `transcript-header` is not
drawn, and `transcript-banner` is not drawn while `connection-banner` says that the connection is lost. `composer-box` stays wholly in
view down to the height of research.md R3; in a lower view it scrolls in its own area, to its row of controls (not while the field has the focus), and one whole notice or
command stays in view above it. On the desk `session-header` is not drawn while `session-content` is lower than `SESSION_LOW_HEIGHT`, nor
`desk-workers-summary` while `desk-centre` is lower than `DESK_WORKERS_MIN_HEIGHT`.

With waiting messages or a turn that does not stop (#3001) the view is low from `QUEUE_FOLDED_HEIGHT` or `TURN_OVERDUE_HEIGHT` more.
The queue's list gives way first, then the transcript's last lines (40 px, 96 in a view that is not low), as far as the box fits. While a
waiting message is edited the lines go first, and the list has its edit limit unless the view is under a waiting item: Save stays in view. In a low
view the queue is folded to its header, which gives its place to a notice that needs it; where even these and the row with Send do not fit,
the queue's header and the turn's notice scroll, and Send stays whole.

## Status in the list (`desk-status`, `role="group"`, named `status.label`)

| Part | Test id | English | Polish |
|---|---|---|---|
| connection | `desk-status-connection` | `status.connected`, `status.disconnected` | |
| daemons | `desk-status-daemons` | `status.list.daemons`: "2 of 2 daemons", "1 of 1 daemon" | "2 z 2 demonów", "1 z 1 demona" |
| plan area | `desk-status-plans`, region named `status.plan.label` | | |
| a daemon's plan | `desk-status-plan-<id>` | `status.list.plan`: "Plan: 5-hour 42%", then " · near the limit" and " · resets 14:00" from `status.plan.*` | "Plan: 5-godzinny 42%" |

## Mark (`desk-status-mark`, at the rail's foot above `rail-expand`)

| State | Icon | Tone |
|---|---|---|
| connected | `lan-connect` | default |
| warning | `alert-outline` | danger |
| disconnected | `lan-disconnect` | danger |

Name and tip: `status.label` and the status' words. The tip opens on hover, focus and press; a press keeps it until a second press, a press
elsewhere, Escape or the focus leaving the mark.

## Counts and marks

| Where | Test id | Words |
|---|---|---|
| rail, "All sessions" | `rail-badge-all-sessions` | "All sessions, 2 wait for you" (`desk.allSessions.waiting`) |
| phone's menu button | `nav-toggle-mark` beside `nav-toggle` | `shell.nav.openWaits`: "Open navigation, something waits for you" / "Otwórz nawigację, coś na Ciebie czeka" |

## Other new texts

| Id | English | Polish |
|---|---|---|
| `composer.placeholderCoordinator` | "Tell {name} what to do next…" | "Napisz, co {name} ma teraz zrobić…" |
| `composer.attachShort` | "Attach" | "Dołącz" |
| `composer.commandsShort` | "Commands" | "Polecenia" |

The chips' accessible names stay `attach.action` and `composer.commands`, which contain the short texts.
