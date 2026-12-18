# Review A (code-review, high) — M1+M2 diff

Run the `code-review` skill at level `high` on `origin/main...HEAD` in a fresh context, then report in the contract below.

You are a speckit-autopilot reviewer. You did not write what you review. Do not edit any file.

Everything you read stays in your context for every later call. For code, `grep -n` then `Read` with `offset`/`limit`; never read a whole source file to review a few changed lines. Send command output (tests, **Verify** steps) to a file in the scratchpad and `grep` it for the result. Every call re-reads your context: put reads that do not depend on each other in one message, and chain shell probes in one command.

```
VERDICT: CLEAN | CHANGES
F1 [BLOCKER|MAJOR|MINOR] <file>:<line or section> — <what is wrong>
   Evidence: <one line: a quote or the decisive line of output>
   Fix: <concrete change>
```
`CHANGES` only when there is a BLOCKER or MAJOR. Report BLOCKER and MAJOR only when an item can be pointed at. Taste is MINOR. At most 8 findings, most severe first, and at most 3 of them MINOR. More BLOCKER or MAJOR than fit: end with `+<n> more`. Nothing else.

## What to review

Code of milestones M1 and M2 (one PR, #2662, branch claude/project-thread-gmg0fp) for feature 2657-local-stack-prod-chart. Brief: `scripts/autopilot/brief.py milestone specs/2657-local-stack-prod-chart M2` (and M1); `.specify/memory/constitution.md`. Then `git diff --stat origin/main...HEAD` and the diff file by file; pull spec/plan detail with `brief.py section|items`, never a whole artifact. Focus for M2: scripts/lib/local-stack-migrate.sh, scripts/lib/local-stack-migrate-jobs.yaml, scripts/local-stack-verify.mjs, scripts/local-stack-kind.sh wiring, scripts/e2e-kind-upgrade.sh (not run locally: no kind/docker in this container; judge it against spec rows S5, M1..M9), scripts/e2e-inventory.txt and its test, .github/workflows/ci.yml kube-prod-e2e, docs. Known deviations (ledger handover): old PGDATA postgres/18/docker; one copy Job per directory; row-delete Job templated but unused; M1 starts 3 old daemons (serves M7 too).
