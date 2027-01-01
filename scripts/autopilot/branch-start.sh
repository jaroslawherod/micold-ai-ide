#!/usr/bin/env bash
# Put this worktree's branch on the right base before an autopilot unit starts work.
#
# Usage: branch-start.sh [<previous-pr>]
# With <previous-pr>, refuses unless GitHub reports it MERGED, so new work never stacks on an open PR.
#
# Work already merged (every path the branch changed matches origin/main, so a squash merge counts): reset the branch to
# origin/main. Unmerged work from an earlier unit (clarify rounds, a BUG record, close-phase
# milestones): merge origin/main into it. Never rebases: commits already pushed keep their SHAs, so
# review verdicts and the PR's history stay valid and the next push is a fast-forward.
#
# Prints one line: RESET, MERGED, or a refusal (DIRTY, DETACHED, PREVIOUS-PR-OPEN, FETCH-FAILED,
# UNMERGED-FAILED, RESET-FAILED, CONFLICT). Exit 0 on RESET/MERGED, 1 otherwise.
set -uo pipefail

branch="$(git branch --show-current)"
[ -n "$branch" ] || { echo "DETACHED: HEAD is not on a branch"; exit 1; }
if [ -n "$(git status --porcelain)" ]; then
  echo "DIRTY: commit or discard these first:"
  git status --porcelain | sed -n 1,20p
  exit 1
fi
if [ -n "${1:-}" ]; then
  st="$(gh pr view "$1" --json state -q .state 2>/dev/null || echo UNKNOWN)"
  [ "$st" = MERGED ] || { echo "PREVIOUS-PR-OPEN: #$1 is $st"; exit 1; }
fi
git fetch -q origin || { echo "FETCH-FAILED"; exit 1; }
. "$(dirname "$0")/unmerged-of.sh"
unmerged="$(unmerged_count)" || { echo "UNMERGED-FAILED: no origin/main?"; exit 1; }
if [ "$unmerged" -eq 0 ]; then
  git switch -q -C "$branch" origin/main || { echo "RESET-FAILED"; exit 1; }
  echo "RESET $branch to origin/main"
elif git merge -q --no-edit origin/main >/dev/null 2>&1; then
  echo "MERGED origin/main into $branch, $unmerged unmerged commit(s) kept"
else
  echo "CONFLICT: merge stopped. Resolve, run the cheap checks, then git commit --no-edit:"
  git diff --name-only --diff-filter=U
  exit 1
fi
