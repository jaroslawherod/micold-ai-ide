#!/usr/bin/env bash
# Sourced by record-verdict.sh, verdict-guard.sh and premerge-check.sh: the ledger's *Review rounds*
# table and the verdict rules they share, once. bash 3.2, no GNU-only flags.
#
#   vl_vocab_ok <verdict>        first word is CLEAN, MINOR-ONLY, CHANGES or pending
#   vl_approved <verdict>        first word is CLEAN or MINOR-ONLY
#   vl_is_sha <s>                40 lowercase hex characters
#   vl_rounds <ledger>           TSV rows: review round scope head verdict (columns found by name)
#   vl_scopes <ledger> <pr>      the scopes that name <pr>: itself, milestone IDs, `design`
#   vl_required <ledger> <pr>    TSV of the latest round per review whose scope names <pr>
#   vl_find_ledger <branch>      sets VL_LEDGER (readable file), VL_LEDGER_REL (its repository-relative
#                                path) and VL_TMP; returns 0 found, 1 no ledger names the branch, 2 unreadable
#   vl_read_pr <pr>              sets VL_P, VL_BRANCH, VL_BASE from `gh pr view`; returns 1 when gh
#                                fails, 2 when the head is not 40-hex or the branch is empty
#   vl_unlinked <ledger>         the reviews scopes naming a milestone without `pr`, or `design` with
#                                no design entry in `prs`, one per line
#   vl_evaluate <pr> <P> <branch> <base> <ledger> [<on-carry>]
#                                the merge decision for head P (contracts/verdict-lib.md of #2673):
#                                0 with VL_SLUG ok|carried (VL_CARRIED: the carried heads), or 1 with
#                                VL_SLUG, VL_WHY (the re-review text) and VL_REVIEWED
#   vl_ledger_diff <a> <b>       0 when the heads differ only in ledger files, 1 when not, 2 error
#   vl_identity <x> <base>       prints the identity of the net diff merge-base(x,base)..x (stable
#                                patch-id, touched paths, modes, binary blobs), ledger files excluded;
#                                returns 1 (undefined) for an empty (ledger-only) diff, 2 on a git error
#   vl_clean_merge <h> <p> <base>  0 when <p> equals the conflict-free merge of <h> and the base it holds

# The four ledger patterns of ledger-of.sh, as git pathspecs (`*` must not cross `/`).
LEDGER_PATHSPECS=(
  ':(glob)specs/*/autopilot.yml'
  ':(glob)specs/*/autopilot-*.yml'
  ':(glob)specs/*/bugs/*.autopilot.yml'
  ':(glob)specs/quick/*.autopilot.yml'
)
_vl_dir="$(dirname "${BASH_SOURCE[0]}")"
vl_json() { "$_vl_dir/schema.sh" json "$1"; }

vl_first_word() { local w="${1%%[ :]*}"; printf '%s' "$w"; }
vl_vocab_ok() { case "$(vl_first_word "$1")" in CLEAN|MINOR-ONLY|CHANGES|pending) return 0 ;; esac; return 1; }
vl_approved() { case "$(vl_first_word "$1")" in CLEAN|MINOR-ONLY) return 0 ;; esac; return 1; }
vl_is_sha() { [[ "$1" =~ ^[0-9a-f]{40}$ ]]; }

vl_rounds() { "$_vl_dir/schema.sh" reviews "$1" | awk 'NF'; }

vl_scopes() {
  local ledger="$1" pr="${2#\#}"
  echo "$pr"
  vl_json "$ledger" | jq -r --arg pr "$pr" '
    (.milestones[]? | select((.pr // "" | tostring | ltrimstr("#")) == $pr) | .id),
    (.prs[]? | select((.pr | tostring) == $pr and ((.purpose // "") | ascii_downcase) == "design") | "design")'
}

vl_required() {
  local scopes; scopes="$(vl_scopes "$1" "$2" | tr '\n' ' ')"
  vl_rounds "$1" | awk -F '\t' -v scopes=" $scopes" '
    index(scopes, " " $3 " ") && $3 != "" {
      key = $1 SUBSEP $3
      if (!(key in round) || $2 + 0 >= round[key] + 0) { round[key] = $2; row[key] = $0 }
      if (!(key in seen)) { seen[key] = 1; order[++k] = key }
    }
    END { for (i = 1; i <= k; i++) print row[order[i]] }'
}

vl_cleanup() { [ -n "${VL_TMP:-}" ] && rm -f "$VL_TMP"; return 0; }

vl_read_pr() {
  local info rest
  VL_P=""; VL_BRANCH=""; VL_BASE=""
  info="$(gh pr view "${1#\#}" --json headRefOid,headRefName,baseRefName -q '[.headRefOid,.headRefName,(.baseRefName // "main")]|@tsv' 2>/dev/null)" ||
    return 1
  VL_P="${info%%$'\t'*}"; rest="${info#*$'\t'}"; VL_BRANCH="${rest%%$'\t'*}"; VL_BASE="${rest#*$'\t'}"
  vl_is_sha "$VL_P" && [ -n "$VL_BRANCH" ] || { VL_P=""; return 2; }
}

vl_unlinked() {
  vl_json "$1" | jq -r '. as $l | [.reviews[]? | .scope // empty | tostring] | unique | .[]
    | select(. as $s
        | ([$l.milestones[]? | select(.id == $s and ((.pr // "") | tostring) == "")] | length > 0)
          or ($s == "design" and ([$l.prs[]? | select(((.purpose // "") | ascii_downcase) == "design")] | length == 0)))'
}

vl_find_ledger() {
  local b="$1" line="" path="" wt="" l sha cand top
  VL_LEDGER=""; VL_LEDGER_REL=""; VL_TMP=""
  # The branch's own checkout, when there is one: it may hold rows not pushed yet.
  while IFS= read -r line; do
    case "$line" in
      "worktree "*) path="${line#worktree }" ;;
      "branch refs/heads/$b") wt="$path"; break ;;
    esac
  done < <(git worktree list --porcelain 2>/dev/null)
  if [ -n "$wt" ]; then
    . "$(dirname "${BASH_SOURCE[0]}")/ledger-of.sh"
    l="$(ledger_of "$wt")"
    if [ -n "$l" ] && [ -f "$l" ]; then
      top="$(git -C "$wt" rev-parse --show-toplevel 2>/dev/null)"
      VL_LEDGER="$l"; VL_LEDGER_REL="${l#"$top"/}"; return 0
    fi
  fi
  git fetch -q origin "$b" 2>/dev/null || return 2
  sha="$(git rev-parse -q --verify FETCH_HEAD 2>/dev/null)" || return 2
  cand="$(git grep -lF -e "worktree_branch: $b" "$sha" -- "${LEDGER_PATHSPECS[@]}" 2>/dev/null)"
  case $? in 0|1) ;; *) return 2 ;; esac
  VL_TMP="$(mktemp "${TMPDIR:-/tmp}/verdict-ledger.XXXXXX")" || return 2
  while IFS= read -r l; do
    [ -n "$l" ] || continue
    git show "$l" >"$VL_TMP" 2>/dev/null || return 2
    if grep -qxF -- "worktree_branch: $b" "$VL_TMP"; then VL_LEDGER="$VL_TMP"; VL_LEDGER_REL="${l#*:}"; return 0; fi
  done <<<"$cand"
  return 1
}

vl_ledger_diff() {
  local ex=() p
  for p in "${LEDGER_PATHSPECS[@]}"; do ex+=(":(exclude,glob)${p#:(glob)}"); done
  git diff --quiet "$1" "$2" -- . "${ex[@]}" 2>/dev/null
  case $? in 0) return 0 ;; 1) return 1 ;; *) return 2 ;; esac
}

# The identity of the net diff of <x> against <base> (from their merge base): what a replay or a
# conflict-free merge of <base> leaves unchanged. Ledger files are excluded. Binary files have no patch
# text, so their blob ids are listed.
vl_identity() {
  local x="$1" base="$2" mb ex=() p id
  for p in "${LEDGER_PATHSPECS[@]}"; do ex+=(":(exclude,glob)${p#:(glob)}"); done
  mb="$(git merge-base "$x" "$base" 2>/dev/null)" || return 2
  git diff --quiet "$mb" "$x" -- . "${ex[@]}" 2>/dev/null
  case $? in 0) return 1 ;; 1) ;; *) return 2 ;; esac
  id="$(git diff-tree -r -p "$mb" "$x" -- . "${ex[@]}" 2>/dev/null | git patch-id --stable | cut -d' ' -f1)"
  printf '%s\n--\n' "$id"
  git diff --name-status -M "$mb" "$x" -- . "${ex[@]}" 2>/dev/null | sed -E 's/^([A-Z])[0-9]*/\1/' | sort
  git diff --raw --no-renames --no-abbrev "$mb" "$x" -- . "${ex[@]}" 2>/dev/null |
    awk -F '\t' '{ split($1, m, " "); print "mode " m[2] " " $2 }' | sort
  git diff --numstat --no-renames "$mb" "$x" -- . "${ex[@]}" 2>/dev/null | awk -F '\t' '$1 == "-" { print $3 }' |
    while IFS= read -r p; do printf 'blob %s %s\n' "$(git rev-parse -q --verify "$x:$p")" "$p"; done
}

# 0 when <p> is, ledger files aside, the conflict-free merge of <h> with the part of <base> that <p>
# holds. Covers a merge of main that changes the context lines of the work, which the identity sees.
vl_clean_merge() { # vl_clean_merge <h> <p> <base>
  local mb tree
  mb="$(git merge-base "$2" "$3" 2>/dev/null)" || return 1
  tree="$(git merge-tree --write-tree "$1" "$mb" 2>/dev/null)" || return 1
  vl_ledger_diff "$tree" "$2"
}

# vl_evaluate <pr> <P> <branch> <base> <ledger> [<on-carry>]: every required review's latest row
# must be approved for P, for a head differing from P only in ledger files, or for a head whose work
# P keeps unchanged over the base: a replay or a conflict-free merge of it (carry-forward, FR-005/FR-006
# of #1936, #2725). <on-carry> <H> <P> runs once per
# carried H (a non-zero return with VL_WHY set refuses the row as carry-failed); without it a carry
# has no side effect.
vl_evaluate() {
  local pr="$1" P="$2" branch="$3" base="$4" ledger="$5" oncarry="${6:-}" rows B=""
  local review round scope H verdict
  VL_SLUG=""; VL_WHY=""; VL_REVIEWED=""; VL_CARRIED=""
  _vl_refuse() { VL_SLUG="$1"; VL_REVIEWED="$2"; VL_WHY="$3"; }
  _vl_have() { git cat-file -e "$1^{commit}" 2>/dev/null; }
  # Carry a verdict from H to P. Returns 0 carried, 1 not carried (sets VL_SLUG and VL_WHY).
  _vl_carry() { # _vl_carry <H>
    local ih ip
    if [ -z "$B" ]; then
      git fetch -q origin "$base" 2>/dev/null && B="$(git rev-parse -q --verify FETCH_HEAD 2>/dev/null)" || { VL_SLUG=heads-incomparable; VL_WHY="base unreadable"; return 1; }
    fi
    ih="$(vl_identity "$1" "$B")"; case $? in 0) ;; 1) VL_SLUG=verdict-stale; VL_WHY="reviewed head has no change"; return 1 ;; *) VL_SLUG=heads-incomparable; VL_WHY="heads cannot be compared"; return 1 ;; esac
    ip="$(vl_identity "$P" "$B")"; case $? in 0) ;; 1) VL_SLUG=verdict-stale; VL_WHY="current head has no change"; return 1 ;; *) VL_SLUG=heads-incomparable; VL_WHY="heads cannot be compared"; return 1 ;; esac
    [ "$ih" = "$ip" ] || vl_clean_merge "$1" "$P" "$B" || { VL_SLUG=verdict-stale; VL_WHY="head changed since the review"; return 1; }
    case " $VL_CARRIED " in *" $1 "*) return 0 ;; esac
    if [ -n "$oncarry" ]; then
      VL_WHY=""
      "$oncarry" "$1" "$P" || { VL_SLUG=carry-failed; VL_WHY="${VL_WHY:-carry failed}"; return 1; }
    fi
    VL_CARRIED="${VL_CARRIED:+$VL_CARRIED }$1"; return 0
  }

  rows="$(vl_required "$ledger" "$pr")"
  [ -n "$rows" ] || { _vl_refuse no-verdict "" "no verdict recorded for this PR"; return 1; }

  # Heads missing locally (the decision may run on another clone than the one that pushed).
  _vl_have "$P" || git fetch -q origin "$branch" 2>/dev/null

  while IFS=$'\t' read -r review round scope H verdict; do
    vl_approved "$verdict" || { _vl_refuse verdict-not-approved "$H" "$review round $round is not approved ($verdict)"; return 1; }
    vl_is_sha "$H" || { _vl_refuse head-invalid "" "$review round $round has no valid head"; return 1; }
    [ "$H" = "$P" ] && continue
    _vl_have "$H" && _vl_have "$P" || { _vl_refuse head-unreachable "$H" "$review round $round: reviewed head or current head unreachable"; return 1; }
    vl_ledger_diff "$H" "$P"
    case $? in
      0) ;;
      1) _vl_carry "$H" || { _vl_refuse "$VL_SLUG" "$H" "$review round $round: $VL_WHY"; return 1; } ;;
      *) _vl_refuse heads-incomparable "$H" "$review round $round: heads cannot be compared"; return 1 ;;
    esac
  done <<<"$rows"
  if [ -n "$VL_CARRIED" ]; then VL_SLUG=carried; else VL_SLUG=ok; fi
  return 0
}
