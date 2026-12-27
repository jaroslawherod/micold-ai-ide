#!/usr/bin/env bash
# Cases for scripts/checks/check-doc-set-complete.sh (#2476): each builds a throwaway repo, commits a base,
# changes it, and runs the check. The one that matters: deleting a required file turns it red.
set -uo pipefail
CHECK="$(git rev-parse --show-toplevel)/scripts/checks/check-doc-set-complete.sh"
failures=0

new_repo() {
  local d; d="$(mktemp -d)"
  (cd "$d" && git init -q -b main && git config user.email t@t && git config user.name t
   mkdir -p specs/001-a specs/002-old .claude/skills/s .claude/agents
   echo spec > specs/001-a/spec.md; echo plan > specs/001-a/plan.md; echo tasks > specs/001-a/tasks.md
   echo plan > specs/002-old/plan.md # an older directory that never had a spec.md
   printf -- '---\nname: s\ndescription: d\n---\nsee [x](x.md)\n' > .claude/skills/s/SKILL.md; echo x > .claude/skills/s/x.md
   printf -- '---\nname: a\ndescription: d\n---\n' > .claude/agents/a.md
   git add -A && git commit -qm base) >/dev/null
  echo "$d"
}
# expect <name> <0|1> <repo> -- the change was made, uncommitted; commit it and run the check
expect() {
  local name="$1" want="$2" d="$3" rc
  (cd "$d" && git add -A && git commit -qm change --allow-empty) >/dev/null
  (cd "$d" && "$CHECK" main HEAD >/dev/null 2>&1; echo $? > .rc); rc="$(cat "$d/.rc")"
  if [ "$rc" = "$want" ]; then echo "ok    $name"; else echo "FAIL  $name want=$want got=$rc"; failures=$((failures + 1)); fi
  rm -rf "$d"
}
run() { # <name> <want> <shell change>
  local d; d="$(new_repo)"; (cd "$d" && git checkout -qb change && eval "$3") >/dev/null 2>&1; expect "$1" "$2" "$d"
}

run "edit a spec"                         0 'echo more >> specs/001-a/spec.md'
run "delete spec.md of a spec dir"        1 'git rm -q specs/001-a/spec.md; echo n > specs/001-a/notes.md'
run "delete plan.md"                      1 'git rm -q specs/001-a/plan.md; echo n >> specs/001-a/spec.md'
run "delete tasks.md"                     1 'git rm -q specs/001-a/tasks.md'
run "older dir without spec.md passes"    0 'echo n >> specs/002-old/plan.md'
run "new dir with spec.md"                0 'mkdir specs/003-n; echo s > specs/003-n/spec.md'
run "new dir without spec.md"             1 'mkdir specs/003-n; echo p > specs/003-n/plan.md'
run "new dir, tasks.md without plan.md"   1 'mkdir specs/003-n; echo s > specs/003-n/spec.md; echo t > specs/003-n/tasks.md'
run "dir removed whole"                   0 'git rm -rq specs/001-a'
run "skill edited"                        0 'echo more >> .claude/skills/s/x.md'
run "skill SKILL.md deleted"              1 'git rm -q .claude/skills/s/SKILL.md; echo y > .claude/skills/s/y.md'
run "skill without description"           1 'printf -- "---\nname: s\n---\n" > .claude/skills/s/SKILL.md'
run "skill linked file deleted"           1 'git rm -q .claude/skills/s/x.md'
run "skill removed whole"                 0 'git rm -rq .claude/skills/s'
run "agent without frontmatter"           1 'echo hi > .claude/agents/a.md'
run "agent edited"                        0 'echo more >> .claude/agents/a.md'
run "unrelated docs change"               0 'mkdir docs; echo x > docs/a.md'

d="$(new_repo)"; (cd "$d" && "$CHECK" main nope >/dev/null 2>&1); [ $? = 2 ] && echo "ok    unknown ref is a usage error" \
  || { echo "FAIL  unknown ref"; failures=$((failures + 1)); }; rm -rf "$d"

[ "$failures" = 0 ] || { echo "$failures failed"; exit 1; }
echo "all passed"
