# #3205 progress (delete before the PR is ready)
Done: scripts/ci/ci-plan.sh narrowings + tests in scripts/tests/ci-plan.test.sh (not yet seen green).
Left: run tests; replay old vs new plan over recent PR runs (jobs, minutes); docs/development/ci-pipeline.md;
PR with protection lost per narrowing, and main-push A/B numbers (coordinator: C for now, main unchanged):
A) main plans e2e by path, Chromium only: ~3,500 of 8,607 main minutes (41%) of last 300 runs.
B) main drops Firefox/WebKit only: ~780 min (9%). Release would dispatch a full run in either case.
Plan reason counts (139 PR runs): full 19 (ci.yml 14, ci-kind-checks 5), run-e2e label 10, whole workspace 73 of 109 others
(packages/protocol ~50, agent-tools.md 36, mise.toml 20, .gitattributes 8). Main: 8/28 pushes pr_proven; PR runs 19,125 min.
