#!/usr/bin/env bash
# Sum the token rows of autopilot ledgers into one fixed-form table: by flow, phase, model, issue
# and week, with top costs, the cache-read ratio, outliers and optimization hints.
#   scripts/autopilot/token-report.sh [--done <file|->]... [<ledger|dir>...]   (default: specs/)
# A ledger that cannot be read is skipped with a warning naming it.
# --done reads `Tokens:` lines for runs whose ledger is gone: a bot ledger (.orchestrator/<bot>.yml, its
# `done` events) or text (`gh issue view <n> --comments`). The ledger rows are written by `scripts/autopilot/autopilot-tokens.py --ledger`.
set -euo pipefail
exec python3 -I "$(dirname "${BASH_SOURCE[0]}")/autopilot-tokens.py" --report "$@"
