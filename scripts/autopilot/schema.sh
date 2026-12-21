#!/usr/bin/env bash
# The autopilot formats' one validator and generator (#2484). Stdlib python3 only.
#   schema.sh validate <kind> <file|->   valid, or `invalid <field>: <why>` lines (exit 1)
#   schema.sh new <kind> [key=value ...] a valid document from the schema's examples
#   schema.sh receive <file|->           validate a received message; a fault prints `A <unit>: invalid <field>`
#   schema.sh set <ledger> <key> <value> | link-pr <ledger> <pr> <milestone-id|design>   (ledger-repair.sh)
#   schema.sh doc <kind> | render <kind> <file|-> | fields <kind> | kinds | json <file|-> | drift [--fix]
# Schemas: .claude/skills/speckit-autopilot/schemas/*.yml, shared by the coordinator skill.
exec python3 -B "$(dirname "$0")/schema.py" "$@"
