#!/usr/bin/env bash
# Sourced by the autopilot hooks and scripts: which ledger covers a directory, and what a ledger says.
#
#   ledgers_of <dir>      every ledger that names <dir>'s branch as its Worktree branch, one per line,
#                         relative to the worktree's toplevel
#   ledger_of <dir>       the first of them, absolute, or nothing
#   run_ledger <dir>      that, or else the ledger of the session's own directory
#                         ($CLAUDE_PROJECT_DIR): a unit that prepares a later milestone works in
#                         another worktree, on a branch no ledger names, and is still part of the run.
#   ledger_prs <ledger>   the PR numbers of its "Pull requests" and "Milestones" tables
#   phase_of <ledger>     its Phase
#   pr_state_of <n>       GitHub's state of PR <n>, or UNKNOWN when gh fails
#   final_pr_open <br>    the number of <br>'s open PR, or nothing (run in the worktree)
#   next_step_of <ledger> its Next step
#   ledger_note <l> <s>   the non-empty lines of its `escalation` or `handover` section, minus `None.`
#   ledger_supervised <l> true when the ledger marks the run supervised (`supervised: true`, or the Markdown line)
#   ledger_is_yaml <l>    true for a YAML ledger (`*.autopilot.yml`, schemas/ledger.yml, #2484)
#   ledger_flow <l>       its flow (Markdown `Kind`), e.g. plan
#   ledger_issue <l>      its issue number
#   ledger_milestones <l> `<id><TAB><tasks cell>` per milestone row (a plan ledger keeps `task <n>` there, no `#`: ledger_prs reads every `#<n>` of the table as a PR)
#   ledger_on_main <br>   `<path> (phase <p>)` of an unfinished ledger of <br> on origin/main, else
#                         exit 1 (run in the worktree, after `git fetch`)
# The readers take both ledger formats until the last Markdown run closes (#2484).
_ledger_dir="$(dirname "${BASH_SOURCE[0]}")"
ledger_is_yaml() { case "$1" in *.yml) return 0 ;; esac; return 1; }
ledger_supervised() {
  if ledger_is_yaml "$1"; then grep -qxF -- 'supervised: true' "$1"; else grep -qxF -- '- **Supervised**: yes' "$1"; fi
}
ledger_json() { "$_ledger_dir/schema.sh" json "$1" 2>/dev/null; }
ledgers_of() {
  local top b
  top=$(git -C "$1" rev-parse --show-toplevel 2>/dev/null) || return 0
  b=$(git -C "$top" branch --show-current 2>/dev/null)
  [ -n "$b" ] || return 0
  (cd "$top" && grep -lxF -- "- **Worktree branch**: $b" specs/*/autopilot.md specs/*/autopilot-*.md specs/*/bugs/*.autopilot.md \
    specs/quick/*.autopilot.md 2>/dev/null)
  (cd "$top" && grep -lxF -- "worktree_branch: $b" specs/*/autopilot.yml specs/*/autopilot-*.yml specs/*/bugs/*.autopilot.yml \
    specs/quick/*.autopilot.yml 2>/dev/null)
  return 0
}
ledger_of() {
  local top l
  top=$(git -C "$1" rev-parse --show-toplevel 2>/dev/null) || return 0
  l=$(ledgers_of "$1" | head -1)
  [ -n "$l" ] && echo "$top/$l"
  return 0
}
run_ledger() {
  local l; l=$(ledger_of "$1")
  [ -z "$l" ] && [ -n "${CLAUDE_PROJECT_DIR:-}" ] && l=$(ledger_of "$CLAUDE_PROJECT_DIR")
  echo "$l"
}
ledger_prs() {
  if ledger_is_yaml "$1"; then ledger_json "$1" | jq -r '.prs[]?.pr' | sort -un; return 0; fi
  sed -En '/^## Pull requests/,/^## (Tasks|Decisions)/p' "$1" | grep -oE '#[0-9]+' | tr -d '#' | sort -un
}
phase_of() {
  if ledger_is_yaml "$1"; then ledger_json "$1" | jq -r '.phase // empty'; return 0; fi
  sed -n 's/^- \*\*Phase\*\*: //p' "$1" | head -1
}
next_step_of() {
  if ledger_is_yaml "$1"; then ledger_json "$1" | jq -r '.next_step // empty'; return 0; fi
  sed -n 's/^- \*\*Next step\*\*: //p' "$1" | head -1
}
ledger_note() {  # <ledger> escalation|handover
  if ledger_is_yaml "$1"; then ledger_json "$1" | jq -r --arg k "$2" '.[$k] // empty'
  else
    local h="Open escalation"; [ "$2" = handover ] && h=Handover
    sed -n "/^## $h/,/^## /p" "$1" | grep -v '^## '
  fi | grep -vE '^\s*$|^None\.'
  return 0
}
pr_state_of() { gh pr view "$1" --json state -q .state 2>/dev/null || echo UNKNOWN; }
final_pr_open() { gh pr list --head "$1" --state open --json number -q '.[0].number // empty' 2>/dev/null; }
ledger_on_main() {
  local line="- **Worktree branch**: $1" yline="worktree_branch: $1" f ph
  # git grep has no -x: take substring hits, then keep only files with the exact line.
  git grep -lF -e "$line" -e "$yline" origin/main -- 'specs/' 2>/dev/null | sed 's/^origin\/main://' \
    | while read -r f; do
        case "$f" in
          *.yml)
            git show "origin/main:$f" | grep -qxF -- "$yline" || continue
            ph="$(git show "origin/main:$f" | "$_ledger_dir/schema.sh" json - 2>/dev/null | jq -r '.phase // empty')" ;;
          *)
            git show "origin/main:$f" | grep -qxF -- "$line" || continue
            ph="$(git show "origin/main:$f" | sed -n 's/^- \*\*Phase\*\*: //p' | head -1)" ;;
        esac
        if [ "$ph" != done ]; then echo "$f (phase $ph)"; fi
      done | sed -n 1p | grep .
}
ledger_flow() {
  if ledger_is_yaml "$1"; then ledger_json "$1" | jq -r '.flow // empty'; return 0; fi
  sed -n 's/^- \*\*Kind\*\*: *//p' "$1" | head -1 | awk '{print $1}'
}
ledger_issue() {
  if ledger_is_yaml "$1"; then ledger_json "$1" | jq -r '.issue // empty'; return 0; fi
  sed -n 's/^- \*\*Issue\*\*: *#\{0,1\}\([0-9]*\).*/\1/p' "$1" | head -1
}
ledger_milestones() {
  if ledger_is_yaml "$1"; then ledger_json "$1" | jq -r '.milestones[]? | [.id, (.tasks // "")] | @tsv'; return 0; fi
  sed -n '/^## Milestones/,/^## /p' "$1" | awk -F'|' '/^\|/ && !/^\|[-: ]*(\|[-: ]*)+$/ {
    id=$2; t=$3; gsub(/^[ \t]+|[ \t]+$/, "", id); gsub(/^[ \t]+|[ \t]+$/, "", t); if (id != "ID") print id "\t" t }'
}
