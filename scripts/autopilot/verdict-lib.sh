#!/usr/bin/env bash
# Sourced by record-verdict.sh and verdict-guard.sh: the ledger's *Review rounds* table and the
# checks both helpers share. bash 3.2, no GNU-only flags.
#
#   vl_vocab_ok <verdict>        first word is CLEAN, MINOR-ONLY, CHANGES or pending
#   vl_approved <verdict>        first word is CLEAN or MINOR-ONLY
#   vl_is_sha <s>                40 lowercase hex characters
#   vl_has_head <ledger>         the Review rounds header has a Head column
#   vl_rounds <ledger>           TSV rows: review round scope head verdict (columns found by name)
#   vl_scopes <ledger> <pr>      the scopes that name <pr>: itself, milestone IDs, `design`
#   vl_required <ledger> <pr>    TSV of the latest round per review whose scope names <pr>
#   vl_find_ledger <branch>      sets VL_LEDGER (readable file) and VL_TMP; returns 0 found,
#                                1 no ledger names the branch, 2 unreadable
#   vl_ledger_diff <a> <b>       0 when the heads differ only in ledger files, 1 when not, 2 error
#   vl_identity <x> <base>       prints the patch identity of merge-base(x,base)..x (ordered stable
#                                patch-ids, then the touched paths), ledger files excluded; returns
#                                1 (undefined) for a merge commit or an empty (ledger-only) range, 2 on a git error

# The four ledger patterns of ledger-of.sh, as git pathspecs (`*` must not cross `/`).
LEDGER_PATHSPECS=(
  ':(glob)specs/*/autopilot.md'
  ':(glob)specs/*/autopilot-*.md'
  ':(glob)specs/*/bugs/*.autopilot.md'
  ':(glob)specs/quick/*.autopilot.md'
  ':(glob)specs/*/autopilot.yml'
  ':(glob)specs/*/autopilot-*.yml'
  ':(glob)specs/*/bugs/*.autopilot.yml'
  ':(glob)specs/quick/*.autopilot.yml'
)
_vl_dir="$(dirname "${BASH_SOURCE[0]}")"
# A YAML ledger (schemas/ledger.yml, #2484) has no `## ` sections; the Markdown one always does.
vl_yaml() { ! grep -q '^## ' "$1" && grep -qE '^(worktree_branch|flow|reviews):' "$1"; }
vl_json() { "$_vl_dir/schema.sh" json "$1"; }

vl_first_word() { local w="${1%%[ :]*}"; printf '%s' "$w"; }
vl_vocab_ok() { case "$(vl_first_word "$1")" in CLEAN|MINOR-ONLY|CHANGES|pending) return 0 ;; esac; return 1; }
vl_approved() { case "$(vl_first_word "$1")" in CLEAN|MINOR-ONLY) return 0 ;; esac; return 1; }
vl_is_sha() { [[ "$1" =~ ^[0-9a-f]{40}$ ]]; }

# awk program: prints the rows of the table under `## <section>` as TSV, header row first, cells
# trimmed. A row is a line starting with `|`; the separator row is skipped.
VL_TABLE_AWK='
function trim(s) { gsub(/^[ \t]+|[ \t]+$/, "", s); return s }
/^## / { insec = (substr($0, 4) == sec); next }
insec && /^\|/ {
  line = $0
  if (line ~ /^\|[ \t]*:?-+/) next
  sub(/^\|/, "", line); sub(/\|[ \t]*$/, "", line)
  n = split(line, c, "|"); out = ""
  for (i = 1; i <= n; i++) out = out (i > 1 ? "\t" : "") trim(c[i])
  print out
}'
vl_table() { awk -v sec="$2" "$VL_TABLE_AWK" "$1"; }

# No early-exit reader (head -1, grep -q) on the pipe: under pipefail a long table makes the writer die of
# SIGPIPE (141) and the column looks missing. The awk reads to the end.
vl_has_head() {
  vl_yaml "$1" && return 0
  [ "$(vl_table "$1" "Review rounds" | awk -F '\t' 'NR == 1 { for (i = 1; i <= NF; i++) if ($i == "Head") f = 1 } END { print f + 0 }')" = 1 ]
}

vl_rounds() {
  if vl_yaml "$1"; then "$_vl_dir/schema.sh" reviews "$1" | awk 'NF'; return; fi
  vl_table "$1" "Review rounds" | awk -F '\t' '
    NR == 1 { for (i = 1; i <= NF; i++) col[$i] = i; next }
    { printf "%s\t%s\t%s\t%s\t%s\n", $col["Review"], $col["Round"], $col["Scope"], $col["Head"], $col["Verdict"] }'
}

vl_scopes() {
  local ledger="$1" pr="${2#\#}"
  echo "$pr"
  if vl_yaml "$ledger"; then
    vl_json "$ledger" | jq -r --arg pr "$pr" '
      (.milestones[]? | select((.pr // "" | tostring | ltrimstr("#")) == $pr) | .id),
      (.prs[]? | select((.pr | tostring) == $pr and ((.purpose // "") | ascii_downcase) == "design") | "design")'
    return 0
  fi
  vl_table "$ledger" Milestones | awk -F '\t' -v pr="$pr" '
    NR == 1 { for (i = 1; i <= NF; i++) col[$i] = i; next }
    { p = $col["PR"]; sub(/^#/, "", p); if (p == pr) print $col["ID"] }'
  vl_table "$ledger" "Pull requests" | awk -F '\t' -v pr="$pr" '
    NR == 1 { for (i = 1; i <= NF; i++) col[$i] = i; next }
    { p = $col["PR"]; sub(/^#/, "", p); if (p == pr && tolower($col["Purpose"]) == "design") print "design" }'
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

vl_find_ledger() {
  local b="$1" line="" path="" wt="" l sha cand
  VL_LEDGER=""; VL_TMP=""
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
    if [ -n "$l" ] && [ -f "$l" ]; then VL_LEDGER="$l"; return 0; fi
  fi
  git fetch -q origin "$b" 2>/dev/null || return 2
  sha="$(git rev-parse -q --verify FETCH_HEAD 2>/dev/null)" || return 2
  cand="$(git grep -lF -e "- **Worktree branch**: $b" -e "worktree_branch: $b" "$sha" -- "${LEDGER_PATHSPECS[@]}" 2>/dev/null)"
  case $? in 0|1) ;; *) return 2 ;; esac
  VL_TMP="$(mktemp "${TMPDIR:-/tmp}/verdict-ledger.XXXXXX")" || return 2
  while IFS= read -r l; do
    [ -n "$l" ] || continue
    git show "$l" >"$VL_TMP" 2>/dev/null || return 2
    if grep -qxF -- "- **Worktree branch**: $b" "$VL_TMP" || grep -qxF -- "worktree_branch: $b" "$VL_TMP"; then VL_LEDGER="$VL_TMP"; return 0; fi
  done <<<"$cand"
  return 1
}

vl_ledger_diff() {
  local ex=() p
  for p in "${LEDGER_PATHSPECS[@]}"; do ex+=(":(exclude,glob)${p#:(glob)}"); done
  git diff --quiet "$1" "$2" -- . "${ex[@]}" 2>/dev/null
  case $? in 0) return 0 ;; 1) return 1 ;; *) return 2 ;; esac
}

# The patch identity of the work on <x> over <base>: what a clean replay (rebase, amended message)
# leaves unchanged. Ledger files are excluded.
vl_identity() {
  local x="$1" base="$2" mb merges ex=() p c id ids=""
  for p in "${LEDGER_PATHSPECS[@]}"; do ex+=(":(exclude,glob)${p#:(glob)}"); done
  mb="$(git merge-base "$x" "$base" 2>/dev/null)" || return 2
  merges="$(git rev-list --merges "$mb..$x" 2>/dev/null)" || return 2
  [ -z "$merges" ] || return 1
  while IFS= read -r c; do
    [ -n "$c" ] || continue
    id="$(git diff-tree -p --root --no-commit-id "$c" -- . "${ex[@]}" 2>/dev/null | git patch-id --stable | cut -d' ' -f1)"
    [ -z "$id" ] || ids="$ids$id"$'\n'
  done < <(git rev-list --reverse "$mb..$x" 2>/dev/null)
  [ -n "$ids" ] || return 1
  printf '%s--\n' "$ids"
  git diff --name-status -M "$mb" "$x" -- . "${ex[@]}" 2>/dev/null | sed -E 's/^([A-Z])[0-9]*/\1/' | sort
}
