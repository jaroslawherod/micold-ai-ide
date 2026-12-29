#!/usr/bin/env bash
# Fixtures of the verdict suites (verdict-guard.test.sh, premerge-check.test.sh): the shared
# autopilot fixtures, plus a `gh` stub that knows comments and a merge log, and a ledger-bearing
# repository. Source it; it sets what autopilot-fixtures.sh sets and replaces its `gh`, `new_repo`
# and `pr_json`.
#
# `gh` answers from JSON fixtures, so no case touches GitHub:
#   pr-<n>.json          what `gh pr view <n>` sees; a missing file makes `gh pr view` fail; `gh pr
#                        list --head <b>` lists those OPEN on <b>, each with its `number`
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
  "pr list")  # every pr-<n>.json that is OPEN on --head, as objects with `number`
    h="$(while [ $# -gt 0 ]; do [ "$1" = --head ] && { echo "$2"; break; }; shift; done)"
    for f in "$F"/pr-*.json; do
      n="${f##*/pr-}"; n="${n%.json}"; case "$n" in *[!0-9]*|"") continue ;; esac
      jq -c --argjson n "$n" '. + {number: $n}' "$f"
    done | jq -s --arg h "$h" '[.[] | select(.headRefName == $h and .state == "OPEN")]' | jq -r "$(q "$@")" ;;
  "run list") echo "" ;;
  "api repos/"*"/timeline"*) ;;  # never marked ready from draft
  *) echo "gh stub: unhandled: $*" >&2; exit 2 ;;
esac
STUB
chmod +x "$tmp/bin/gh"
# Fresh origin + clone on branch `wt` holding a code commit and a ledger; echoes the clone path.
# The ledger is YAML: a `prs` list, a `milestones` list and an empty `reviews` list; `new_repo valid`
# writes a ledger that `schema.sh validate ledger` accepts.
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
    write_ledger specs/042-x/autopilot.yml wt "${1:-}"
    echo bug > specs/042-x/bugs/b.autopilot.yml
    echo code > code.txt; git add -A; git commit -qm code; git push -q origin wt
  )
  echo "$d"
}

write_ledger() { # write_ledger <file> <branch> [valid]
  {
    echo "flow: feature"
    [ "${3:-}" = valid ] && printf 'issue: 42\nslug: x\ninput: fixture\nlabels: []\neffort: high\nmodel: opus\nsupervised: true\n'
    echo "worktree_branch: $2"
    [ "${3:-}" = valid ] && printf 'started: 2026-12-17\nphase: milestones\nnext_step: merge\n'
    echo "prs:"; printf '  - pr: 7\n    purpose: Design\n    state: open\n'; printf '  - pr: 8\n    purpose: Milestone M1\n    state: open\n'
    echo "milestones:"; printf '  - id: M1\n    tasks: T001\n    pr: 8\n'
    [ "${3:-}" = valid ] && printf '    tier: full\n    deliverable: x\n    state: running\n'
    [ "${3:-}" = valid ] && printf 'tasks:\n  - id: T001\n    unit: m\n    model: opus\n    effort: high\n    executes: unit\n    state: running\n    gates:\n      - gate: g\n        status: run\n        result: ok\ndecisions: []\n'
    echo "reviews: []"
    echo "declined: []"
    [ "${3:-}" = valid ] && printf 'handover: None.\nescalation: None.\nfollowups: []\n'
    return 0
  } > "$1"
}

pr_json() { # pr_json <fx> <n> <head-sha> [branch] [state]
  printf '{"state":"%s","mergeable":"MERGEABLE","headRefName":"%s","baseRefName":"main","comments":[],"headRefOid":"%s","mergeCommit":{"oid":"abc123"},"statusCheckRollup":[{"name":"ci complete","status":"COMPLETED","conclusion":"SUCCESS","detailsUrl":"https://x/runs/7"}]}\n' \
    "${5:-OPEN}" "${4:-wt}" "$3" > "$1/pr-$2.json"
}

head_of() { git rev-parse HEAD; }
record() { "$S/record-verdict.sh" specs/042-x/autopilot.yml "${1:-Review B M1}" "${2:-1}" "${3:-8}" snap "${4:-$(head_of)}" "${5:-CLEAN}"; }
commit_all() { git add -A; git commit -qm "$1"; git push -q origin wt; }
# Advance main by a commit on `origin`, rebase wt onto it (a clean replay) and update origin/wt.
move_base() {
  git switch -q main; echo "base$RANDOM" > "base$RANDOM.txt"; git add -A; git commit -qm base; git push -q origin main
  git switch -q wt; git rebase -q main >/dev/null 2>&1; git push -q -f origin wt
}
# Commit <text> as <file> on main and push it; wt stays checked out.
advance_main() { # advance_main <file> <text>
  git switch -q main; echo "$2" > "$1"; git add -A; git commit -qm "main $1"; git push -q origin main; git switch -q wt
}
# Merge main into wt and push; with <text>, the merge conflicts in code.txt and is resolved to it.
merge_main() { # merge_main [<text>]
  if [ -n "${1:-}" ]; then
    git merge -q --no-ff main -m "merge main" >/dev/null 2>&1; echo "$1" > code.txt; git add -A; git commit -qm "merge main"
  else
    git merge -q --no-ff main -m "merge main" >/dev/null 2>&1
  fi
  git push -q origin wt
}
comments() { [ -f "$d/fx/comments.log" ] && wc -l < "$d/fx/comments.log" || echo 0; }
