#!/usr/bin/env bash
# Shared fixtures of the autopilot shell suites (autopilot.test.sh, run-status.test.sh): a `gh` stub
# on PATH, throwaway repositories, ledger writers and the `check` runner. Source it; it sets
# ROOT, S, failures, cases and tmp, and removes tmp on exit.
#
# `gh` answers from JSON fixtures, so no case touches GitHub:
#   pr-<n>.json          what `gh pr view <n>` sees; pr-<n>.json.<k> replaces it from the k-th view on
#   pr-<n>.merged.json   becomes pr-<n>.json when `gh pr merge <n>` succeeds
#   merge-<n>.fail       `gh pr merge <n>` prints it and fails
#   ready-<n>.fail       `gh pr ready <n>` prints it and fails; else it clears isDraft on every pr-<n> view and adds a
#                        `ready_for_review` event at 11:00 to the timeline (not with ready-<n>.unseen)
#   timeline-<n>.json    what `gh api .../issues/<n>/timeline` sees; none: no event
#   timeline-<n>.fail    that call prints it on stdout and fails, as a real `gh api` does with an error body
#   runs.json            what `gh run list` sees
#   rules.json           what `gh api .../rules/branches/<base>` sees; none: no rule
#   queued               `true` while the PR is in the merge queue (else false)

ROOT="$(git rev-parse --show-toplevel)"
S="$ROOT/scripts/autopilot"
failures=0
cases=0
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

mkdir -p "$tmp/bin"
cat > "$tmp/bin/gh" <<'STUB'
#!/usr/bin/env bash
F="$GH_FIXTURES"
q() { local next=0; while [ $# -gt 0 ]; do [ "$1" = -q ] && { shift; echo "$1"; return; }; shift; done; echo .; }
case "$1 $2" in
  "pr view")
    n="$3"; c=$(( $(cat "$F/count-$n" 2>/dev/null || echo 0) + 1 )); echo "$c" > "$F/count-$n"
    f="$F/pr-$n.json"
    for k in $(seq 1 "$c"); do [ -f "$F/pr-$n.json.$k" ] && f="$F/pr-$n.json.$k"; done
    [ -f "$f" ] || { echo "no pull requests found" >&2; exit 1; }
    jq -r "$(q "$@")" "$f" ;;
  "pr merge")
    n="$3"; echo "$*" >> "$F/gh.log"
    case "$*" in *--disable-auto*) exit 0 ;; esac
    if [ -f "$F/merge-$n.fail" ]; then cat "$F/merge-$n.fail" >&2; exit 1; fi
    for k in "$F/pr-$n.json".*; do [ -f "$k" ] && rm -f "$k"; done
    cp "$F/pr-$n.merged.json" "$F/pr-$n.json" ;;
  "pr comment") echo "$*" >> "$F/gh.log" ;;
  "pr ready")
    n="$3"; echo "$*" >> "$F/gh.log"
    if [ -f "$F/ready-$n.fail" ]; then cat "$F/ready-$n.fail" >&2; exit 1; fi
    for f in "$F/pr-$n.json" "$F/pr-$n.json".*; do [ -f "$f" ] && jq -c '.isDraft = false' "$f" > "$f.x" && mv "$f.x" "$f"; done
    if [ ! -f "$F/ready-$n.unseen" ]; then
      f="$F/timeline-$n.json"; [ -f "$f" ] || echo '[]' > "$f"
      jq -c '. + [{"event":"ready_for_review","created_at":"2026-01-01T11:00:00Z"}]' "$f" > "$f.x" && mv "$f.x" "$f"
    fi
    exit 0 ;;
  "pr list") [ -f "$F/pr-list.json" ] && jq -r "$(q "$@")" "$F/pr-list.json" || echo "" ;;
  "run list") jq -r "$(q "$@")" "$F/runs.json" ;;
  "run view") echo "error[E0308]: mismatched types" ;;
  "auth status") [ -f "$F/auth.fail" ] && exit 1; exit 0 ;;
  "api user") echo me ;;
  "api graphql") echo "$*" >> "$F/gh.log"
    # The merge queue's probe: true while queued; `queue-lands.json` is the PR once the queue merged it.
    case "$*" in *isInMergeQueue*) [ -f "$F/queue-lands.json" ] && cp "$F/queue-lands.json" "$F/pr-5.json"; cat "$F/queued" 2>/dev/null || echo false; exit 0 ;; esac
    [ -f "$F/graphql.fail" ] && { cat "$F/graphql.fail" >&2; exit 1; }
    case "$*" in *"query=query"*) cat "$F/board.json" ;; *addProjectV2ItemById*) echo PVTI_1 ;; esac ;;
  "api -X") echo "$*" >> "$F/gh.log" ;;
  "api repos/"*"/timeline"*)
    n="${2##*/issues/}"; n="${n%%/*}"
    if [ -f "$F/timeline-$n.fail" ]; then cat "$F/timeline-$n.fail"; exit 1; fi
    [ ! -f "$F/timeline-$n.json" ] || jq -r "$(q "$@")" "$F/timeline-$n.json" ;;
  "api repos/"*"/rules/branches/"*) [ ! -f "$F/rules.json" ] || jq -r "$(q "$@")" "$F/rules.json" ;;
  "api repos/"*) echo "$*" >> "$F/gh.log"; [ -f "$F/comments.json" ] && jq -r "$(q "$@")" "$F/comments.json" ;;
  "issue view") jq -r "$(q "$@")" "$F/issue-$3.json" ;;
  "issue create") echo "$*" >> "$F/gh.log"; echo "https://github.com/o/r/issues/42" ;;
  "issue "*|"label create") echo "$*" >> "$F/gh.log" ;;
  *) echo "gh stub: unhandled: $*" >&2; exit 2 ;;
esac
STUB
chmod +x "$tmp/bin/gh"
export PATH="$tmp/bin:$PATH"
unset CLAUDE_PROJECT_DIR  # the hooks fall back to it; a run inside an autopilot session would leak in

# Fresh origin + clone on branch `wt`; echoes the clone path. GH_FIXTURES is per case.
new_repo() {
  local d; d="$(mktemp -d "$tmp/case.XXXX")"
  git init -q --bare -b main "$d/origin.git"
  git clone -q "$d/origin.git" "$d/wt" 2>/dev/null
  (
    cd "$d/wt"
    git config user.email t@example.com; git config user.name t; git config commit.gpgsign false
    git switch -q -c main 2>/dev/null || true
    echo seed > seed.txt; git add -A; git commit -qm seed; git push -q origin main
    git switch -q -c wt
  )
  mkdir -p "$d/fx"
  echo "$d"
}

ledger() {  # ledger <file> <branch> <phase> <pr...>: a YAML ledger with no escalation and two decisions
  local f="$1" b="$2" ph="$3"; shift 3
  yaml_ledger "$f" "$b" "$ph" None. "$@"
}

yaml_ledger() {  # yaml_ledger <file> <branch> <phase> <escalation-text> [<pr>...]: two decisions
  local f="$1" b="$2" ph="$3" esc="$4"; shift 4
  mkdir -p "$(dirname "$f")"
  {
    echo "flow: feature"; echo "issue: 42"; echo "worktree_branch: $b"; echo "supervised: ${SUPERVISED:-false}"
    echo "phase: $ph"; echo "next_step: open PR 2"
    if [ $# -eq 0 ]; then echo "prs: []"; else echo "prs:"; for p in "$@"; do printf '  - pr: %s\n    purpose: x\n    state: merged\n' "$p"; done; fi
    echo "decisions:"; printf '  - id: D1\n    phase: spec\n    question: a\n    answer: b\n    by: agent-resolved\n    evidence: c\n'
    printf '  - id: D2\n    phase: plan\n    question: a\n    answer: b\n    by: user\n    evidence: c\n'
    echo "handover: ${HANDOVER:-None.}"
    echo "escalation: |"; sed 's/^/  /' <<<"$esc"
    echo "followups: []"
  } > "$f"
}

pr_json() { # pr_json <fx> <n> <state> [ci-status ci-conclusion] [mergeable]
  local fx="$1" n="$2" st="$3" s="${4:-}" c="${5:-}" m="${6:-MERGEABLE}" roll='[]'
  [ -n "$s" ] && roll="[{\"name\":\"ci complete\",\"status\":\"$s\",\"conclusion\":\"$c\",\"detailsUrl\":\"https://x/actions/runs/77/job/1\"}]"
  [ "$c" = FAILURE ] && roll="[{\"name\":\"build + test\",\"status\":\"COMPLETED\",\"conclusion\":\"FAILURE\",\"detailsUrl\":\"https://x/actions/runs/77/job/2\"},${roll#[}"
  printf '{"state":"%s","mergeable":"%s","headRefName":"wt","headRefOid":"h1","mergeCommit":{"oid":"abc123"},"statusCheckRollup":%s}\n' \
    "$st" "$m" "$roll"
}

# check <name> <want-exit> <want-output-regex> <cmd...>   (runs in $PWD)
check() {
  local name="$1" want="$2" re="$3"; shift 3
  cases=$((cases + 1))
  local out code
  out="$("$@" 2>&1)"; code=$?
  if [ "$code" != "$want" ] || ! grep -qE -- "$re" <<<"$out"; then
    failures=$((failures + 1))
    echo "FAIL $name: exit $code (want $want), output:"; sed 's/^/    /' <<<"$out"
  fi
}
