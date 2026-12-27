#!/usr/bin/env bash
# The coordinator's one status form (#2484): six sections in a fixed order, `none` when empty,
# rendered from the bot ledger and the live state. Print it as the last output of every tick and
# as the reply to a status question; never compose it freehand.
#   bot-status.sh --ledger .orchestrator/<bot>.yml [--live <live.json>] [--now <time>] [--yaml]
#   bot-status.sh --failures --ledger .orchestrator/<bot>.yml [--since <YYYY-MM-DD>]
#       the ledger's events per failure cause and ISO week (#2724): an event's `cause`, else keywords of its text (never for a
#       started, merged, done, answered or deleted event)
exec python3 -B "$(dirname "$0")/bot_status.py" "$@"
