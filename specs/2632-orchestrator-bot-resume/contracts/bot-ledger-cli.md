# Contract: `scripts/autopilot/bot-ledger.sh`

`exec python3 -B bot_ledger.py "$@"`. `<bot>` is a name (file `$ORCHESTRATOR_DIR/<bot>.yml`, default
`.orchestrator`) or a path, as in `queue.sh`. Exit 0 success, 1 refused (`refused: <why>` on
stderr, no file changed), 2 usage. Every write: lock `<ledger>.lock`, parse, validate `bot-ledger`,
apply, validate again (refuse a write that would invalidate the ledger), replace atomically.

## `select [<bot>]` (read only)

Lists `$ORCHESTRATOR_DIR/*.yml`, validates each, ranks by `last_tick` (latest first; equal values by
file mtime, latest first; empty or unparsable last).

Success (stdout, tab separated):

```text
selected	<bot>	<last_tick>
tie	<bot>	<other bot>          # only when the top two had the same last_tick
other	<bot>	<last_tick|none>	[invalid: <fault>]
```

Refusals (exit 1, nothing on stdout except the listing named):

| Case | stderr | stdout |
|---|---|---|
| no `*.yml` in the directory, or no directory | `refused: no bot ledger in .orchestrator/` | none |
| `<bot>` given and no such file | `refused: no ledger <bot>` | one `other` line per existing ledger |
| selected ledger (named, or top ranked) invalid | `refused: <file> invalid: <fault>` | one `other` line per other ledger |

## `owner <bot> --live-sessions "<id id ...>" --me <id>`

Prints `OWN`, `FREE` or `HELD <owner>`; the rule is in [../data-model.md](../data-model.md) *Owner
states*. The caller passes as live only the sessions `list_sessions` does not report `stopped`.
`FREE` writes `owner: <me>`; `HELD` exits 1 and writes nothing. `--me` empty or missing:
exit 2.

## `restarts <bot> <unit>` (read only)

Prints the number of events with `event: restart` and `unit: <unit>`.

## `row <bot> <unit> <field>=<value> ...`

Sets fields of the row whose `unit` is `<unit>`; values are parsed as by `schema.sh new`. Refuses an
unknown unit, `unit`, `queue` (queue order belongs to `queue.sh`) and a value the schema rejects.
Never adds, removes or moves a row.

## `event <bot> <event> <unit> [--at <iso>] [--text <t>] [--pr <n>]`

Appends one event; `--at` defaults to now in UTC (`YYYY-MM-DDTHH:MM:SSZ`).

## `note <bot> <text>`

Appends `{date: <today>, text: <text>}` to `notes`.

## `tick <bot> [<iso>]`

Sets `last_tick` (default now in UTC).

## Shared code

`bot_ledger.py` exports `ledger_path(bot)` and `locked_update(path, fn)`; `queue.py` imports both and
keeps no copy of its own.
