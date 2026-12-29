#!/usr/bin/env bash
# Will the merge guard allow this PR? Answers before the CI wait, from the same rules
# (scripts/autopilot/verdict-lib.sh, vl_evaluate) as scripts/autopilot/verdict-guard.sh.
#
# Usage: premerge-check.sh <unit> <pr>      (run it from a clone of the repository)
#   <unit>  a ledger path, or a worktree whose ledger ledger-of.sh resolves
#   <pr>    the PR number (a leading # is stripped)
#
# Reads the PR from GitHub once (vl_read_pr) and may `git fetch` the branch and base. Posts no comment, writes
# no file in the repository, pushes nothing. A clean replay or a conflict-free merge of main is
# `carried`: the guard posts the carry comment at merge time.
#
# Output: at most one detail line, then exactly one last line `reason=<slug>`. First failure wins.
#
#   Slug                   Exit  Condition
#   ok                     0     every required review approved for the head, or for a head that
#                                differs only in ledger files
#   carried                0     approved verdict over a replay or a conflict-free merge of main
#                                (detail: carried <H> -> <P>)
#   unguarded              0     no ledger names the branch and <unit> has no ledger
#   usage                  2     empty or missing argument, or a <unit> that does not exist
#   gh-failed              10    reading the PR fails, the head is not 40-hex, or the branch is empty
#   ledger-unreadable      11    the branch's ledger cannot be read
#   no-verdict             12    no reviews row names the PR, and no unlinked verdict
#   verdict-not-approved   13    a required review's latest round is not CLEAN or MINOR-ONLY
#   head-invalid           14    a required row has no valid head
#   head-unreachable       15    the reviewed or current head is missing after one fetch
#   verdict-stale          16    the code changed since the review (a conflict edit included), or no change
#   heads-incomparable     17    the heads cannot be compared, or the base is unreadable
#   ledger-invalid         18    `schema.sh validate ledger` fails outside the repairable set
#   ledger-repairable      19    the only invalid line is `invalid worktree_branch: missing`
#   pr-link-missing        20    no row names the PR, but a reviews scope names a milestone without
#                                `pr`, or `design` with no design entry in `prs`
#   ledger-mismatch        21    the <unit> ledger is not the ledger the guard picks for the branch
#
# Merge-time refusals (posting the carry comment, the wait-merge.sh wrapper) have no slug.
set -uo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
. "$here/verdict-lib.sh"
. "$here/ledger-of.sh"
trap vl_cleanup EXIT

answer() { # answer <slug> <exit> [<detail>]
  [ -z "${3:-}" ] || printf '%s\n' "$3"
  echo "reason=$1"; exit "$2"
}
usage="usage: premerge-check.sh <unit> <pr>  (<unit>: a ledger path or a worktree)"

# 1. Arguments.
unit="${1:-}"; pr="${2:-}"; pr="${pr#\#}"
[ -n "$unit" ] && [ -n "$pr" ] || answer usage 2 "$usage"

# 2. The unit's ledger, and its repository-relative path.
if [ -f "$unit" ]; then uledger="$unit"
elif [ -d "$unit" ]; then uledger="$(ledger_of "$unit")"
else answer usage 2 "$usage; no such file or directory: $unit"
fi
urel=""
if [ -n "$uledger" ]; then
  udir="$(cd "$(dirname "$uledger")" && pwd -P)"
  utop="$(git -C "$udir" rev-parse --show-toplevel 2>/dev/null)"
  [ -z "$utop" ] || utop="$(cd "$utop" 2>/dev/null && pwd -P)"
  urel="$udir/$(basename "$uledger")"; [ -z "$utop" ] || urel="${urel#"$utop"/}"
fi

# 3. The PR, read once.
vl_read_pr "$pr"
case $? in
  0) ;;
  1) answer gh-failed 10 "PR head unreadable (gh failed)" ;;
  *) answer gh-failed 10 "PR head unreadable" ;;
esac

# 4. The ledger the guard picks for the branch.
vl_find_ledger "$VL_BRANCH"
case $? in
  0) ledger="$VL_LEDGER"; grel="$VL_LEDGER_REL" ;;
  1) [ -n "$uledger" ] || answer unguarded 0; ledger="$uledger"; grel="" ;;
  *) answer ledger-unreadable 11 "ledger unreadable" ;;
esac

# 5. The ledger is schema-valid, or only missing what ledger-repair derives.
if ! errs="$("$here/schema.sh" validate ledger "$ledger" 2>&1)"; then
  first="$(grep -m1 '^invalid ' <<<"$errs")"; [ -n "$first" ] || first="$(head -1 <<<"$errs")"
  if [ -z "$(grep -v '^invalid worktree_branch: missing$' <<<"$errs" | grep .)" ]; then
    answer ledger-repairable 19 "$first"
  fi
  answer ledger-invalid 18 "$first"
fi

# 6. The unit's ledger is the guard's.
if [ -z "$grel" ]; then
  answer ledger-mismatch 21 "unit ledger $urel: no ledger names branch $VL_BRANCH"
elif [ "$urel" != "$grel" ]; then
  answer ledger-mismatch 21 "unit ledger ${urel:-none} is not the ledger of branch $VL_BRANCH, $grel"
fi

# 7. A verdict names the PR, or one is recorded without its PR link.
if [ -z "$(vl_required "$ledger" "$pr")" ]; then
  unlinked="$(vl_unlinked "$ledger" | tr '\n' ' ')"
  [ -z "$unlinked" ] || answer pr-link-missing 20 "verdict recorded for ${unlinked% } with no PR link"
  answer no-verdict 12 "no verdict recorded for this PR"
fi

# 8. The guard's decision, without the carry comment.
if vl_evaluate "$pr" "$VL_P" "$VL_BRANCH" "$VL_BASE" "$ledger"; then
  [ "$VL_SLUG" = carried ] && answer carried 0 "carried ${VL_CARRIED##* } -> $VL_P"
  answer ok 0
fi
case "$VL_SLUG" in
  no-verdict) code=12 ;;
  verdict-not-approved) code=13 ;;
  head-invalid) code=14 ;;
  head-unreachable) code=15 ;;
  verdict-stale) code=16 ;;
  heads-incomparable) code=17 ;;
  *) code=1 ;;
esac
answer "$VL_SLUG" "$code" "$VL_WHY"
