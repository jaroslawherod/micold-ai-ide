# The verdict on the failed checks of this branch's open pull request (ci/flakes.yaml and the job logs), for the step
# that acts on it. A verdict is no failed attempt, so every verdict ends with 0, also CODE; without one it ends with 2.
branch="$(git branch --show-current)"
pr="$(gh api "repos/{owner}/{repo}/pulls?state=open&head={owner}:$branch" -q '.[0].number // empty')" || pr=""
[ -n "$pr" ] || { echo "no open pull request of $branch: no verdict"; exit 2; }
verdict="$(scripts/ci/ci-triage.sh "$pr")"
printf '%s\n' "$verdict"
grep -qE '"overall": *"(NONE|INFRA|KNOWN_FLAKE|CODE)"' <<<"$verdict" || exit 2
echo "In the classes of the next step: CODE is code, KNOWN_FLAKE is known flaky (the issue the verdict names), INFRA is CI trouble. Class a failed check that the verdict lacks yourself."
