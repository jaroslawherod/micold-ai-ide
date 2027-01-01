#!/usr/bin/env bash
# Report a flaky test a unit met, once per test (#2742): an open issue for it gets a comment with the
# new run, else one is filed. It reports only: no fix, hunt, quarantine or rerun.
#
#   scripts/ci/flake-report.sh --test <name> --job <job> --run-url <url> --log <file>
#                              [--flake <ci/flakes.yaml id>] [--bugfix]
#
# --flake: the entry ci-triage matched; its open issue is the one, and a closed one is replaced in the
# entry. No entry is ever added. --bugfix: a spec describes the behaviour wrongly (flows/choose.md).
# Prints `FLAKE_ISSUE #<n> new|commented|known` (known: the run is already on the issue), and
# `FLAKES_UPDATED <file>` when an entry changed. Exit 2: bad input or GitHub unreadable, nothing filed.
# Env: CI_FLAKES (default ci/flakes.yaml of this script's repo). Tested by scripts/tests/flake-report.test.sh.
set -uo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
flakes_file="${CI_FLAKES:-$here/../../ci/flakes.yaml}"
die() { echo "flake-report: $*" >&2; exit 2; }
usage="usage: flake-report.sh --test <name> --job <job> --run-url <url> --log <file> [--flake <id>] [--bugfix]"

name="" job="" url="" log="" flake="" type=chore flow=chore
while [ $# -gt 0 ]; do
  case $1 in
    --bugfix) type=bug flow=bugfix; shift; continue ;;
    --test | --job | --run-url | --log | --flake) [ $# -ge 2 ] || die "$usage" ;;
    *) die "$usage" ;;
  esac
  case $1 in --test) name=$2 ;; --job) job=$2 ;; --run-url) url=$2 ;; --log) log=$2 ;; --flake) flake=$2 ;; esac
  shift 2
done
[ -n "$name" ] && [ -n "$job" ] && [ -n "$url" ] && [ -f "$log" ] || die "$usage"

entry_issue="" # the number the --flake entry links
if [ -n "$flake" ]; then
  entry_issue="$(awk -v want="$flake" '
    $1 == "-" && $2 == "id:" { on = ($3 == want) }
    on && $1 == "issue:" { n = $2; sub(/.*[#\/]/, "", n); gsub(/[^0-9]/, "", n); print n; exit }' "$flakes_file")"
  [ -n "$entry_issue" ] || die "no entry $flake with an issue in $flakes_file"
fi

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# The lines from the first mention of the test, else the log's tail.
excerpt() {
  local at
  at="$(grep -n -m1 -F -e "$name" "$log" | cut -d: -f1)"
  if [ -n "$at" ]; then awk -v from="$((at > 3 ? at - 3 : 1))" 'NR >= from && NR < from + 30' "$log"; else tail -n 30 "$log"; fi \
    | sed -E 's/\x1b\[[0-9;]*m//g' | cut -c1-300
}
# The run, as the comment on an existing issue and the evidence of a new one.
evidence() {
  printf 'Job: %s\nRun: %s\n\n~~~~text\n' "$job" "$url"
  excerpt
  printf '~~~~\n'
}
view() { gh issue view "$1" --json state,body,comments 2>/dev/null || die "cannot read issue #$1"; }

found=""
if [ -n "$entry_issue" ]; then
  seen="$(view "$entry_issue")" || exit 2
  [ "$(jq -r .state <<<"$seen")" != OPEN ] || found=$entry_issue
fi
if [ -z "$found" ]; then
  open="$(gh issue list --state open --label area:flaky-test --limit 500 --json number,title,body 2>/dev/null)" \
    || die "cannot list the open flaky-test issues"
  # Our marker first, then the test's whole name in a title, then in a body.
  found="$(jq -r --arg t "$name" '
    # The name with no word character on either side: plain text, as a test name may hold any symbol.
    def names: split($t) as $p | any(range(($p | length) - 1);
      ($p[.] | test("[A-Za-z0-9_-]$") | not) and ($p[. + 1] | test("^[A-Za-z0-9_-]") | not));
    sort_by(.number)
    | ([.[] | select((.body // "") | contains("<!-- flaky-test: \($t) -->"))]
       + [.[] | select(.title | names)]
       + [.[] | select((.body // "") | names)])
    | .[0].number // empty' <<<"$open")" || die "cannot search the open flaky-test issues"
  [ -z "$found" ] || { seen="$(view "$found")" || exit 2; }
fi

if [ -n "$found" ]; then
  n=$found
  # The URL followed by a non-digit: run 5 is not run 51.
  texts="$(jq -r '.body, .comments[].body' <<<"$seen")"
  if grep -qE -e "$(sed 's/[][\.*^$()+?{}|]/\\&/g' <<<"$url")([^0-9]|\$)" <<<"$texts"; then
    state=known
  else
    { echo "Seen again."; echo; evidence; } >"$work/body.md"
    gh issue comment "$n" --body-file "$work/body.md" >/dev/null || die "cannot comment on issue #$n"
    state=commented
  fi
else
  {
    printf '<!-- flaky-test: %s -->\n## Goal\n\n`%s` fails now and then in CI, so a red no longer means the change is broken. It should pass every time for a sound change.\n\n' "$name" "$name"
    printf '## Scope\n\nThe cause of this one flake. Out of scope: other tests, and skipping, disabling or only slowing it.\n\n'
    printf '## Acceptance\n\n- `%s` passes 200 times in a row under load, or `ci/flakes.yaml` records its signature with this issue when nothing reproduces\n\n' "$name"
    printf '## Depends\n\n[]\n\n## Context\n\nFiled by a unit that met the flake; it did not investigate it. Procedure: the flake-hunt task of speckit-autopilot.\n\n'
    evidence
  } >"$work/body.md"
  for label in "$type" "flow:$flow" area:flaky-test; do gh label create "$label" >/dev/null 2>&1 || true; done
  made="$(gh issue create --title "Flaky test: $name" --body-file "$work/body.md" --label "$type,flow:$flow,area:flaky-test")" \
    || die "cannot create the issue"
  n=${made##*/}
  [[ $n =~ ^[0-9]+$ ]] || die "no issue number in '$made'"
  state=new
fi

if [ -n "$entry_issue" ] && [ "$entry_issue" != "$n" ]; then
  awk -v want="$flake" -v old="$entry_issue" -v new="$n" '
    $1 == "-" && $2 == "id:" { on = ($3 == want) }
    on && $1 == "issue:" { sub("#" old, "#" new); sub("/issues/" old, "/issues/" new) }
    { print }' "$flakes_file" >"$work/flakes.yaml" && cat "$work/flakes.yaml" >"$flakes_file" || die "cannot update $flakes_file"
  echo "FLAKES_UPDATED $flakes_file"
fi
echo "FLAKE_ISSUE #$n $state"
