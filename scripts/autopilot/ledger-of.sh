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
#   ledger_supervised <l> true when the ledger marks the run supervised (`supervised: true`)
#   ledger_flow <l>       its flow, e.g. plan
#   ledger_issue <l>      its issue number
#   ledger_milestones <l> `<id><TAB><tasks cell>` per milestone row (a plan ledger keeps `task <n>` there, no `#`: ledger_prs reads every `#<n>` of the table as a PR)
#   ledger_on_main <br>   `<path> (phase <p>)` of an unfinished ledger of <br> on origin/main, else
#                         exit 1 (run in the worktree, after `git fetch`)
# A ledger is a YAML file (`*.autopilot.yml`, schemas/ledger.yml).
_ledger_dir="$(dirname "${BASH_SOURCE[0]}")"
ledger_supervised() { grep -qxF -- 'supervised: true' "$1"; }
ledger_json() { "$_ledger_dir/schema.sh" json "$1" 2>/dev/null; }
ledgers_of() {
  local top b
  top=$(git -C "$1" rev-parse --show-toplevel 2>/dev/null) || return 0
  b=$(git -C "$top" branch --show-current 2>/dev/null)
  [ -n "$b" ] || return 0
  (cd "$top" && grep -lxF -- "worktree_branch: $b" specs/*/autopilot.yml specs/*/autopilot-*.yml specs/*/bugs/*.autopilot.yml \
    specs/quick/*.autopilot.yml 2>/dev/null)
  return 0
}
ledger_of() {
  local top l
  top=$(git -C "$1" rev-parse --show-toplevel 2>/dev/null) || return 0
  l=$(ledgers_of "$1" | sed -n 1p)
  [ -n "$l" ] && echo "$top/$l"
  return 0
}
run_ledger() {
  local l; l=$(ledger_of "$1")
  [ -z "$l" ] && [ -n "${CLAUDE_PROJECT_DIR:-}" ] && l=$(ledger_of "$CLAUDE_PROJECT_DIR")
  echo "$l"
}
ledger_prs() { ledger_json "$1" | jq -r '.prs[]?.pr' | sort -un; }
phase_of() { ledger_json "$1" | jq -r '.phase // empty'; }
next_step_of() { ledger_json "$1" | jq -r '.next_step // empty'; }
ledger_note() {  # <ledger> escalation|handover
  ledger_json "$1" | jq -r --arg k "$2" '.[$k] // empty' | grep -vE '^\s*$|^None\.'
  return 0
}
pr_state_of() { gh pr view "$1" --json state -q .state 2>/dev/null || echo UNKNOWN; }
final_pr_open() { gh pr list --head "$1" --state open --json number -q '.[0].number // empty' 2>/dev/null; }
ledger_on_main() {
  local yline="worktree_branch: $1" f ph
  # git grep has no -x: take substring hits, then keep only files with the exact line.
  git grep -lF -e "$yline" origin/main -- 'specs/*.yml' 2>/dev/null | sed 's/^origin\/main://' \
    | while read -r f; do
        grep -qxF -- "$yline" < <(git show "origin/main:$f") || continue
        ph="$(git show "origin/main:$f" | "$_ledger_dir/schema.sh" json - 2>/dev/null | jq -r '.phase // empty')"
        if [ "$ph" != done ]; then echo "$f (phase $ph)"; fi
      done | sed -n 1p | grep .
}
ledger_flow() { ledger_json "$1" | jq -r '.flow // empty'; }
ledger_issue() { ledger_json "$1" | jq -r '.issue // empty'; }
ledger_milestones() { ledger_json "$1" | jq -r '.milestones[]? | [.id, (.tasks // "")] | @tsv'; }
