# Task: a docs-only PR (merge and CI)

When: a chore's diff is docs-only ([../flows/cost.md](../flows/cost.md)), and when a PR's merge is about to start.

A chore whose diff is docs-only has no test, no TDD
artifact and no prose review round: the unit ran `scripts/checks/check-doc-set-complete.sh` and that is its
whole gate. It still merges on green CI and closes its issue. CI's `classify` agrees: lint, build,
test, coverage, mutants and e2e skip, and `docs check` (which runs the same completeness check) and
`ci complete` decide, in about a minute. A docs-only PR whose CI ran the full pipeline, or a code PR
CI called docs-only, is a mismatch: the unit says so in the PR body ([pr.md](pr.md)); a red
completeness check is real (the missing file is the fix), never a rerun.

Next: [merge.md](merge.md).
