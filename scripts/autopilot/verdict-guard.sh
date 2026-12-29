#!/usr/bin/env bash
# Decide merge-or-refuse for a PR from the ledger's recorded review verdicts.
#
# Usage: verdict-guard.sh <pr>        (run it from a clone of the repository)
# Reads the PR's head fresh from GitHub, finds the ledger of the PR's head branch and allows only
# when every required review's latest row is approved for that head, for a head that differs only
# in ledger files, or (carry-forward) for a head with the same net diff against the base (a replay or
# a conflict-free merge of main), recorded as a `verdict carried H -> P` PR comment, once per (H,P). Writes no file in the
# repository and never pushes.
#
# Last line, and exit code:
#   ALLOWED <pr> <head>                                                        0
#   CARRIED <pr> <H> <P>                                                       0  an approved verdict carried over a replay or clean main merge
#   UNGUARDED <pr> no ledger                                                   0  no flow ledger names the branch
#   VERDICT-REFUSED <pr> reviewed <H|none> current <P|unknown> re-review: <why> 7
set -uo pipefail
. "$(dirname "${BASH_SOURCE[0]}")/verdict-lib.sh"
trap vl_cleanup EXIT

pr="${1:?usage: verdict-guard.sh <pr>}"; pr="${pr#\#}"
refuse() { # refuse <reviewed> <current> <reason>
  echo "VERDICT-REFUSED $pr reviewed ${1:-none} current ${2:-unknown} re-review: $3"; exit 7
}

vl_read_pr "$pr"
case $? in
  0) ;;
  1) refuse none "" "PR head unreadable (gh failed)" ;;
  *) refuse none "" "PR head unreadable" ;;
esac
P="$VL_P"

vl_find_ledger "$VL_BRANCH"
case $? in
  0) ;;
  1) echo "UNGUARDED $pr no ledger"; exit 0 ;;
  *) refuse none "$P" "ledger unreadable" ;;
esac

# The carry comment, once per (H,P): read the PR's comments, post `verdict carried H -> P` if absent.
vg_post_carry() { # vg_post_carry <H> <P>
  local body
  body="$(gh pr view "$pr" --json comments -q '.comments[].body' 2>/dev/null)" || { VL_WHY="comments unreadable (gh failed)"; return 1; }
  if ! grep -qF -- "verdict carried $1 -> $2" <<<"$body"; then
    gh pr comment "$pr" --body "verdict carried $1 -> $2" >/dev/null 2>&1 || { VL_WHY="carry comment not posted (gh failed)"; return 1; }
  fi
}

vl_evaluate "$pr" "$P" "$VL_BRANCH" "$VL_BASE" "$VL_LEDGER" vg_post_carry || refuse "$VL_REVIEWED" "$P" "$VL_WHY"
if [ "$VL_SLUG" = carried ]; then echo "CARRIED $pr ${VL_CARRIED##* } $P"; else echo "ALLOWED $pr $P"; fi
