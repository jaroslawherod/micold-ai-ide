#!/usr/bin/env bash
# The nightly mutants run (#2568): open, or comment on, ONE tracking issue when a mutant survived.
#
#   scripts/ci/mutants-report.sh <dir>     <dir> holds the downloaded `mutants-diff-<shard>/` artifacts
#
# A survivor is a line of `missed.txt` or `timeout.txt` in any shard. None: exit 0, nothing filed (an
# open issue stays for a person to close). Needs REPO, RUN_URL, SHA and GH_TOKEN (gh). Advisory:
# a gh failure never fails the run. Issue label: `mutants-survivor`.
set -uo pipefail
dir="${1:?usage: mutants-report.sh <dir>}"
: "${REPO:?}" "${RUN_URL:?}" "${SHA:?}"
LABEL="mutants-survivor"
TITLE="Surviving mutants on main (nightly)"

survivors="$(find "$dir" \( -name missed.txt -o -name timeout.txt \) -type f -exec cat {} + 2>/dev/null | sed '/^$/d' | sort -u)"
if [ -z "$survivors" ]; then echo "No surviving mutants."; exit 0; fi

body="The nightly mutants run $RUN_URL mutated the Rust changed since the previous nightly (up to \`$SHA\`) and these mutants were not caught (missed or timed out):

\`\`\`
$survivors
\`\`\`
A test is missing or too weak for each line. Add one, or close this if the mutant is equivalent. The next nightly comments here while the issue is open. See docs/development/diff-guardrails.md."
printf '%s\n' "$body"

gh label create "$LABEL" --repo "$REPO" --color fbca04 --description "A nightly mutant survived (#2568)" --force >/dev/null 2>&1 || true
existing="$(gh issue list --repo "$REPO" --state open --label "$LABEL" --json number --jq '.[0].number // empty' 2>/dev/null || true)"
if [ -n "$existing" ]; then
  gh issue comment "$existing" --repo "$REPO" --body "$body" || true
else
  gh issue create --repo "$REPO" --title "$TITLE" --label "$LABEL" --body "$body" || true
fi
exit 0
