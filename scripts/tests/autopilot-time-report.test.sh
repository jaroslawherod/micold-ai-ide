#!/usr/bin/env bash
# scripts/autopilot/time-report.sh (#2558) over two YAML fixture ledgers (golden file) and the done line.
set -uo pipefail
ROOT="$(git rev-parse --show-toplevel)"
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
fail=0
ok() { if [ "$2" = "$3" ]; then echo "ok   $1"; else echo "FAIL $1: want [$3] got [$2]"; fail=1; fi; }
FX="$ROOT/scripts/tests/fixtures/time-report"
R="$ROOT/scripts/autopilot/time-report.sh"

"$R" "$FX" >"$tmp/out.md"
if diff -u "$FX/report.golden.md" "$tmp/out.md"; then echo "ok   golden report"; else echo "FAIL golden report"; fail=1; fi
ok "done line" "$("$R" --done-line "$FX/a.autopilot.yml")" "Wall: #101 flow=chore wall_s=3300 ci=1800 review=300 work=1200"
ok "the fixture ledger validates" "$("$ROOT/scripts/autopilot/schema.sh" validate ledger "$FX/a.autopilot.yml" 2>&1 | grep -c 'phase_times')" "0"
exit $fail
