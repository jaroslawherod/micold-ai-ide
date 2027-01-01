#!/usr/bin/env bash
# The plan flow's scripts (#2485): plan-tasks.sh (dry run, create, idempotent re-run, dependencies, Jira),
# issue.sh done closing the parent epic with its last task, issue.sh plan, and handoff-check.sh for a
# plan ledger. A stateful `gh` stub keeps issues in a directory; no case touches GitHub.
set -uo pipefail
ROOT="$(git rev-parse --show-toplevel)"; S="$ROOT/scripts/autopilot"
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
failures=0
mkdir -p "$tmp/bin"
cat > "$tmp/bin/gh" <<'STUB'
#!/usr/bin/env bash
D="$GH_STATE"; echo "$*" >> "$D/gh.log"
q() { while [ $# -gt 0 ]; do [ "$1" = -q ] && { echo "$2"; return; }; shift; done; echo .; }
arg() { local k=$1; shift; while [ $# -gt 0 ]; do [ "$1" = "$k" ] && { echo "$2"; return; }; shift; done; }
json_of() { jq -n --rawfile b "$D/issues/$1.body" --arg s "$(cat "$D/issues/$1.state")" '{body: $b, state: $s}'; }
case "$1 $2" in
  "issue list")
    for f in "$D"/issues/*.body; do [ -f "$f" ] || continue; n=$(basename "$f" .body)
      jq -n --argjson n "$n" --rawfile b "$f" '{number: $n, body: $b}'; done | jq -s . ;;
  "issue create")
    n=$(( $(cat "$D/next" 2>/dev/null || echo 100) + 1 )); echo "$n" > "$D/next"
    cp "$(arg --body-file "$@")" "$D/issues/$n.body"; echo OPEN > "$D/issues/$n.state"
    echo "$* " | grep -oE -- '--label [^ ]+' | sed "s/^/$n /" >> "$D/labels.log"
    echo "https://github.com/o/r/issues/$n" ;;
  "issue view") [ -f "$D/issues/$3.body" ] || exit 1; json_of "$3" | jq -r "$(q "$@")" ;;
  "issue edit") f=$(arg --body-file "$@"); [ -z "$f" ] || cp "$f" "$D/issues/$3.body" ;;
  "issue close") echo CLOSED > "$D/issues/$3.state" ;;
  "pr list") [ -f "$D/prs-$(grep -oE '#[0-9]+' <<<"$*" | sed -n 1p | tr -d '#')" ] && cat "$D/prs-$(grep -oE '#[0-9]+' <<<"$*" | sed -n 1p | tr -d '#')" ;;
  "api repos/"*) case "$2" in
      */parent) [ -f "$D/parent-$(basename "$(dirname "$2")")" ] && cat "$D/parent-$(basename "$(dirname "$2")")" || exit 1 ;;
      */issues/[0-9]*) echo "$(( $(basename "$2") * 10 ))" ;;
    esac ;;
  "api -X") ;;
  *) ;;
esac
exit 0
STUB
chmod +x "$tmp/bin/gh"; export PATH="$tmp/bin:$PATH"
fresh() { export GH_STATE="$tmp/st.$1"; rm -rf "$GH_STATE"; mkdir -p "$GH_STATE/issues"; }
check() { # <name> <want-exit> <want-regex> <cmd...>
  local name=$1 want=$2 re=$3; shift 3; local out code
  out="$("$@" 2>&1)"; code=$?
  if [ "$code" != "$want" ] || ! grep -qE -- "$re" <<<"$out"; then
    failures=$((failures + 1)); echo "FAIL $name: exit $code (want $want), output:"; sed 's/^/    /' <<<"$out"; fi
}
refute() { # <name> <regex> <file>: the file must not match
  if [ -f "$3" ] && grep -qE -- "$2" "$3"; then failures=$((failures + 1)); echo "FAIL $1: found $2"; fi
}

PLAN="$tmp/plan.yml"
cat > "$PLAN" <<'Y'
epic: 900
mode: issue
tracker: github
goal: "Ship the thing."
scope:
  - "A part"
out_of_scope: []
dependency_order: "M1, M2, then M3"
risks: []
decisions: []
milestones:
  - id: M1
    title: "First"
    goal: "The first \"deliverable\"."
    acceptance:
      - "It works"
    tests:
      - "scripts/tests/a.test.sh"
    depends: []
    flow: chore
    effort: low
  - id: M2
    title: "Second"
    goal: "The second."
    acceptance:
      - "It also works"
    tests:
      - "b"
    depends: [M1]
    flow: feature
    effort: default
  - id: M3
    title: "Third"
    goal: "The third."
    acceptance:
      - "Done"
    tests:
      - "c"
    depends: [M1, M2]
    flow: bug
    effort: high
Y
check "the plan template validates" 0 '^valid plan$' "$S/schema.sh" validate plan "$PLAN"

# --- plan-tasks.sh ---
fresh a; echo "Epic text" > "$GH_STATE/issues/900.body"; echo OPEN > "$GH_STATE/issues/900.state"
check "dry run lists every task and creates nothing" 0 'CREATE M1 First \[flow:chore,effort:low\] blocked-by: -' "$S/plan-tasks.sh" "$PLAN"
check "dry run shows the dependencies" 0 'CREATE M3 Third \[flow:bug,effort:high\] blocked-by: M1,M2' "$S/plan-tasks.sh" "$PLAN"
check "dry run says so" 0 'PLAN_TASKS 0 created, 0 existing, 3 total \(dry run\)' "$S/plan-tasks.sh" "$PLAN"
refute "dry run makes no issue" 'issue create|issue edit|label create' "$GH_STATE/gh.log"
check "apply creates one task per milestone" 0 'TASK M1 #101 created' "$S/plan-tasks.sh" "$PLAN" --apply
check "apply numbers the rest" 0 'TASK M3 #103 created' bash -c "grep -c . '$GH_STATE/issues/103.body' >/dev/null && echo 'TASK M3 #103 created'"
check "the body carries the marker, the parent and the dependencies" 0 'plan-task:900:M3.*' bash -c "grep -q 4 < <(grep -E 'plan-task:900:M3|Parent: #900|Blocked by: #101|Blocked by: #102' '$GH_STATE/issues/103.body' | wc -l) && echo 'plan-task:900:M3 ok'"
check "the body is the issue template" 0 '^## Acceptance$' grep -x '## Acceptance' "$GH_STATE/issues/101.body"
check "the quoted text survives" 0 'The first "deliverable"' grep -F 'The first "deliverable"' "$GH_STATE/issues/101.body"
check "tasks get flow and effort labels" 0 '^103 --label flow:bug$' grep -x '103 --label flow:bug' "$GH_STATE/labels.log"
check "high effort is labelled" 0 '^103 --label effort:high$' grep -x '103 --label effort:high' "$GH_STATE/labels.log"
check "default effort sets no effort label" 0 '^0$' bash -c "grep -c '^102 --label effort' '$GH_STATE/labels.log'; true"
check "the epic lists the tasks" 0 '- \[ \] #102 M2 Second' grep -F -- '- [ ] #102 M2 Second' "$GH_STATE/issues/900.body"
check "the epic keeps its own text" 0 '^Epic text$' grep -x 'Epic text' "$GH_STATE/issues/900.body"
check "sub-issue and blocked-by links are made" 0 'issues/900/sub_issues' grep -F 'issues/900/sub_issues' "$GH_STATE/gh.log"
check "blocked-by link of M2" 0 'issues/102/dependencies/blocked_by' grep -F 'issues/102/dependencies/blocked_by' "$GH_STATE/gh.log"
check "a re-run finds them all" 0 'PLAN_TASKS 0 created, 3 existing, 3 total' "$S/plan-tasks.sh" "$PLAN" --apply
check "a re-run creates no duplicate" 0 '^3$' bash -c "ls '$GH_STATE/issues'/*.body | wc -l | awk '{print \$1-1}'"
check "a re-run keeps the epic list once" 0 '^3$' bash -c "grep -c '^- \[ \] #' '$GH_STATE/issues/900.body'"
sed -i 's/- \[ \] #101/- [x] #101/' "$GH_STATE/issues/900.body"
"$S/plan-tasks.sh" "$PLAN" --apply >/dev/null
check "a ticked item stays ticked" 0 '- \[x\] #101' grep -F -- '- [x] #101' "$GH_STATE/issues/900.body"
check "a dry run after it shows the tasks exist" 0 'TASK M2 #102 exists' "$S/plan-tasks.sh" "$PLAN"

sed 's/depends: \[M1\]/depends: [M3]/' "$PLAN" > "$tmp/later.yml"
check "a dependency on a later milestone is refused" 2 'M2: depends on M3, which is not an earlier milestone' "$S/plan-tasks.sh" "$tmp/later.yml"
sed 's/flow: bug/flow: plan/' "$PLAN" > "$tmp/planflow.yml"
check "a task never runs the plan flow" 2 'M3: a task never runs the plan flow' "$S/plan-tasks.sh" "$tmp/planflow.yml"
sed 's/tracker: github/tracker: jira/' "$PLAN" > "$tmp/jira.yml"
check "jira without a project is refused" 2 'jira needs jira_project' "$S/plan-tasks.sh" "$tmp/jira.yml"
sed 's/tracker: github/tracker: jira\njira_project: ABC/' "$PLAN" > "$tmp/jira.yml"
check "jira dry run lists the tasks" 0 'JIRA ABC M2 Second flow:feature depends:M1' "$S/plan-tasks.sh" "$tmp/jira.yml"
fresh j
check "jira apply creates no GitHub issue" 3 'PLAN_TASKS_JIRA' "$S/plan-tasks.sh" "$tmp/jira.yml" --apply
refute "jira apply made no issue" 'issue create' "$GH_STATE/gh.log"

# --- issue.sh: the last milestone task closes the epic ---
fresh b
cat > "$GH_STATE/issues/900.body" <<'B'
Epic text
<!-- plan:status --> plan: done, milestones: 0/2
<!-- plan:tasks:start -->
- [ ] #101 M1 First
- [ ] #102 M2 Second
<!-- plan:tasks:end -->
B
echo OPEN > "$GH_STATE/issues/900.state"
for n in 101 102; do printf 'Parent: #900\n<!-- plan-task:900:M%s -->\n' "$((n - 100))" > "$GH_STATE/issues/$n.body"; echo OPEN > "$GH_STATE/issues/$n.state"; done
echo 55 > "$GH_STATE/prs-101"
# gh issue close marks the task closed in the stub, as GitHub does
check "closing a task that is not the last updates the epic" 0 'EPIC_PROGRESS #900 1/2' "$S/issue.sh" done 101 55
check "the status line counts the closed tasks" 0 'plan: done, milestones: 1/2' grep -F 'milestones: 1/2' "$GH_STATE/issues/900.body"
check "the epic stays open" 0 '^OPEN$' cat "$GH_STATE/issues/900.state"
check "closing the last task closes the epic" 0 'EPIC_CLOSED #900' "$S/issue.sh" done 102 56
check "the epic is closed" 0 '^CLOSED$' cat "$GH_STATE/issues/900.state"
check "the epic comment lists the PRs" 0 'issue close 900 .*Merged PRs: #55, #56\.' cat "$GH_STATE/gh.log"
check "the status line reads n/n" 0 'milestones: 2/2' grep -F 'milestones: 2/2' "$GH_STATE/issues/900.body"
# the plan is not done: closing tasks never closes the epic
fresh c
printf 'Epic\n<!-- plan:tasks:start -->\n- [ ] #101 M1 First\n<!-- plan:tasks:end -->\n' > "$GH_STATE/issues/900.body"; echo OPEN > "$GH_STATE/issues/900.state"
printf '<!-- plan-task:900:M1 -->\n' > "$GH_STATE/issues/101.body"; echo OPEN > "$GH_STATE/issues/101.state"
check "an epic whose plan is not done is left alone" 0 'ISSUE_CLOSED #101' "$S/issue.sh" done 101 55
check "the epic of an unfinished plan stays open" 0 '^OPEN$' cat "$GH_STATE/issues/900.state"
# a task with no epic
fresh d
echo "plain" > "$GH_STATE/issues/7.body"; echo OPEN > "$GH_STATE/issues/7.state"
check "a task without an epic only closes itself" 0 '^ISSUE_CLOSED #7$' "$S/issue.sh" done 7 1
# a sub-issue parent without the marker
fresh e
printf 'Epic\n<!-- plan:status --> plan: done, milestones: 0/1\n<!-- plan:tasks:start -->\n- [ ] #101 M1\n<!-- plan:tasks:end -->\n' > "$GH_STATE/issues/900.body"; echo OPEN > "$GH_STATE/issues/900.state"
echo plain > "$GH_STATE/issues/101.body"; echo OPEN > "$GH_STATE/issues/101.state"; echo 900 > "$GH_STATE/parent-101"
check "the sub-issue parent counts as the epic" 0 'EPIC_CLOSED #900' "$S/issue.sh" done 101 5
# a `#n` outside the task list lines (prose in the marked block) is no task
fresh h
printf 'Epic\n<!-- plan:status --> plan: done, milestones: 0/1\n<!-- plan:tasks:start -->\nSee #777 for context.\n- [ ] #101 M1 First (after #888)\n<!-- plan:tasks:end -->\n' > "$GH_STATE/issues/900.body"; echo OPEN > "$GH_STATE/issues/900.state"
printf '<!-- plan-task:900:M1 -->\n' > "$GH_STATE/issues/101.body"; echo OPEN > "$GH_STATE/issues/101.state"
check "only task-list lines count as tasks" 0 'EPIC_CLOSED #900' "$S/issue.sh" done 101 5
# the plan unit's close step never closes the epic
fresh f
printf 'Epic\n<!-- plan:tasks:start -->\n<!-- plan:tasks:end -->\n' > "$GH_STATE/issues/900.body"; echo OPEN > "$GH_STATE/issues/900.state"
check "issue plan sets the status and says so" 0 'ISSUE_PLAN_DONE #900 3' "$S/issue.sh" plan 900 3
check "issue plan writes plan: done and 0/3" 0 'plan: done, milestones: 0/3' cat "$GH_STATE/issues/900.body"
check "issue plan leaves the epic open" 0 '^OPEN$' cat "$GH_STATE/issues/900.state"
check "issue plan labels it plan:done" 0 'add-label plan:done' cat "$GH_STATE/gh.log"
check "issue accepts the plan flow" 0 'ISSUE_FLOW #900 plan' "$S/issue.sh" flow 900 plan
check "issue plan needs the task count" 2 'Usage' "$S/issue.sh" plan 900

# --- handoff-check.sh for a plan ledger ---
fresh g
cd "$ROOT"
mkdir -p "$tmp/gitroot"
G="$tmp/gitroot"; git init -q -b main "$G/origin.git" --bare; git clone -q "$G/origin.git" "$G/wt" 2>/dev/null
( cd "$G/wt" && git config user.email t@e && git config user.name t && echo s > s && git add -A && git commit -qm s && git push -q origin main ) >/dev/null 2>&1
cd "$G/wt"
ledger="$G/wt/plan.yml"; mkdir -p "$G/wt/.git/info"; echo plan.yml >> .git/info/exclude
mk() { # <milestone task cells...>
  { echo 'flow: plan'; echo 'issue: 900'; echo 'worktree_branch: main'; echo 'phase: done'; echo 'next_step: none'; echo 'prs: []'
    if [ $# -eq 0 ]; then echo 'milestones: []'; else echo 'milestones:'; fi
    local i=0; for c in "$@"; do i=$((i + 1)); printf '  - id: M%s\n    tasks: "%s"\n    tier: light\n    deliverable: x\n    state: done\n' "$i" "$c"; done
    echo 'tasks:'; printf '  - id: P\n    unit: u\n    model: sonnet\n    effort: medium\n    executes: unit\n    state: done\n    gates:\n'
    printf '      - {gate: review, status: run, result: clean}\n      - {gate: scoped-gate, status: excluded, reason: no code}\n'
    echo 'decisions: []'; echo 'handover: None.'; echo 'escalation: None.'; echo 'followups: []'; } > "$ledger"
}
echo OPEN > "$GH_STATE/issues/900.state"; echo e > "$GH_STATE/issues/900.body"
mk 'task 101' 'task 102'
check "plan handoff passes with the epic open and no PR" 0 '^OK$' "$S/handoff-check.sh" "$ledger"
echo CLOSED > "$GH_STATE/issues/900.state"
check "plan handoff fails when the epic was closed" 1 'epic #900 is CLOSED' "$S/handoff-check.sh" "$ledger"
echo OPEN > "$GH_STATE/issues/900.state"; mk 'task 101' '-'
check "plan handoff fails when a milestone has no task" 1 'milestone M2 has no task' "$S/handoff-check.sh" "$ledger"
mk 'task ABC-12' 'task ABC-13'
check "plan handoff accepts Jira keys as tasks" 0 '^OK$' "$S/handoff-check.sh" "$ledger"
mk
check "plan handoff fails with no milestone" 1 'lists no milestone' "$S/handoff-check.sh" "$ledger"
mk 'task 101'; "$S/schema.sh" new plan-done | awk '/^prs:/ { print "prs: []"; skip = 1; next } skip && /^ / { next } { skip = 0; print }' >"$tmp/pd.yml"
check "a plan-done message validates" 0 '^valid plan-done$' "$S/schema.sh" validate plan-done "$tmp/pd.yml"
check "plan handoff reads a plan-done message without a SHA" 0 '^OK$' "$S/handoff-check.sh" "$ledger" --done "$tmp/pd.yml"
printf 'tokens: "Tokens: #900 flow=plan input=1"\nwall: "Wall: #900 flow=plan wall_s=60 work=60"\n' >>"$tmp/pd.yml"
check "a plan-done message carries both measurement lines" 0 '^OK$' "$S/handoff-check.sh" "$ledger" --done "$tmp/pd.yml"
sed -i 's/^epic_open: true/epic_open: false/' "$tmp/pd.yml"
check "plan handoff fails on a done message that closed the epic" 1 'epic_open is not true' "$S/handoff-check.sh" "$ledger" --done "$tmp/pd.yml"
check "receive picks plan-done by flow" 0 '^ok plan-done u2485$' "$S/schema.sh" receive "$tmp/pd.yml"

echo "plan flow suite: $failures failure(s)"
exit $((failures > 0))
