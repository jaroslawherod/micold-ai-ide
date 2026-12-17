#!/usr/bin/env bash
# Fixtures of the verdict suites (verdict-guard.test.sh, premerge-check.test.sh): the shared
# autopilot fixtures, plus a `gh` stub that knows comments and a merge log, and a ledger-bearing
# repository. Source it; it sets what autopilot-fixtures.sh sets and replaces its `gh`, `new_repo`
# and `pr_json`.
#
# `gh` answers from JSON fixtures, so no case touches GitHub:
#   pr-<n>.json          what `gh pr view <n>` sees; a missing file makes `gh pr view` fail
#   pr-<n>.merged.json   becomes pr-<n>.json when `gh pr merge <n>` succeeds
#   merge.log            the arguments of every `gh pr merge`
#   comments.log         the body of every `gh pr comment` (it also lands in pr-<n>.json)
#   comment-fail         when present, `gh pr comment` fails
#   comment-reads.log    one line per `gh pr view <n> --json comments`

. "$(git rev-parse --show-toplevel)/scripts/tests/lib/autopilot-fixtures.sh"  # ROOT, S, tmp, check, PATH
cat > "$tmp/bin/gh" <<'STUB'
#!/usr/bin/env bash
F="$GH_FIXTURES"
q() { while [ $# -gt 0 ]; do [ "$1" = -q ] && { shift; echo "$1"; return; }; shift; done; echo .; }
case "$1 $2" in
  "pr view")
    f="$F/pr-$3.json"
    case "$*" in *"--json comments"*) echo "$*" >> "$F/comment-reads.log" ;; esac
    [ -f "$f" ] || { echo "no pull requests found" >&2; exit 1; }
    jq -r "$(q "$@")" "$f" ;;
  "pr merge")
    echo "$*" >> "$F/merge.log"
    cp "$F/pr-$3.merged.json" "$F/pr-$3.json" ;;
  "pr comment")
    [ -f "$F/comment-fail" ] && exit 1
    b="$(while [ $# -gt 0 ]; do [ "$1" = --body ] && { echo "$2"; break; }; shift; done)"
    echo "$b" >> "$F/comments.log"
    f="$F/pr-$3.json"; jq --arg b "$b" '.comments += [{body:$b}]' "$f" > "$f.new" && mv "$f.new" "$f" ;;
  "run list") echo "" ;;
  *) echo "gh stub: unhandled: $*" >&2; exit 2 ;;
esac
STUB
chmod +x "$tmp/bin/gh"
# Fresh origin + clone on branch `wt` holding a code commit and a ledger; echoes the clone path.
# The ledger is YAML: a `prs` list, a `milestones` list and an empty `reviews` list.
new_repo() {
  local d; d="$(mktemp -d "$tmp/case.XXXX")"
  git init -q --bare -b main "$d/origin.git"
  git clone -q "$d/origin.git" "$d/wt" 2>/dev/null
  mkdir -p "$d/fx"
  (
    cd "$d/wt"
    git config user.email t@example.com; git config user.name t; git config commit.gpgsign false
    git switch -q -c main 2>/dev/null || true
    echo seed > seed.txt; git add -A; git commit -qm seed; git push -q origin main
    git switch -q -c wt
    mkdir -p specs/042-x/bugs
    write_ledger specs/042-x/autopilot.yml wt
    echo bug > specs/042-x/bugs/b.autopilot.yml
    echo code > code.txt; git add -A; git commit -qm code; git push -q origin wt
  )
  echo "$d"
}

write_ledger() { # write_ledger <file> <branch>
  {
    echo "flow: feature"; echo "worktree_branch: $2"
    echo "prs:"; printf '  - pr: 7\n    purpose: Design\n    state: open\n'; printf '  - pr: 8\n    purpose: Milestone M1\n    state: open\n'
    echo "milestones:"; printf '  - id: M1\n    tasks: T001\n    pr: 8\n'
    echo "reviews: []"
    echo "declined: []"
  } > "$1"
}

pr_json() { # pr_json <fx> <n> <head-sha> [branch] [state]
  printf '{"state":"%s","mergeable":"MERGEABLE","headRefName":"%s","baseRefName":"main","comments":[],"headRefOid":"%s","mergeCommit":{"oid":"abc123"},"statusCheckRollup":[{"name":"ci complete","status":"COMPLETED","conclusion":"SUCCESS","detailsUrl":"https://x/runs/7"}]}\n' \
    "${5:-OPEN}" "${4:-wt}" "$3" > "$1/pr-$2.json"
}
