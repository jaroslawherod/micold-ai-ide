#!/usr/bin/env bash
# PreToolUse(Bash) hook: enforces speckit-autopilot's hard rules in code, not just in prose.
#
# A no-op unless the command's directory is on a branch that an autopilot ledger names
# (specs/*/autopilot.md, specs/*/autopilot-*.md, specs/*/bugs/*.autopilot.md or specs/quick/*.autopilot.md). There it blocks, with exit 2 and the
# reason on stderr (Claude Code shows it to the agent):
#   gh pr merge --delete-branch or --admin     the IDE owns cleanup; --admin bypasses the gate
#   any other gh pr merge at command position  use wait-merge.sh: it checks the review verdict's head
#   git worktree remove                        the user removes the worktree
#   gh pr merge|close|review|comment|edit|ready|reopen <n>, wait-merge.sh <n>
#                                              when #<n> is not this flow's: not in the ledger and
#                                              not from this branch
#   gh api writes that merge a PR              use wait-merge.sh
#   git push --force, --force-with-lease, -f, +<refspec>
#                                              branches take main by merge, never by rebase: a
#                                              rewrite orphans the commits review verdicts name
# And, for a subagent of a run (also one preparing a later milestone in another worktree):
#   a foreground Bash call with a timeout over 250 s, other than hold.sh
#                                              a subagent's prompt cache lasts 5 minutes; a longer
#                                              wait re-writes its whole context. Detach and hold.
# A push needs no local gate: GitHub Actions on the PR is the merge gate (wait-merge.sh checks it).
set -uo pipefail
in=$(cat)
cmd=$(jq -r '.tool_input.command // empty' <<<"$in")

IFS=$'\t' read -r agent tmo bg hcwd < <(jq -r '[(.agent_id // "-"), (.tool_input.timeout // 0),
  (.tool_input.run_in_background // false), (.cwd // ".")] | @tsv' <<<"$in") || true
if [ "${agent:--}" != - ] && [ "${bg:-false}" != true ] && [ "${tmo:-0}" -gt 250000 ] 2>/dev/null &&
   [[ ! $cmd =~ hold\.sh ]]; then
  . "$(dirname "$0")/ledger-of.sh"
  if [ -n "$(run_ledger "$hcwd")" ]; then
    printf 'autopilot gate: %s\n' "a foreground call may wait 250 s at most (timeout $tmo ms): your prompt cache expires after 5 idle minutes and the next call re-writes your whole context. Start it detached (setsid nohup … >\"\$log\" 2>&1 &) and wait with scripts/autopilot/hold.sh \"\$log\" (rules/waiting.md)." >&2
    exit 2
  fi
fi
[[ $cmd =~ (gh[[:space:]]+(pr|api)|wait-merge\.sh|git[[:space:]].*(push|worktree)) ]] || exit 0

cd "$(jq -r '.cwd // "."' <<<"$in")" 2>/dev/null || exit 0
re_gitdir='git[[:space:]]+-C[[:space:]]+([^[:space:]]+)'
if [[ $cmd =~ $re_gitdir ]]; then cd "${BASH_REMATCH[1]}" 2>/dev/null || exit 0; fi
top=$(git rev-parse --show-toplevel 2>/dev/null) && cd "$top" || exit 0
b=$(git branch --show-current 2>/dev/null)
[ -n "$b" ] || exit 0
ledger=$(grep -lxF -e "- **Worktree branch**: $b" -e "worktree_branch: $b" specs/*/autopilot.md specs/*/autopilot-*.md specs/*/bugs/*.autopilot.md specs/quick/*.autopilot.md specs/*/autopilot.yml specs/*/autopilot-*.yml specs/*/bugs/*.autopilot.yml specs/quick/*.autopilot.yml 2>/dev/null | head -1)
[ -n "$ledger" ] || exit 0

deny() { printf 'autopilot gate: %s\n' "$*" >&2; exit 2; }

if [[ $cmd =~ gh[[:space:]]+pr[[:space:]]+merge([^\;\&\|]*) ]]; then
  args=${BASH_REMATCH[1]}
  [[ $args =~ --delete-branch|(^|[[:space:]])-d([[:space:]]|$) ]] &&
    deny "never pass --delete-branch: the user removes the worktree in micold IDE, which cleans up the branch."
  [[ $args =~ --admin ]] && deny "never merge with --admin: merge on green through scripts/autopilot/wait-merge.sh."
fi
# A direct merge skips the review-verdict guard; only a command-position `gh pr merge` (not --help or quoted text).
nl=$'\n'
re_merge="(^|[;&|(${nl}{!]|[[:space:]](then|do|else|xargs|exec|command|time))[[:space:]]*gh[[:space:]]+pr[[:space:]]+merge(([[:space:]]+(--help|-h))?([[:space:]]|\$))"
rest=$cmd
while [[ $rest =~ $re_merge ]]; do
  [ -n "${BASH_REMATCH[4]}" ] ||
    deny "do not run gh pr merge: use scripts/autopilot/wait-merge.sh <pr> [--squash], which refuses a merge whose review verdict is for another head."
  rest=${rest#*"${BASH_REMATCH[0]}"}
done
[[ $cmd =~ git([[:space:]]+-C[[:space:]]+[^[:space:]]+)?[[:space:]]+worktree[[:space:]]+remove ]] &&
  deny "never remove a worktree: the user removes it in micold IDE."
if [[ $cmd =~ gh[[:space:]]+api ]]; then
  [[ $cmd =~ (mergePullRequest|/pulls/[0-9]+/merge) ]] && deny "do not merge through gh api; use scripts/autopilot/wait-merge.sh."
  exit 0
fi

re_pr='(gh[[:space:]]+pr[[:space:]]+(merge|close|review|comment|edit|ready|reopen)|wait-merge\.sh)[[:space:]]+#?([0-9]+)'
if [[ $cmd =~ $re_pr ]]; then
  n=${BASH_REMATCH[3]}
  grep -qE "#$n([^0-9]|$)" "$ledger" && exit 0
  head=$(gh pr view "$n" --json headRefName -q .headRefName 2>/dev/null) || deny "cannot read #$n to check it is this flow's PR."
  [ "$head" = "$b" ] && exit 0
  deny "#$n is not this flow's PR: not in $ledger and not from branch $b. Never merge, review, comment on or close another flow's PR."
fi

# Every `git push` in the command, after any global options (-C <dir>, -c <k=v>, --<option>).
re_push='(^|[[:space:];&|(])git(([[:space:]]+(-[Cc][[:space:]]+[^[:space:]]+|--[^[:space:]]+))*)[[:space:]]+push([^;&|]*)'
re_force='(^|[[:space:]])(--force(-with-lease)?(=[^[:space:]]*)?|-[a-zA-Z]*f[a-zA-Z]*|\+[^[:space:]]+)([[:space:]]|$)'
rest=$cmd
while [[ $rest =~ $re_push ]]; do
  whole=${BASH_REMATCH[0]}; args=${BASH_REMATCH[5]}
  [[ " $args " =~ $re_force ]] && deny "never force-push: bring the branch up to date with 'git merge origin/main' and push fast-forward, so the commits review verdicts name stay reachable."
  rest=${rest#*"$whole"}
done
exit 0
