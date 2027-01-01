#!/usr/bin/env bash
# Create the tracker tasks of an epic's plan, one per milestone (#2485).
#
# Usage: plan-tasks.sh <plan.yml> [--apply]
#
# <plan.yml> is the `plan` template (schemas/plan.yml); its `milestones` are the list. The default is a
# dry run: it prints what would be created and what already exists, and changes nothing. --apply
# creates the tasks, then links them.
#
# Each task is an issue from the issue template (schemas/issue.yml, rendered by schema.sh), labelled
# flow:<flow> and, for high and low, effort:<effort>, with the epic as parent (`Parent: #<epic>`, the
# sub-issue link) and its dependencies as `depends` and blocked-by links. Milestones are created in the
# plan's order and may depend on earlier ones only, so the order is a valid dependency order.
#
# Idempotent: every task body carries `<!-- plan-task:<epic>:<id> -->`. A task found by that marker is
# reused, so a second run creates nothing. The epic body's task list
# (`<!-- plan:tasks:start -->` ... `<!-- plan:tasks:end -->`) is filled with the missing items only.
#
# Tracker: GitHub issues, unless the plan's `tracker` is jira (the epic names a Jira project). Jira tasks
# are created with the Jira tools by the plan unit, never guessed here: --apply prints PLAN_TASKS_JIRA and
# exits 3; the dry run prints what to create.
# Output: `TASK <id> #<n> created|exists`, then `PLAN_TASKS <created> created, <existing> existing, <n> total`
# and `PLAN_TASKS_LIST #<n> #<n> ...` in milestone order.
set -uo pipefail
here="$(dirname "$0")"; sch="$here/schema.sh"
plan="${1:-}"; apply=0
[ -f "$plan" ] || { sed -n '3,4p' "$0" | cut -c3- >&2; exit 2; }
shift
for a in "$@"; do case $a in --apply) apply=1 ;; *) echo "plan-tasks.sh: unknown argument '$a'" >&2; exit 2 ;; esac; done

v=$("$sch" validate plan "$plan" 2>&1) || { echo "$v" >&2; exit 2; }
j="$("$sch" json "$plan")"
epic=$(jq -r .epic <<<"$j"); tracker=$(jq -r .tracker <<<"$j"); jproj=$(jq -r '.jira_project // empty' <<<"$j")

# Milestones depend on earlier ones only; a plan flow is not a task flow.
bad=$(jq -r '[.milestones[]] as $m | [range(0; $m|length)] | map(. as $i | $m[$i] as $x
    | (if $x.flow == "plan" then "\($x.id): a task never runs the plan flow" else empty end),
      (if ([$m[:$i][].id] | index($x.id)) != null then "\($x.id): duplicate id" else empty end),
      ($x.depends // [])[] | select(. as $d | ([$m[:$i][].id] | index($d)) == null) | "\($x.id): depends on \(.), which is not an earlier milestone")
  | .[]' <<<"$j")
[ -z "$bad" ] || { echo "plan-tasks.sh: invalid milestones:" >&2; echo "$bad" | sed 's/^/  /' >&2; exit 2; }

if [ "$tracker" = jira ]; then
  [ -n "$jproj" ] || { echo "plan-tasks.sh: tracker jira needs jira_project; never guessed" >&2; exit 2; }
  jq -r --arg p "$jproj" '.milestones[] | "JIRA \($p) \(.id) \(.title) flow:\(.flow) depends:\((.depends // []) | join(","))"' <<<"$j"
  [ "$apply" -eq 0 ] || { echo "PLAN_TASKS_JIRA: create these in Jira project $jproj with the Jira tools"; exit 3; }
  exit 0
fi

tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT

# Tasks of this epic that exist already, by marker: <id> <number> per line.
found="$(gh issue list --state all --search "\"plan-task:$epic\" in:body" --limit 500 --json number,body)" \
  || { echo "plan-tasks.sh: listing the epic's tasks failed; nothing created" >&2; exit 2; }
existing="$(jq -r --arg e "$epic" '.[] | . as $i | (.body // "" | capture("<!-- plan-task:\($e):(?<id>[^ ]+) -->")? // empty) | "\(.id) \($i.number)"' <<<"$found")"
number_of() { awk -v id="$1" '$1 == id { print $2; exit }' <<<"$existing"; }

q() { jq -rn --arg s "$1" '$s | @json'; } # a YAML double-quoted scalar

issue_doc() { # <i> <file>: the issue template of milestone <i>; dependencies are the numbers in $tmp/nums
  local i=$1 f=$2 fl ef l d lbl
  fl=$(jq -r --argjson i "$i" '.milestones[$i].flow' <<<"$j"); ef=$(jq -r --argjson i "$i" '.milestones[$i].effort' <<<"$j")
  lbl="flow:$fl"; case $ef in high|low) lbl="$lbl effort:$ef" ;; esac # default and medium set no effort label
  {
    echo "title: $(q "$(jq -r --argjson i "$i" '.milestones[$i] | "\(.id): \(.title)"' <<<"$j")")"
    echo "goal: $(q "$(jq -r --argjson i "$i" '.milestones[$i].goal' <<<"$j")")"
    echo "scope:"
    echo "  - $(q "$(jq -r --argjson i "$i" --arg e "$epic" '.milestones[$i] | "Milestone \(.id) of the epic #\($e): \(.title)"' <<<"$j")")"
    echo "acceptance:"
    jq -r --argjson i "$i" '.milestones[$i] | .acceptance[], (.tests[] | "Tests: " + .)' <<<"$j" | while IFS= read -r l; do echo "  - $(q "$l")"; done
    d=$(jq -r --argjson i "$i" '.milestones[$i].depends // [] | .[]' <<<"$j" | while read -r x; do number_of_done "$x"; done)
    if [ -z "$d" ]; then echo "depends: []"; else echo "depends:"; for x in $d; do echo "  - $x"; done; fi
    echo "flow: $fl"; echo "effort: $ef"; echo "labels:"
    for l in $lbl; do echo "  - $l"; done
  } >"$f"
}
number_of_done() { awk -v id="$1" '$1 == id { print $2; exit }' "$tmp/nums" 2>/dev/null; }

: >"$tmp/nums"; created=0; reused=0; total=$(jq '.milestones | length' <<<"$j"); list=""
for i in $(seq 0 $((total - 1))); do
  id=$(jq -r --argjson i "$i" '.milestones[$i].id' <<<"$j")
  n="$(number_of "$id")"
  if [ -n "$n" ]; then
    echo "$id $n" >>"$tmp/nums"; reused=$((reused + 1)); list="$list #$n"
    echo "TASK $id #$n exists"; continue
  fi
  issue_doc "$i" "$tmp/issue-$i.yml" # a dry run numbers the missing tasks 0, so the template still validates
  v=$("$sch" validate issue "$tmp/issue-$i.yml" 2>&1) || { echo "$v" >&2; echo "plan-tasks.sh: the issue for $id is invalid" >&2; exit 2; }
  if [ "$apply" -eq 0 ]; then
    echo "CREATE $id $(jq -r --argjson i "$i" '.milestones[$i].title' <<<"$j") [$(jq -r '.labels | join(",")' <<<"$("$sch" json "$tmp/issue-$i.yml")")] blocked-by: $(jq -r --argjson i "$i" '.milestones[$i].depends // [] | join(",") | if . == "" then "-" else . end' <<<"$j")"
    echo "$id 0" >>"$tmp/nums"; continue
  fi
  for l in $("$sch" json "$tmp/issue-$i.yml" | jq -r '.labels[]'); do
    gh label create "$l" --color C5DEF5 --description "speckit-autopilot ${l%%:*} label" >/dev/null 2>&1 || true
  done
  {
    "$sch" render issue "$tmp/issue-$i.yml"
    echo; echo "Parent: #$epic"
    jq -r --argjson i "$i" '.milestones[$i].depends // [] | .[]' <<<"$j" | while read -r d; do echo "Blocked by: #$(number_of_done "$d") ($d)"; done
    echo; echo "<!-- plan-task:$epic:$id -->"
  } >"$tmp/body-$i.md"
  url=$(gh issue create --title "$("$sch" json "$tmp/issue-$i.yml" | jq -r .title)" --body-file "$tmp/body-$i.md" \
        $(for l in $("$sch" json "$tmp/issue-$i.yml" | jq -r '.labels[]'); do printf -- '--label %s ' "$l"; done)) || { echo "plan-tasks.sh: creating $id failed" >&2; exit 2; }
  n=${url##*/}; [[ $n =~ ^[0-9]+$ ]] || { echo "plan-tasks.sh: no issue number in '$url'" >&2; exit 2; }
  echo "$id $n" >>"$tmp/nums"; created=$((created + 1)); list="$list #$n"
  echo "TASK $id #$n created"
  # best effort: the sub-issue and blocked-by links need the API; the body already names both
  nid=$(gh api "repos/{owner}/{repo}/issues/$n" -q .id 2>/dev/null)
  [ -z "$nid" ] || gh api -X POST "repos/{owner}/{repo}/issues/$epic/sub_issues" -F "sub_issue_id=$nid" >/dev/null 2>&1 \
    || echo "plan-tasks.sh: sub-issue link of #$n skipped; the body says Parent: #$epic" >&2
  for d in $(jq -r --argjson i "$i" '.milestones[$i].depends // [] | .[]' <<<"$j"); do
    did=$(gh api "repos/{owner}/{repo}/issues/$(number_of_done "$d")" -q .id 2>/dev/null)
    [ -z "$did" ] || gh api -X POST "repos/{owner}/{repo}/issues/$n/dependencies/blocked_by" -F "issue_id=$did" >/dev/null 2>&1 \
      || echo "plan-tasks.sh: blocked-by link of #$n skipped; the body says Blocked by" >&2
  done
done

# The epic's task list: add the missing items, keep the ones there (a ticked box stays ticked).
if [ "$apply" -eq 1 ]; then
  body="$(gh issue view "$epic" --json body -q .body)" || { echo "plan-tasks.sh: cannot read epic #$epic; its task list is not updated" >&2; exit 2; }
  [ "$body" = null ] && body=""
  old=$(printf '%s\n' "$body" | sed -n '/<!-- plan:tasks:start -->/,/<!-- plan:tasks:end -->/p' | grep -E '^- \[.\] #[0-9]+' || true)
  {
    echo "<!-- plan:tasks:start -->"
    while read -r id n; do
      [ "$n" != 0 ] || continue
      line=$(grep -E "#$n( |$)" <<<"$old" | sed -n 1p)
      [ -n "$line" ] || line="- [ ] #$n $id $(jq -r --arg id "$id" '.milestones[] | select(.id == $id) | .title' <<<"$j")"
      echo "$line"
    done <"$tmp/nums"
    echo "<!-- plan:tasks:end -->"
  } >"$tmp/block.md"
  {
    if grep -q '<!-- plan:tasks:start -->' <<<"$body"; then
      printf '%s\n' "$body" | awk -v blk="$tmp/block.md" '/<!-- plan:tasks:start -->/ { while ((getline l < blk) > 0) print l; skip = 1 } !skip { print } /<!-- plan:tasks:end -->/ { skip = 0 }'
    else printf '%s\n\n' "$body"; cat "$tmp/block.md"; fi
  } >"$tmp/epic.md"
  gh issue edit "$epic" --body-file "$tmp/epic.md" >/dev/null || { echo "plan-tasks.sh: editing the epic failed" >&2; exit 2; }
fi
echo "PLAN_TASKS $created created, $reused existing, $total total$([ "$apply" -eq 0 ] && echo " (dry run)")"
[ "$apply" -eq 0 ] || echo "PLAN_TASKS_LIST${list}"
