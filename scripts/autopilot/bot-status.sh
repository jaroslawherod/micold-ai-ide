#!/usr/bin/env bash
# The orchestrator bot's one status form (#2484): six sections in a fixed order, `none` when empty,
# rendered from the bot ledger and the live state. Print it as the last output of every tick and
# as the reply to a status question; never compose it freehand.
#   bot-status.sh --ledger .orchestrator/<bot>.yml [--live <live.json>] [--now <time>] [--yaml]
exec python3 -B "$(dirname "$0")/bot_status.py" "$@"
