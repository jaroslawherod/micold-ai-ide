#!/usr/bin/env bash
# Drives scripts/premerge-check.sh against throwaway repositories (#2673): one case per slug of
# specs/2673-premerge-check/contracts/premerge-check.md, the static case that the check keeps no copy
# of the verdict rules, and parity with verdict-guard.sh. `gh` is the stub of verdict-fixtures.sh.

set -uo pipefail

. "$(git rev-parse --show-toplevel)/scripts/tests/lib/verdict-fixtures.sh"  # ROOT, S, tmp, check, gh, new_repo, record, commit_all, move_base, comments
L=specs/042-x/autopilot.yml

# pc <unit> <pr>: the check's output; then, when it left a side effect (a dirty tree, a push, a PR
# comment), a line naming it; else `last: <its last line>`. Exits with the check's code.
pc() {
  local before after out code fx=0
  before="$(git ls-remote origin 2>/dev/null)"
  out="$("$ROOT/scripts/premerge-check.sh" "$@" 2>&1)"; code=$?
  after="$(git ls-remote origin 2>/dev/null)"
  printf '%s\n' "$out"
  [ -z "$(git status --porcelain 2>/dev/null)" ] || { echo "SIDE EFFECT: dirty tree"; fx=1; }
  [ "$before" = "$after" ] || { echo "SIDE EFFECT: pushed"; fx=1; }
  [ "$(comments)" = 0 ] || { echo "SIDE EFFECT: commented"; fx=1; }
  [ "$fx" = 1 ] || echo "last: ${out##*$'\n'}"
  return "$code"
}
# agree <unit> <pr>: the check passes iff the guard allows (SC-002). Runs the check first: the guard
# may post the carry comment.
agree() {
  local c g
  "$ROOT/scripts/premerge-check.sh" "$1" "$2" >/dev/null 2>&1; c=$?
  g="$("$S/verdict-guard.sh" "$2" 2>&1 | tail -1)"
  case "$g" in ALLOWED*|CARRIED*|UNGUARDED*) g=0 ;; *) g=1 ;; esac
  if { [ "$c" = 0 ] && [ "$g" = 0 ]; } || { [ "$c" != 0 ] && [ "$g" = 1 ]; }; then echo agree; else echo "disagree: check exit $c, guard ${g/1/refused}"; fi
}
# A repo whose ledger passes `schema.sh validate ledger`, with an approved verdict for PR 8's head.
setup() { # sets d, H, P0
  d="$(new_repo valid)"; cd "$d/wt"; export GH_FIXTURES="$d/fx"; H="$(head_of)"
  record >/dev/null; commit_all ledger; P0="$(head_of)"; pr_json "$d/fx" 8 "$P0"
}
bare() { d="$(new_repo valid)"; cd "$d/wt"; export GH_FIXTURES="$d/fx"; pr_json "$d/fx" 8 "$(head_of)"; }

# --- passing slugs ---------------------------------------------------------------------------------
setup
check "ok: the verdict's head is the PR head" 0 '^last: reason=ok$' pc "$L" 8
check "ok: <unit> as a worktree directory resolves through ledger-of.sh" 0 '^last: reason=ok$' pc "$d/wt" 8
check "ok: a leading # on the PR number is stripped" 0 '^last: reason=ok$' pc "$L" '#8'
timed() { local t=$SECONDS; pc "$@" >/dev/null; [ $((SECONDS - t)) -lt 30 ] && echo fast; }
check "ok: a local-heads run ends under 30 s (SC-003)" 0 '^fast$' timed "$L" 8
check "parity: ok" 0 '^agree$' agree "$L" 8

setup; echo "# x" >> "$L"; commit_all "ledger only"; pr_json "$d/fx" 8 "$(head_of)"
check "ok: a ledger-only difference passes" 0 '^last: reason=ok$' pc "$L" 8
check "parity: ledger-only difference" 0 '^agree$' agree "$L" 8

setup; move_base; P1="$(head_of)"; pr_json "$d/fx" 8 "$P1"
check "carried: a clean replay passes, no comment posted (FR-006)" 0 '^last: reason=carried$' pc "$L" 8
check "carried: the detail line names both heads" 0 "^carried $H -> $P1$" pc "$L" 8
check "parity: carried" 0 '^agree$' agree "$L" 8

bare; git switch -q -c other; git push -q origin other; pr_json "$d/fx" 8 "$(head_of)" other
check "unguarded: no ledger names the branch and <unit> has none" 0 '^last: reason=unguarded$' pc "$d/wt" 8
check "parity: unguarded" 0 '^agree$' agree "$d/wt" 8

# --- failure slugs ---------------------------------------------------------------------------------
setup
check "usage: no argument" 2 '^last: reason=usage$' pc
check "usage: no PR" 2 '^last: reason=usage$' pc "$L"
check "usage: an empty PR" 2 '^last: reason=usage$' pc "$L" ""
check "usage: a <unit> that does not exist" 2 '^last: reason=usage$' pc nope.yml 8
check "gh-failed: gh pr view fails" 10 '^last: reason=gh-failed$' pc "$L" 99
pr_json "$d/fx" 8 not-a-sha
check "gh-failed: the head is not a SHA" 10 '^last: reason=gh-failed$' pc "$L" 8

setup; git switch -q main; git remote set-url origin "$d/missing.git"
check "ledger-unreadable: the branch's ledger cannot be fetched" 11 '^last: reason=ledger-unreadable$' pc "$d/wt" 8

bare
check "no-verdict: no reviews row names the PR" 12 '^last: reason=no-verdict$' pc "$L" 8
check "parity: no-verdict" 0 '^agree$' agree "$L" 8

bare; record "Review B M1" 1 8 "$(head_of)" CHANGES >/dev/null; commit_all ledger; pr_json "$d/fx" 8 "$(head_of)"
check "verdict-not-approved: the latest round is CHANGES" 13 '^last: reason=verdict-not-approved$' pc "$L" 8
check "parity: CHANGES" 0 '^agree$' agree "$L" 8
bare; record "Review B M1" 1 8 "$(head_of)" pending >/dev/null; commit_all ledger; pr_json "$d/fx" 8 "$(head_of)"
check "verdict-not-approved: the latest round is pending" 13 '^last: reason=verdict-not-approved$' pc "$L" 8
check "parity: pending" 0 '^agree$' agree "$L" 8

# A short SHA passes the schema (7 to 40 hex) but is no valid head for the guard.
bare; record >/dev/null; sed -i -E 's/^(    head: )([0-9a-f]{7})[0-9a-f]+$/\1\2/' "$L"; commit_all ledger; pr_json "$d/fx" 8 "$(head_of)"
check "head-invalid: the row's head is not 40 hex" 14 '^last: reason=head-invalid$' pc "$L" 8
check "parity: head-invalid" 0 '^agree$' agree "$L" 8

bare; record "Review B M1" 1 8 "$(printf '%040d' 1)" CLEAN >/dev/null; commit_all ledger; pr_json "$d/fx" 8 "$(head_of)"
check "head-unreachable: the reviewed head is not in the repository" 15 '^last: reason=head-unreachable$' pc "$L" 8
check "parity: head-unreachable" 0 '^agree$' agree "$L" 8

setup; echo more > code.txt; commit_all "change code"; pr_json "$d/fx" 8 "$(head_of)"
check "verdict-stale: code changed since the review" 16 '^last: reason=verdict-stale$' pc "$L" 8
check "verdict-stale: the detail line is the guard's re-review text" 16 '^Review B M1 round 1: head changed since the review$' pc "$L" 8
check "parity: verdict-stale" 0 '^agree$' agree "$L" 8

setup; move_base; pr_json "$d/fx" 8 "$(head_of)"; sed -i 's/"baseRefName":"main"/"baseRefName":"no-such-base"/' "$d/fx/pr-8.json"
check "heads-incomparable: the base cannot be fetched" 17 '^last: reason=heads-incomparable$' pc "$L" 8
check "parity: heads-incomparable" 0 '^agree$' agree "$L" 8

setup; sed -i 's/^effort: high$/effort: bogus/' "$L"; commit_all invalid; pr_json "$d/fx" 8 "$(head_of)"
check "ledger-invalid: a field outside the repairable set" 18 '^last: reason=ledger-invalid$' pc "$L" 8
check "ledger-invalid: the detail line names the field" 18 '^invalid effort: ' pc "$L" 8

setup; sed -i '/^worktree_branch: /d' "$L"; commit_all repairable; pr_json "$d/fx" 8 "$(head_of)"
check "ledger-repairable: only worktree_branch is missing" 19 '^last: reason=ledger-repairable$' pc "$L" 8
check "ledger-repairable: the detail line is that field" 19 '^invalid worktree_branch: missing$' pc "$L" 8

bare; sed -i '/^    pr: 8$/d' "$L"; record "Review B M1" 1 M1 "$(head_of)" CLEAN >/dev/null; commit_all unlinked; pr_json "$d/fx" 8 "$(head_of)"
check "pr-link-missing: a verdict for a milestone with no pr" 20 '^last: reason=pr-link-missing$' pc "$L" 8
check "pr-link-missing: the detail line names the scope" 20 'M1' pc "$L" 8
check "parity: pr-link-missing" 0 '^agree$' agree "$L" 8

setup; mkdir -p specs/043-y; write_ledger specs/043-y/autopilot.yml wt2 valid; commit_all second
check "ledger-mismatch: <unit> is another ledger than the guard's" 21 '^last: reason=ledger-mismatch$' pc specs/043-y/autopilot.yml 8
check "ledger-mismatch: the detail line names both paths" 21 'specs/043-y/autopilot.yml.*specs/042-x/autopilot.yml' pc specs/043-y/autopilot.yml 8
git push -q origin wt:other; pr_json "$d/fx" 8 "$(head_of)" other
check "ledger-mismatch: <unit> has a ledger, the branch has none" 21 '^last: reason=ledger-mismatch$' pc "$L" 8

# Parity (US3-1, SC-002) runs beside the fixtures above. Not compared, by design: ledger-invalid and
# ledger-repairable (the check is stricter on a schema-invalid ledger), ledger-mismatch (the inputs
# differ, never a pass), gh-failed (gh does not answer), and C10/C11 (merge time only).

# --- static (US3-2): the check decides through vl_evaluate, reads the PR only through vl_read_pr ---
cd "$ROOT"
check "check keeps no copy of the verdict rules" 0 '^none$' bash -c '[ -f "$0" ] && ! grep -nwE "vl_(approved|is_sha|identity|ledger_diff)" "$0" && echo none' scripts/premerge-check.sh
check "check reads the PR through vl_read_pr and decides through vl_evaluate" 0 '^ok$' bash -c 'grep -qw vl_read_pr "$0" && grep -qw vl_evaluate "$0" && ! grep -q "gh pr view" "$0" && echo ok' scripts/premerge-check.sh

echo "premerge-check.test.sh: $cases cases, $failures failed"
[ "$failures" -eq 0 ]
