# Data model: Bottom of the Main Screen

No server or stored data changes. Everything is derived in the client.

## Desk status

`useDeskStatus()` from `connection`, `snapshot.daemons` and `getPlanUsage`.

| Field | Rule |
|---|---|
| `connected` | `connection.kind === "connected"` |
| `daemons` | `{ online, total }`; only when connected and a snapshot has arrived; `online` counts `status === "online"` |
| `plans` | one per online daemon that has a reading with a window not past its reset, in snapshot order; empty while not connected |
| `plans[].daemon` | the daemon's name, only when more than one daemon is online |
| `plans[].text` | the headline window: name, percent, "near the limit" when it warns, reset time |
| `plans[].all` | every window's line, for hover and screen readers |
| `plans[].warning` | a window is at or over the daemon's `warnPercent` |
| `state` | `disconnected`; else `warning` when any plan warns; else `connected` |
| `words` | the status in words, one line per part: connection and count, then each plan's `all` |

| Situation | Shown |
|---|---|
| Connected, no snapshot yet | "Connected" |
| Connected, no daemon | "Connected", "0 of 0 daemons" |
| Daemon offline or needing an update | counted in the total only; no plan |
| Reading fails or is `null` | that daemon's plan goes |
| A daemon goes offline or is removed | its plan goes; the others keep theirs and their minute |
| A daemon comes online | it is read at once; the others are not asked again |
| Connection lost | "Not connected" only; readings are dropped, and read again at once when it is back |

## What waits elsewhere

| Value | Rule |
|---|---|
| `waiting` | `triage(snapshot, connection, undefined).counts["needs-you"]`, as "All sessions" shows |
| `waits` | `waiting > 0`, or `needsYouCounts(snapshot)` has a count for a coordinator whose id is not the selected one |

## Session choice

What `useModeChoice`, `useEffortChoice` and `useModelChoice` return: `label` ("Model: Default"), `text` ("Default"), `value`, `options`,
`onChange`, `repick`, `disabled` (not enabled, or a request runs), `refusal` and `dialog`. The rules are today's.

## Form of the message box

`wide` when the box's measured width is at least `COMPOSER_ROW_MIN` (research.md R1), else `narrow`; until it is measured, the window's width decides.

## Notes of the message box

| Value | Rule |
|---|---|
| `notes shown` | anything of the contract's *Notes* other than the status line |
| least height | `min(content height, COMPOSER_NOTES_MIN)` (96), at most what the box leaves; with `notes shown` not less than one notice (`COMPOSER_NOTICE_MIN`, 64) or command (`COMPOSER_COMMAND_MIN`, 48), as long as the box's row of controls fits |
| session header on the desk | not drawn for an agent session while `session-content` is lower than `SESSION_LOW_HEIGHT` (244) |
| workers' row on the desk | not drawn while the desk's centre is lower than `DESK_WORKERS_MIN_HEIGHT` (272) |
| greatest height | half of `transcript-view` (`COMPOSER_NOTES_MAX_SHARE`), or the least height if that is more; it scrolls beyond |
| `low` | `transcript-view` is lower than `TRANSCRIPT_LOW_HEIGHT`, whatever is shown: no transcript header |
| transcript's banner | as today; not drawn while `low` and the app-wide `connection-banner` says that the connection is lost |
| transcript's least height | 0 while `low`, and at any view height while `notes shown` or the transcript's banner shows; else as today (96, or 40 tight) |
