#!/usr/bin/env bash
# record-verdict.sh's MINOR-ONLY rule (#2725): with `--files`, the fix since the snapshot's reviewed
# head may touch only the files the findings name.
set -uo pipefail

. "$(git rev-parse --show-toplevel)/scripts/tests/lib/verdict-fixtures.sh"  # ROOT, S, tmp, check, new_repo, head_of, commit_all

L=specs/042-x/autopilot.yml
# setup: a repository with two reviewed files; sets d, R (the reviewed head), SNAP
setup() {
  d="$(new_repo)"; cd "$d/wt"
  echo a > a.txt; echo b > b.txt; commit_all reviewed; R="$(head_of)"; SNAP="0123456789012345678901234567890123456789:$R"
}
rv() { "$S/record-verdict.sh" "$L" "Review B M1" 1 8 "$SNAP" "$(head_of)" "$@"; }
rows() { grep -c 'review: Review B M1' "$L" || true; }

setup; echo fix >> a.txt; echo fix >> b.txt; commit_all fix
check "MINOR-ONLY: a fix of the named files is recorded" 0 '' rv MINOR-ONLY --files a.txt,b.txt
check "MINOR-ONLY: the row is in the ledger" 0 '^1$' rows

setup; echo fix >> a.txt; echo fix >> b.txt; commit_all fix
check "MINOR-ONLY: a fix touching another file exits 2 naming it" 2 'b\.txt' rv MINOR-ONLY --files a.txt
check "MINOR-ONLY: a refused verdict writes no row" 0 '^0$' rows

setup; git mv b.txt c.txt; commit_all rename
check "MINOR-ONLY: a rename of a named file to an unnamed one is refused" 2 'c\.txt' rv MINOR-ONLY --files b.txt

setup; echo "# x" >> "$L"; commit_all ledger; echo fix >> a.txt; commit_all fix
check "MINOR-ONLY: ledger files between the heads do not count" 0 '' rv MINOR-ONLY --files a.txt

setup
check "MINOR-ONLY: no fix at all is recorded" 0 '' rv MINOR-ONLY --files a.txt

setup; echo fix >> b.txt; commit_all fix
check "CHANGES is recorded as today" 0 '' rv "CHANGES: 1 MAJOR"
check "--files is refused for a verdict other than MINOR-ONLY" 2 'MINOR-ONLY' rv CHANGES --files b.txt
check "MINOR-ONLY without --files is recorded as today" 0 '' rv MINOR-ONLY

setup
check "--files needs a list" 2 'usage' rv MINOR-ONLY --files
SNAP=snap
check "--files needs a <tree>:<head> snapshot" 2 'snapshot' rv MINOR-ONLY --files a.txt
SNAP="x:$(printf '%040d' 1)"
check "--files refuses an unknown reviewed head" 2 'cannot' rv MINOR-ONLY --files a.txt

echo "record-verdict.test.sh: $cases cases, $failures failed"
[ "$failures" -eq 0 ]
