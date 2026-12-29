#!/usr/bin/env bash
# Append a verdict row to a ledger's `reviews` list, bound to the head it covered.
#
# Usage: record-verdict.sh <ledger> <review> <round> <scope> <snapshot> <head> <verdict> [--files <f1,f2>]
#   scope    a PR number, a milestone ID (M2) or `design`
#   head     the full 40-hex commit the reviewer covered (`git rev-parse HEAD`, fixes committed)
#   verdict  CLEAN, MINOR-ONLY, CHANGES or pending; free text may follow
#   --files  only with MINOR-ONLY: the files the findings name, repository-relative. The fix from the
#            snapshot's reviewed head (<tree>:<head>) to <head> may touch no other file, ledger files aside.
# The row goes into the YAML ledger's `reviews:` list through `schema.sh review-add`.
# Exit 0 on success, 2 with a message on bad input.
set -uo pipefail
. "$(dirname "${BASH_SOURCE[0]}")/verdict-lib.sh"

die() { echo "record-verdict: $*" >&2; exit 2; }
usage="usage: record-verdict.sh <ledger> <review> <round> <scope> <snapshot> <head> <verdict> [--files <f1,f2>]"
files=""
if [ $# -eq 9 ] && [ "$8" = --files ] && [ -n "$9" ]; then files="$9"; set -- "${@:1:7}"; fi
[ $# -eq 7 ] || die "$usage"
ledger="$1" review="$2" round="$3" scope="$4" snapshot="$5" head="$6" verdict="$7"
# A cell holds one line without `|`.
cell() { local v="${1//|//}"; v="${v//$'\n'/ }"; printf '%s' "${v//$'\r'/ }"; }
review="$(cell "$review")" scope="$(cell "$scope")" snapshot="$(cell "$snapshot")" verdict="$(cell "$verdict")"

vl_is_sha "$head" || die "head must be 40 hex characters, got '$head'"
vl_vocab_ok "$verdict" || die "verdict must start with CLEAN, MINOR-ONLY, CHANGES or pending, got '$verdict'"
[[ "$round" =~ ^[0-9]+$ ]] || die "round must be an integer, got '$round'"
[ -f "$ledger" ] || die "no ledger at $ledger"
if [ -n "$files" ]; then
  [ "$(vl_first_word "$verdict")" = MINOR-ONLY ] || die "--files goes with a MINOR-ONLY verdict only, got '$verdict'"
  reviewed="${snapshot#*:}"
  vl_is_sha "$reviewed" || die "--files needs a <tree>:<head> snapshot (review-snapshot.sh), got '$snapshot'"
  ex=()
  for p in "${LEDGER_PATHSPECS[@]}"; do ex+=(":(top,exclude,glob)${p#:(glob)}"); done
  repo="$(cd "$(dirname "$ledger")" && pwd)"
  changed="$(git -C "$repo" -c core.quotePath=false diff --name-only --no-renames "$reviewed" "$head" -- ':(top)' "${ex[@]}")" ||
    die "cannot diff the reviewed head $reviewed and the head $head"
  while IFS= read -r f; do
    [ -z "$f" ] || [[ ",$files," == *",$f,"* ]] || die "the fix touches $f, which no finding names: re-review it"
  done <<<"$changed"
fi
"$(dirname "${BASH_SOURCE[0]}")/schema.sh" review-add "$ledger" "$review" "$round" "$scope" "$snapshot" "$head" "$verdict" || die "cannot append to $ledger"
