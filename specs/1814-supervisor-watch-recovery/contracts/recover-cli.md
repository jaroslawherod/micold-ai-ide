# Contract: `supervisor.sh recover` (#1814)

Prints; never calls `gh` or MCP. Like every `supervisor.sh` subcommand it takes `--ledger <file>`
anywhere (default `.autopilot/supervisor.md`). Exit: 0 answered, 2 usage error or unreadable input.

## `recover limits`

Prints three lines `dwell <s> <env|default>`, `restart-cap <n> <env|default>`,
`context-cap <n> <env|default>`. A non-numeric or zero value in the environment exits 2 naming the
variable.

## `recover classify`

```text
supervisor.sh recover classify --run <run-status.json|-> --sessions <list.json|-> --session <id>
    --branch <branch> --now <epoch> [--me <ref>] [--started <epoch>] [--grace <s>]
    [--escalated yes|no] [--ledger <file>]
```

Prints `<action> <reason>` (data-model.md, *Decision order*) and exits 0. The *Interventions* rows
are read from the ledger by `sl_interventions`. `--sessions` may be a JSON array or
`{"sessions": [...]}`; a missing file, invalid JSON or an empty array prints `none sessions-unreadable`
(exit 0: it is an answer, not a usage error). `--session` empty (a row with no Session cell) is dead.
Exit 2: a missing `--run`, `--branch`, `--now`, or run-status JSON without `.state`.

## `recover record`

`supervisor.sh recover record <branch> <epoch> <kind>`: appends `| <branch> | <epoch> | <kind> |` to
`## Interventions` (creating the section and header). `kind` is one of `restart`, `nudge`,
`interrupt-resume`, `clear-resume`, `escalate`; a non-numeric epoch, a branch with `|`, or another kind
exits 2 and writes nothing. Prints the row.

## `recover escalation`

`supervisor.sh recover escalation <issue> <branch> <reason> [--ledger <file>]`: prints the report text
for the person: first line `#<issue> <branch>: no convergence (<reason>)`, then the three limits as
`limits: dwell <s>s, restart cap <n>, context cap <n>`, then one line per *Interventions* row of the
branch (`<epoch> <kind>`), oldest first.

## Skill obligations (not enforced by the script)

Order per run: ownership check, `run-status` read, `classify`; for an action: re-read and `classify`
again (equal or skip), `record`, effect, Note on failure. The effect for each action:

| Action | Effect |
|---|---|
| `restart` | `create_session` in the run's worktree, prompt `/speckit-autopilot resume`; `ledger set <n> Session <id>`; `ledger set <n> Note ""` (a stale "not accepting input" would suppress the new session's report); `route drop <n>` |
| `nudge` | `send_session_input` with the fixed text `Status check from the supervisor: continue, or write what blocks you into your ledger.` |
| `interrupt-resume` | `interrupt_session`, then `send_session_input` `/speckit-autopilot resume` |
| `clear-resume` | `send_session_input` `/clear`, then `send_session_input` `/speckit-autopilot resume` |
| `escalate` | `record` (the row is the dedup), `ledger set <n> Note "escalated: <reason>"`, report `recover escalation` text |
| `route` | *Route questions* for the run |
| `report` | *Report* for the run |
| `none` with reason `recovered` | `ledger set <n> Note ""`; when the Note said `escalated: dead-cap`, also `record` a `restart` row (re-arms the death rule after a person's restart) |
| any send or interrupt returning `not_found` | `ledger set <n> Session ""` (classified dead on the next wake) and the Note |
