#!/usr/bin/env bash
# The registry of the one kind e2e (scripts/e2e-inventory.txt, #2657 FR-014..FR-017, contracts/e2e-inventory.md) against the
# shard scripts, the CI matrix and the spec's inventory. No cluster. `verify <root>` prints one line per breach and returns
# non-zero on any; the cases run it on the repository and on temporary copies with one breakage each, which must fail.
# A row left in the shard `pending-M2` (M2 of #2657 is built) is a breach.

set -uo pipefail
ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
SPEC=specs/2657-local-stack-prod-chart/spec.md
failures=0
fail() { printf 'FAIL  %s\n' "$1"; failures=$((failures + 1)); }
pass() { printf 'ok    %s\n' "$1"; }

# shard_script <shard>: the script that runs it.
shard_script() { case "$1" in prod) echo scripts/e2e-kind-prod.sh ;; local) echo scripts/e2e-kind-local.sh ;; *) echo "scripts/e2e-kind-$1.sh" ;; esac; }

# spec_rows <root>: the IDs of the spec's inventory rows.
spec_rows() {
  local spec="$1/$SPEC"
  grep -oE '^- \*\*[SLPM][0-9]+\*\*' "$spec" | grep -oE '[SLPM][0-9]+'
  grep -q '^- \*\*B1 to B3\*\*' "$spec" && printf 'B1\nB2\nB3\n'
}

verify() {
  local root="$1" reg="$1/scripts/e2e-inventory.txt" bad=0 id shard desc script matrix s
  [ -f "$reg" ] || { echo "no registry $reg"; return 1; }
  # A row is in one shard and the shard is written once.
  while IFS='|' read -r id shard desc; do
    [ -n "$id" ] || continue
    [ -n "$shard" ] || { echo "row $id has no shard"; bad=1; }
    [ "$(grep -c "^$id|" "$reg")" = 1 ] || { echo "row $id is registered more than once"; bad=1; }
    case "$shard" in pending-M2) echo "row $id is still pending M2"; bad=1; continue ;; esac
    script="$(shard_script "$shard")"
    [ -f "$root/$script" ] || { echo "row $id: shard $shard has no script $script"; bad=1; continue; }
    grep -qE "(run_check|check_ok|check_skip|check_fail|check_row)[[:space:]]+\"?$id\\b" "$root/$script" || { echo "row $id has no check call in $script"; bad=1; }
  done < <(grep -v '^#' "$reg")
  # The matrix and the registry list the same shards (pending rows aside).
  matrix="$(awk '/^  kube-prod-e2e:/ {f=1; next} f && /^  [a-z]/ {f=0} f' "$root/.github/workflows/ci.yml" | grep -oE 'shard: \[[^]]*\]' | head -n 1 | sed 's/shard: \[//; s/\]//; s/,/ /g')"
  for s in $matrix; do
    grep -qE "^[A-Z][0-9]+\|$s\|" "$reg" || { echo "matrix shard $s has no registry row"; bad=1; }
  done
  for s in $(grep -v '^#' "$reg" | cut -d'|' -f2 | sort -u | grep -v '^pending-M2$' || true); do
    case " $matrix " in *" $s "*) ;; *) echo "registry shard $s is not in the matrix"; bad=1 ;; esac
  done
  # The old job and its script are gone.
  grep -q '^  local-stack-kind:' "$root/.github/workflows/ci.yml" && { echo "local-stack-kind is still a job of ci.yml"; bad=1; }
  [ ! -e "$root/scripts/local-stack-kind-live.sh" ] || { echo "scripts/local-stack-kind-live.sh still exists"; bad=1; }
  # Every spec row is in the registry.
  while read -r id; do
    grep -q "^$id|" "$reg" || { echo "spec row $id is missing from the registry"; bad=1; }
  done < <(spec_rows "$root")
  return "$bad"
}

# copy_tree <dest>: the files verify reads.
copy_tree() {
  local d="$1" f
  for f in scripts/e2e-inventory.txt scripts/e2e-kind-prod.sh scripts/e2e-kind-local.sh scripts/e2e-kind-upgrade.sh .github/workflows/ci.yml "$SPEC"; do
    mkdir -p "$d/$(dirname "$f")"
    [ ! -e "$ROOT/$f" ] || cp "$ROOT/$f" "$d/$f"
  done
}

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

if out="$(verify "$ROOT")"; then pass "the repository's registry, scripts, matrix and spec agree"; else fail "the repository: $out"; fi

# expect_breach <name> <pattern>: verify on the copy must fail and name the pattern.
expect_breach() {
  local out
  if out="$(verify "$tmp/t")"; then fail "$1: passed"; elif grep -q -- "$2" <<<"$out"; then pass "$1"; else fail "$1: $out"; fi
  rm -rf "$tmp/t"
}
mk() { mkdir "$tmp/t"; copy_tree "$tmp/t"; }

mk; sed -i '0,/^\(L03\)|/s//\1|/; s/check_ok L03\b/check_ok X03/; s/run_check L03\b/run_check X03/; s/check_row L03\b/check_row X03/' "$tmp/t/scripts/e2e-kind-local.sh"
expect_breach "a row without a check call fails" "row L03 has no check call"
mk; printf 'L03|prod|duplicate\n' >>"$tmp/t/scripts/e2e-inventory.txt"
expect_breach "a row in two shards fails" "row L03 is registered more than once"
mk; sed -i 's/^L03|local|/L03||/' "$tmp/t/scripts/e2e-inventory.txt"
expect_breach "a row in no shard fails" "row L03 has no shard"
mk; sed -i 's/shard: \[prod, local, upgrade\]/shard: [prod, local, upgrade, extra]/' "$tmp/t/.github/workflows/ci.yml"
expect_breach "a matrix shard without rows fails" "matrix shard extra has no registry row"
mk; sed -i 's/shard: \[prod, local, upgrade\]/shard: [prod, upgrade]/' "$tmp/t/.github/workflows/ci.yml"
expect_breach "a registry shard missing from the matrix fails" "registry shard local is not in the matrix"
mk; printf '  local-stack-kind:\n    runs-on: x\n' >>"$tmp/t/.github/workflows/ci.yml"
expect_breach "local-stack-kind still a job fails" "local-stack-kind is still a job"
mk; sed -i '/^P4|/d' "$tmp/t/scripts/e2e-inventory.txt"
expect_breach "a spec row missing from the registry fails" "spec row P4 is missing"
mk; sed -i '/^M5|/d' "$tmp/t/scripts/e2e-inventory.txt"
expect_breach "a spec row M5 missing from the registry fails" "spec row M5 is missing"
mk; sed -i 's/^M7|upgrade|/M7|pending-M2|/' "$tmp/t/scripts/e2e-inventory.txt"
expect_breach "a row still pending M2 fails" "row M7 is still pending M2"
mk; sed -i 's/run_check M4 /run_check X4 /' "$tmp/t/scripts/e2e-kind-upgrade.sh"
expect_breach "an upgrade row without a check call fails" "row M4 has no check call"

exit "$failures"
