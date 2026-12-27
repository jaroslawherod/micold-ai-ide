#!/usr/bin/env bash
# The coordinator's bot ledger `.orchestrator/<bot>.yml` (#2632), read and written only through these
# commands (the queue order through queue.sh):
#   bot-ledger.sh select [<bot>]                 the ledger to resume: latest last_tick, or <bot>
#   bot-ledger.sh owner <bot> --live-sessions "<id ...>" --me <id>   OWN, FREE (records me) or HELD <id>
#   bot-ledger.sh restarts <bot> <unit>          how many restart events the unit has
#   bot-ledger.sh row <bot> <unit> <field>=<value> ...   set fields of one row (not unit, not queue)
#   bot-ledger.sh event <bot> <event> <unit> [--at <iso>] [--text <t>] [--pr <n>] [--cause <c>] [--done <file>]
#                                                append an event; --cause names why a unit failed or stopped (enum
#                                                `cause`), --done copies the Tokens and Wall lines of a `done` or `plan-done` message
#   bot-ledger.sh note <bot> <text>              append a dated note
#   bot-ledger.sh tick <bot> [<iso>]             set last_tick (default now, UTC)
# <bot> is a bot name (file .orchestrator/<bot>.yml under $ORCHESTRATOR_DIR, default `.orchestrator`) or a path.
# Every write takes `<ledger>.lock`, validates `bot-ledger` before and after and replaces the file
# atomically. Exit 1: refused (`refused: <why>` on stderr, no file changed); exit 2: usage.
exec python3 -B "$(dirname "$0")/bot_ledger.py" "$@"
