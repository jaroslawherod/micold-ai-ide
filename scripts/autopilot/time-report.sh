#!/usr/bin/env bash
# Sum the wall time rows (`phase_times`) of YAML autopilot ledgers per phase, kind and flow, name the
# three largest sinks, the slowest phase and the CI wait (#2558).
#   scripts/autopilot/time-report.sh [<ledger|dir>...]       (default: specs/)
#   scripts/autopilot/time-report.sh --done-line <ledger>    the `Wall:` line for a done message
set -euo pipefail
exec python3 -I "$(dirname "${BASH_SOURCE[0]}")/time_report.py" "$@"
