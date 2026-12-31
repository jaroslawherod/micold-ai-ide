#!/usr/bin/env bash
# The drift check of #2484 over the speckit-autopilot skill files and
# scripts/autopilot: clean in the repo, and it fails when a doc or script uses a field, state or kind
# the schemas lack, a schema field is used nowhere, a quoted block is stale or an example is invalid.
set -uo pipefail
ROOT="$(git rev-parse --show-toplevel)"
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
fail=0
ok() { if [ "$2" = "$3" ]; then echo "ok   $1"; else echo "FAIL $1: want [$3] got [$2]"; fail=1; fi; }

ok "the repo has no drift" "$("$ROOT/scripts/autopilot/schema.sh" drift)" "no drift"

# A copy of what the check reads: the schemas, the skill, scripts/autopilot, and the framework's steps, where the
# skill's links to the rubrics lead.
copy() {
  rm -rf "$tmp/r"; mkdir -p "$tmp/r/.claude/skills" "$tmp/r/scripts" "$tmp/r/flow"
  cp -r "$ROOT/.claude/skills/speckit-autopilot" "$tmp/r/.claude/skills/"
  cp -r "$ROOT/flow/steps" "$tmp/r/flow/"
  cp -r "$ROOT/scripts/autopilot" "$tmp/r/scripts/"
  rm -rf "$tmp/r/scripts/autopilot/__pycache__"
}
drift() { "$tmp/r/scripts/autopilot/schema.sh" drift 2>&1; }
R="$tmp/r/.claude/skills"

copy; echo 'Set `state: sleeping` on the row.' >>"$R/speckit-autopilot/tasks/dispatch.md"
ok "a state the schema lacks" "$(drift | grep -c 'dispatch.md: state: sleeping is not in the schema')" "1"

copy; echo 'The unit keeps `flow: epic`.' >>"$R/speckit-autopilot/SKILL.md"
ok "a flow the schema lacks, in SKILL.md" "$(drift | grep -c 'SKILL.md: flow: epic is not')" "1"

copy; echo 'Run `scripts/autopilot/schema.sh validate nokind f`; see `schema:done.nosuch`.' >>"$R/speckit-autopilot/tasks/pr.md"
out="$(drift)"
ok "a kind the schema lacks" "$(grep -c 'names no schema kind' <<<"$out")" "1"
ok "a field the schema lacks" "$(grep -c 'schema:done.nosuch.: the schema has no such field' <<<"$out")" "1"

copy; sed -i 's/^criteria:/criteria_x:/' "$R/speckit-autopilot/schemas/messages.md"; sed -i 's/^| `criteria` |/| `criteria_x` |/' "$R/speckit-autopilot/schemas/messages.md"
ok "a stale generated block" "$(drift | grep -c 'a schema block is out of date')" "1"

copy; printf '\n```yaml\n# schema: done\nmsg: DONE\nunit: u1\n```\n' >>"$R/speckit-autopilot/tasks/handoff.md"
ok "an invalid example" "$(drift | grep -c 'example done: invalid issue: missing')" "1"

copy; printf 'unused_field_zz: {type: string, example: x}\n' | sed 's/^/  /' >>"$R/speckit-autopilot/schemas/clear.yml"
ok "a schema field used nowhere" "$(drift | grep -c 'schema field unused_field_zz is used in no skill file')" "1"

copy; sed -i 's/^  issue: {type: int,/  issue: {type: string,/' "$R/speckit-autopilot/schemas/q.yml"
ok "a shared field with another type" "$(drift | grep -c 'schema q: shared field issue has type string')" "1"

# The plan flow (#2485): plan is a flow, and its template and message are checked like the others.
copy; echo 'The unit runs `flow: plan`.' >>"$R/speckit-autopilot/tasks/dispatch.md"
ok "the plan flow is in the schema" "$(drift)" "no drift"

copy; printf '\n```yaml\n# schema: plan-done\nmsg: DONE\nunit: u1\nissue: 2\nflow: plan\n```\n' >>"$R/speckit-autopilot/tasks/handoff.md"
ok "an invalid plan-done example" "$(drift | grep -c 'example plan-done: invalid mode: missing')" "1"

copy; sed -i 's/^  out_of_scope:/  out_of_scope_zz:/' "$R/speckit-autopilot/schemas/plan.yml"
ok "a renamed plan field is caught" "$(drift | grep -c 'schema field out_of_scope_zz is used in no skill file')" "1"

copy; sed -i 's/^tracker: \[github, jira\]/tracker: [github]/' "$R/speckit-autopilot/schemas/enums.yml"
ok "an enum value the plan blocks list" "$(drift | grep -c "a schema block is out of date")" "2"
exit $fail
