#!/usr/bin/env bash
# Doc check for docs/development/shared-build.md (feature 2383, FR-008, FR-009, SC-005): the
# measured peak RSS of the three build commands, the linker and debuginfo decision with a number,
# the sizing table and the host/ops example units must stay in the document.

set -uo pipefail

ROOT="$(git rev-parse --show-toplevel)"
DOC="$ROOT/docs/development/shared-build.md"

failures=0
cases=0
check() { # <name> <grep -E pattern>
  cases=$((cases + 1))
  if grep -Eq -- "$2" "$DOC"; then printf 'ok    %s\n' "$1"; else printf 'FAIL  %s\n      no line matches: %s\n' "$1" "$2"; failures=$((failures + 1)); fi
}

# A measured row: | `command` | <MiB> MiB | YYYY-MM-DD | host | `how it was measured` |
row() { printf '^\\| `%s` \\| [0-9]+ MiB[^|]*\\| 20[0-9]{2}-[0-9]{2}-[0-9]{2} \\| [^|]+\\| [^|]*python3 peak.py[^|]*\\|' "$1"; }

check "peak RSS row: mise run check" "$(row 'mise run check')"
check "peak RSS row: mise run test-core" "$(row 'mise run test-core')"
check "peak RSS row: mise run gate" "$(row 'mise run gate')"
check "linker peak with a number" '[Ll]inker peak[^|]*[0-9]+ MiB'
check "debuginfo decision with a number" 'line-tables-only[^|]*[0-9]+ MiB'
check "lld decision recorded" '(rust-lld|mold)[^.]*(kept|chosen|already|decision)'
check "sizing table header" '^\| Host memory \| .*[Cc]oncurrent units'
check "sizing table has a 6 GiB row" '^\| 6 GiB \|'
check "ops: MemoryHigh example" '^MemoryHigh='
check "ops: MemoryMax example" '^MemoryMax='
check "ops: OOMScoreAdjust example" '^OOMScoreAdjust=-?[0-9]+'
check "ops: build sub-cgroup example" 'memory\.max'

printf '\n%d case(s), %d failure(s)\n' "$cases" "$failures"
[ "$failures" -eq 0 ]
