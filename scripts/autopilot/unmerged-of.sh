#!/usr/bin/env bash
# Source this: `. "$(dirname "$0")/unmerged-of.sh"`. One answer to "is this branch's work on main?".
#
# unmerged_count prints how many commits origin/main..HEAD hold that are not on origin/main, or 0
# when every path the branch changed already matches origin/main. Compares trees, not commits:
# `git cherry` pairs commits one to one, so a squash-merged multi-commit branch shows every commit as
# unmerged. NUL-separated names (a name may need quoting), literal pathspecs (a name may look like
# `:(top)x`), and a temp file because `$(...)` drops NULs. Needs a fetched origin/main.
# On failure prints the reason on stderr and returns 1.
unmerged_count() {
  local base tmp path
  local -a changed=()
  base="$(git merge-base origin/main HEAD)" || { echo "git merge-base origin/main HEAD failed" >&2; return 1; }
  tmp="$(mktemp)"
  if ! git -c core.quotePath=false diff -z --no-renames --name-only "$base" HEAD >"$tmp"; then
    rm -f "$tmp"; echo "git diff $base HEAD failed" >&2; return 1
  fi
  # A read loop, not mapfile: this runs under macOS bash 3.2 too.
  while IFS= read -r -d '' path; do changed+=("$path"); done <"$tmp"
  if [ "${#changed[@]}" -eq 0 ]; then rm -f "$tmp"; echo 0; return 0; fi
  if ! git --literal-pathspecs diff -z --no-renames --name-only origin/main HEAD -- "${changed[@]}" >"$tmp"; then
    rm -f "$tmp"; echo "git diff origin/main HEAD failed" >&2; return 1
  fi
  if [ -s "$tmp" ]; then git rev-list --count origin/main..HEAD; else echo 0; fi
  rm -f "$tmp"
}
