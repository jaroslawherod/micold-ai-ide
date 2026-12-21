#!/usr/bin/env bash
# ledger-repair.sh <ledger> <pr>: repair the two ledger gaps premerge-check.sh reports as
# `ledger-repairable` and `pr-link-missing`, only where the value is derivable without guessing
# (FR-008 of #2673, plan D3). Writes through `schema.sh set` and `schema.sh link-pr`.
#
#   worktree_branch missing or empty  set to `git branch --show-current` of the ledger's worktree;
#                                     a detached head is not derivable
#   the PR not linked to a reviewed   derivable only when `gh pr list --head <branch> --state open`
#   scope (vl_unlinked)               is exactly <pr>, no prs[] or milestones[] entry in state open,
#                                     in-review or ci names another PR, and exactly one target fits:
#                                     a reviewed (vl_unlinked) milestone in open, in-review or ci with
#                                     no `pr` (gets `pr`),
#                                     or `design` with no design entry in prs (appends one)
#
# Never edits `reviews`, never writes a verdict or a head. Everything is decided before the first
# write: a gap that is not derivable writes nothing.
#
# Exit codes:
#   0  repaired: one `repaired <field>=<value>` line per write; `schema.sh validate ledger` passes
#   2  usage
#   3  `not derivable: <why>`, file unchanged (also when nothing is missing)
#   4  the repaired ledger does not validate: its `invalid …` lines, file restored

set -uo pipefail
S="$(cd "$(dirname "$0")" && pwd)"
. "$S/verdict-lib.sh"

ledger="${1:-}"; pr="${2:-}"; pr="${pr#\#}"
if [ -z "$ledger" ] || [ ! -f "$ledger" ] || ! [[ "$pr" =~ ^[0-9]+$ ]]; then
  echo "usage: ledger-repair.sh <ledger> <pr>" >&2; exit 2
fi
no() { echo "not derivable: $*"; exit 3; }

json="$(vl_json "$ledger" 2>/dev/null)" || no "the ledger does not parse"
branch="$(git -C "$(dirname "$ledger")" branch --show-current 2>/dev/null)"

set_branch=""
if [ -z "$(jq -r '.worktree_branch // empty' <<<"$json")" ]; then
  [ -n "$branch" ] || no "worktree_branch is missing and the ledger's worktree has a detached head"
  set_branch="$branch"
fi

target=""
unlinked="$(vl_unlinked "$ledger")"
if [ -n "$unlinked" ]; then
  [ -n "$branch" ] || no "the PR link is missing and the ledger's worktree has a detached head"
  open="$(gh pr list --head "$branch" --state open --json number -q '.[].number' 2>/dev/null)" \
    || no "gh pr list failed"
  [ "$open" = "$pr" ] || no "the open PRs of $branch are '$(echo $open)', not only #$pr"
  other="$(jq -r --argjson p "$pr" '[.prs[]?, .milestones[]? | select((.state // "") | test("^(open|in-review|ci)$"))
    | .pr // empty | select(. != $p)] | unique | map("#\(.)") | join(" ")' <<<"$json")"
  [ -z "$other" ] || no "another PR is open in the ledger: $other"
  # Only a scope vl_unlinked reported (a reviewed one) is a target, never an unreviewed milestone.
  cands="$(jq -r --arg u "$unlinked" '($u | split("\n")) as $u | [.milestones[]?
    | select(.id as $i | $u | index([$i])) | select((.state // "") | test("^(open|in-review|ci)$")) | .id] | .[]' <<<"$json")"
  grep -qx design <<<"$unlinked" && cands="${cands:+$cands$'\n'}design"
  [ -n "$cands" ] || no "no reviewed milestone in open, in-review or ci without a pr, and no unlinked design review"
  [ "$(wc -l <<<"$cands")" -eq 1 ] || no "several targets fit: $(echo $cands)"
  target="$cands"
fi

[ -n "$set_branch$target" ] || no "nothing to repair"

backup="$(mktemp)"; trap 'rm -f "$backup"' EXIT
cp "$ledger" "$backup"
restore() { cp "$backup" "$ledger"; echo "ledger-repair.sh: $1; the ledger is restored" >&2; exit 4; }
done_lines=()
if [ -n "$set_branch" ]; then
  "$S/schema.sh" set "$ledger" worktree_branch "$set_branch" || restore "schema.sh set failed"
  done_lines+=("repaired worktree_branch=$set_branch")
fi
if [ -n "$target" ]; then
  "$S/schema.sh" link-pr "$ledger" "$pr" "$target" || restore "schema.sh link-pr failed"
  if [ "$target" = design ]; then done_lines+=("repaired prs.design=$pr"); else done_lines+=("repaired milestones.$target.pr=$pr"); fi
fi
if ! out="$("$S/schema.sh" validate ledger "$ledger")"; then
  printf '%s\n' "$out"; restore "the repaired ledger does not validate"
fi
printf '%s\n' "${done_lines[@]}"
