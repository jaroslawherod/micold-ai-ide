#!/usr/bin/env bash
# Track the GitHub issue of an autopilot run, and keep its flow and effort labels true.
#
# Usage: issue.sh labels <n>                                  print the issue's labels, one line
#        issue.sh new <branch> <title> <body-file> <flow> [high|low]
#                                                            open the run's issue, labelled and claimed
#        issue.sh file <branch> <issue.yml>                  the same from the issue template (schemas/issue.yml):
#                                                            validated, rendered to the body, flow and effort labelled
#        issue.sh start <n> <branch> [<flow> [high|low]]     label it in-progress, assign @me, comment
#        issue.sh flow <n> <flow> [high|low]                 the run switched flow: move the labels
#        issue.sh done <n> <pr>...                           remove in-progress, close citing the PRs; a milestone task
#                                                            of a plan epic also updates the epic, and closes it with the last task
#        issue.sh plan <epic> <tasks>                        the plan unit's close step: status `plan: done`, never closes the epic
#        issue.sh status <n> <state> [<pr>]                  show the run's state on the issue
#
# <flow> is bug, bugfix, feature, chore or plan. The flow is written as the label flow:<flow> and the
# level as effort:<level>; an older flow:* or effort:* label that differs is removed, so the issue
# says what the run does. Without a level, effort:* labels stay as they are.
#
# start prints ISSUE_STARTED #<n>, or ISSUE_TAKEN #<n> (exit 1) when the issue is already labelled
# in-progress or assigned to someone else: that is another flow's work. new prints ISSUE_NEW #<n>,
# and also labels the issue bug (bug, bugfix flow) or enhancement (feature flow).
#
# Status (beside the labels): <state> is started, pr-open, ci-waiting, ci-green, ci-red, merged or
# done. With a Projects v2 board configured (AUTOPILOT_PROJECT_ID, or the node id in the file
# .github/autopilot-project) the issue is added to it and its Status field set: Done for done, else
# In progress. Without a board, ONE comment (first line: the STATUS_MARKER) is posted, then edited.
# start and done call it themselves. A token without the project scope prints ISSUE_BOARD_NO_SCOPE
# and exits 3: escalate, never change scopes.
set -uo pipefail
usage() { sed -n '4,14p' "$0" | cut -c3- >&2; exit 2; }
cmd=${1:-}
[ -n "$cmd" ] || usage
shift

check_flow() { # <flow> [level]
  case $1 in bug|bugfix|feature|chore|plan) ;; *) echo "issue.sh: unknown flow '$1'" >&2; exit 2 ;; esac
  case ${2:-} in ""|high|low) ;; *) echo "issue.sh: unknown effort '$2'" >&2; exit 2 ;; esac
}
ensure() { # <label>...: create the labels the repo lacks
  local l
  for l in "$@"; do
    case $l in
      in-progress) gh label create "$l" --color FBCA04 --description "Being worked on" ;;
      flow:*) gh label create "$l" --color C5DEF5 --description "speckit-autopilot runs the ${l#flow:} flow" ;;
      effort:*) gh label create "$l" --color C5DEF5 --description "speckit-autopilot effort level" ;;
    esac >/dev/null 2>&1 || true
  done
}
wanted() { echo "flow:$1${2:+,effort:$2}"; } # <flow> [level]
stale() { # <n> <flow> [level]: the issue's flow:* and effort:* labels the choice replaces, comma-joined
  local keep="flow:$2" drop='^flow:'
  [ -n "${3:-}" ] && { keep="$keep|effort:$3"; drop='^(flow|effort):'; }
  local names; names=$(gh issue view "$1" --json labels -q '.labels[].name') || return 2
  echo "$names" | grep -E "$drop" | grep -vxE "$keep" | paste -sd, -; return 0
}

STATUS_MARKER='<!-- autopilot-status -->'
board_id() { # the configured Projects v2 node id, or nothing
  local f; f="$(git rev-parse --show-toplevel 2>/dev/null)/.github/autopilot-project"
  echo "${AUTOPILOT_PROJECT_ID:-$(head -n1 "$f" 2>/dev/null)}"
}
board_set() { # <board> <n> <Status option name>
  local out item field opt
  out=$(gh api graphql -f query='query($p:ID!){node(id:$p){... on ProjectV2{field(name:"Status"){... on ProjectV2SingleSelectField{id options{id name}}}}}}' -f p="$1" 2>&1) || { board_fail "$out"; return; }
  field=$(jq -r '.data.node.field.id // empty' <<<"$out")
  opt=$(jq -r --arg o "$3" '.data.node.field.options[]? | select(.name==$o) | .id' <<<"$out")
  [ -n "$field" ] && [ -n "$opt" ] || { echo "issue.sh: board has no Status option '$3'" >&2; return; }
  item=$(gh api graphql -f query='mutation($p:ID!,$c:ID!){addProjectV2ItemById(input:{projectId:$p,contentId:$c}){item{id}}}' \
    -f p="$1" -f c="$(gh issue view "$2" --json id -q .id)" -q .data.addProjectV2ItemById.item.id 2>&1) || { board_fail "$item"; return; }
  out=$(gh api graphql -f query='mutation($p:ID!,$i:ID!,$f:ID!,$o:String!){updateProjectV2ItemFieldValue(input:{projectId:$p,itemId:$i,fieldId:$f,value:{singleSelectOptionId:$o}}){projectV2Item{id}}}' \
    -f p="$1" -f i="$item" -f f="$field" -f o="$opt" 2>&1) || board_fail "$out"
}
board_fail() { # <gh output>: no project scope is an escalation, anything else a warning
  case $1 in *scope*|*INSUFFICIENT_SCOPES*) echo "ISSUE_BOARD_NO_SCOPE: the token lacks the project scope"; exit 3 ;; esac
  echo "issue.sh: board update failed: $1" >&2
}
status_comment() { # <n> <text>: post the one status comment, or edit it
  local id; id=$(gh api "repos/{owner}/{repo}/issues/$1/comments" -q ".[] | select(.body | contains(\"$STATUS_MARKER\")) | .id" | sed -n 1p)
  local body="$STATUS_MARKER"$'\n'"$2"
  if [ -n "$id" ]; then gh api -X PATCH "repos/{owner}/{repo}/issues/comments/$id" -f body="$body" >/dev/null
  else gh issue comment "$1" --body "$body" >/dev/null; fi
}
report() { # <n> <state> [<pr>]: board when configured, else the status comment
  local n=$1 state=$2 pr=${3:-} b text col
  case $state in
    started) text='in progress' ;; pr-open) text='in progress, PR open' ;; ci-waiting) text='waiting on CI' ;;
    ci-green) text='CI green' ;; ci-red) text='CI red' ;; merged) text='merged' ;; done) text='done' ;;
    *) echo "issue.sh: unknown state '$state'" >&2; exit 2 ;;
  esac
  b=$(board_id)
  if [ -n "$b" ]; then
    col='In progress'; [ "$state" = done ] && col=Done
    board_set "$b" "$n" "$col"
  else
    status_comment "$n" "🤖 autopilot status: **$text**"$'\n'"Branch: \`$(git branch --show-current)\`"$'\n'"PR: ${pr:+#${pr#\#}}"$'\n'"Updated: $(date -u +%FT%TZ)" || true
  fi
}

# The plan epic (#2485): its body carries `<!-- plan:status -->` (a line `plan: done, milestones: <closed>/<total>`)
# and, between `<!-- plan:tasks:start -->` and `<!-- plan:tasks:end -->`, one `- [ ] #<task>` item per milestone (only those task-list lines count).
body_of() { local b; b=$(gh issue view "$1" --json body -q .body 2>/dev/null) || return 1; [ "$b" = null ] || printf '%s\n' "$b"; }
epic_of() { # <n>: the epic a milestone task belongs to (its plan-task marker, else the sub-issue parent), or nothing
  local e; e=$(body_of "$1" | sed -n 's/.*<!-- plan-task:\([0-9]*\):.*/\1/p' | sed -n 1p)
  [ -n "$e" ] || e=$(gh api "repos/{owner}/{repo}/issues/$1/parent" -q .number 2>/dev/null)
  [[ ${e:-} =~ ^[0-9]+$ ]] && echo "$e"; return 0
}
epic_status() { # <epic> <closed> <total>: rewrite the status line of the epic body, true to what is closed
  local f b; f=$(mktemp)
  b=$(body_of "$1") || { rm -f "$f"; echo "issue.sh: cannot read epic #$1; its body is left as it is" >&2; return 2; }
  { printf '%s\n' "$b" | grep -v '<!-- plan:status -->'
    echo "<!-- plan:status --> plan: done, milestones: $2/$3"; } >"$f"
  gh issue edit "$1" --body-file "$f" >/dev/null || { rm -f "$f"; return 2; }
  rm -f "$f"
}
epic_after_done() { # <n> <pr>...: a milestone task closed; update its epic, close the epic with the last one
  local n=$1 e eb tasks t closed=0 total=0 prs
  e=$(epic_of "$n"); [ -n "$e" ] || return 0
  eb=$(body_of "$e") || { echo "issue.sh: cannot read epic #$e" >&2; return 2; }
  grep -q 'plan: done' <<<"$eb" || return 0  # the plan is not done: nothing counts yet
  tasks=$(printf '%s\n' "$eb" | sed -n '/<!-- plan:tasks:start -->/,/<!-- plan:tasks:end -->/p' | sed -nE 's/^[[:space:]]*- \[[ xX]\] #([0-9]+).*/\1/p' | sort -un)
  [ -n "$tasks" ] || return 0
  for t in $tasks; do
    total=$((total + 1))
    [ "$(gh issue view "$t" --json state -q .state 2>/dev/null)" = CLOSED ] && closed=$((closed + 1))
  done
  epic_status "$e" "$closed" "$total" || return 2
  if [ "$closed" -eq "$total" ]; then
    prs=$( { shift; printf '%s\n' "$@"; for t in $tasks; do gh pr list --state merged --search "#$t in:body" --json number -q '.[].number' 2>/dev/null; done; } \
      | tr -d '#' | grep -E '^[0-9]+$' | sort -un | sed 's/^/#/' | paste -sd, - | sed 's/,/, /g')
    gh issue edit "$e" --remove-label in-progress >/dev/null 2>&1 || true
    gh issue close "$e" --reason completed --comment "🤖 autopilot: the last milestone task (#$n) closed, all $total tasks are done. Merged PRs: ${prs:-none found}." >/dev/null || return 2
    echo "EPIC_CLOSED #$e"
  else
    echo "EPIC_PROGRESS #$e $closed/$total"
  fi
}

case $cmd in
  labels)
    [ $# -eq 1 ] || usage
    l=$(gh issue view "$1" --json labels -q '[.labels[].name] | join(", ")') || exit 2
    echo "LABELS #$1: ${l:-none}" ;;
  new)
    [ $# -ge 4 ] && [ $# -le 5 ] && [ -f "$3" ] || usage
    check_flow "$4" "${5:-}"
    ensure in-progress "flow:$4" ${5:+"effort:$5"}
    case $4 in bug|bugfix) kind=,bug ;; feature) kind=,enhancement ;; *) kind= ;; esac
    url=$(gh issue create --title "$2" --body-file "$3" --assignee @me \
      --label "in-progress,$(wanted "$4" "${5:-}")$kind") || exit 2
    n=${url##*/}
    [[ $n =~ ^[0-9]+$ ]] || { echo "issue.sh: no issue number in '$url'" >&2; exit 2; }
    echo "ISSUE_NEW #$n" # before the comment: a retry after a failed comment would open a second issue
    gh issue comment "$n" --body "🤖 autopilot: started on branch \`$1\`." >/dev/null || true ;;
  file)
    [ $# -eq 2 ] && [ -f "$2" ] || usage
    sch="$(dirname "$0")/schema.sh"
    "$sch" validate issue "$2" >&2 || exit 2
    body=$(mktemp); trap 'rm -f "$body"' EXIT
    "$sch" render issue "$2" >"$body"
    fl=$("$sch" json "$2" | jq -r .flow); ef=$("$sch" json "$2" | jq -r .effort)
    case $ef in high|low) ;; *) ef= ;; esac  # the labels know only high and low
    "$0" new "$1" "$("$sch" json "$2" | jq -r .title)" "$body" "$fl" ${ef:+"$ef"} ;;
  start)
    [ $# -ge 2 ] && [ $# -le 4 ] || usage
    n=$1 branch=$2 flow=${3:-} level=${4:-}
    [ -z "$flow" ] || check_flow "$flow" "$level"
    me=$(gh api user -q .login) || exit 2
    taken=$(gh issue view "$n" --json labels,assignees \
      -q "([.labels[].name] | index(\"in-progress\")) != null or ([.assignees[].login] | map(select(. != \"$me\")) | length) > 0") || exit 2
    [ "$taken" = false ] || { echo "ISSUE_TAKEN #$n"; exit 1; }
    add=in-progress old=
    if [ -n "$flow" ]; then
      ensure "flow:$flow" ${level:+"effort:$level"}
      add="$add,$(wanted "$flow" "$level")"; old=$(stale "$n" "$flow" "$level") || exit 2
    fi
    ensure in-progress
    gh issue edit "$n" --add-label "$add" ${old:+--remove-label "$old"} --add-assignee @me >/dev/null || exit 2
    gh issue comment "$n" --body "🤖 autopilot: started on branch \`$branch\`." >/dev/null || exit 2
    report "$n" started
    echo "ISSUE_STARTED #$n" ;;
  status)
    [ $# -ge 2 ] && [ $# -le 3 ] || usage
    report "$1" "$2" "${3:-}"
    echo "ISSUE_STATUS #$1 $2" ;;
  flow)
    [ $# -ge 2 ] && [ $# -le 3 ] || usage
    check_flow "$2" "${3:-}"
    ensure "flow:$2" ${3:+"effort:$3"}
    old=$(stale "$1" "$2" "${3:-}") || exit 2
    gh issue edit "$1" --add-label "$(wanted "$2" "${3:-}")" ${old:+--remove-label "$old"} >/dev/null || exit 2
    echo "ISSUE_FLOW #$1 $2${3:+ $3}" ;;
  done)
    [ $# -ge 2 ] || usage
    n=$1; shift
    prs=$(printf '#%s, ' "$@"); prs=${prs%, }
    gh issue edit "$n" --remove-label in-progress >/dev/null || exit 2
    report "$n" done "${!#}"
    gh issue close "$n" --reason completed --comment "🤖 autopilot: merged to main in $prs." >/dev/null || exit 2
    echo "ISSUE_CLOSED #$n"
    epic_after_done "$n" "$@" || exit 2 ;;
  plan)
    [ $# -eq 2 ] && [[ $2 =~ ^[0-9]+$ ]] || usage
    gh label create plan:done --color C5DEF5 --description "The epic's plan is done, its milestones are open" >/dev/null 2>&1 || true
    gh issue edit "$1" --remove-label in-progress --add-label plan:done >/dev/null || exit 2
    epic_status "$1" 0 "$2" || exit 2
    gh issue comment "$1" --body "🤖 autopilot: plan done, $2 tasks created. The epic stays open until its milestones are done." >/dev/null || exit 2
    echo "ISSUE_PLAN_DONE #$1 $2" ;;
  *) usage ;;
esac
