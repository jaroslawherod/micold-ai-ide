# Task: a chore (chore unit)

When: the chore flow starts. The scope is the issue's text. No spec, plan or tasks.

1. **Ledger.** Create it with `scripts/autopilot/schema.sh new ledger flow=<flow> issue=<n> slug=<slug> worktree_branch=<branch> input="<prompt>"` (add `supervised=true` for a supervised run; [../schemas/formats.md](../schemas/formats.md))
   as `specs/quick/<YYYY-MM-DD>-<issue>-<slug>.autopilot.yml`, `flow: chore`, `issue` and
   `input` from your prompt, one `milestones` row `C`, and one `tasks` row `C` with its gate list ([gate.md](gate.md)). The directory is gitignored: the ledger is
   never committed. Also write the `model` field and the chore's kind, **docs-only** or **CI or
   scripts** ([../flows/cost.md](../flows/cost.md)), decided from the issue's paths; the bot's
   expected flow is confirmed or overridden here.
   `schema.sh new ledger` seeds example rows (`pr: 2550`, `milestones[0].id: M1`): overwrite them
   with real values (`milestones[0].id: C`, valid `state` such as `ci` — not `pr-open`) before
   calling `link-pr` or `premerge-check.sh`. `schemas/enums.yml` currently restricts `model` to
   `opus|sonnet|haiku|fable`.
2. **Check it is a chore**, now and at every later step. **All** of these hold:
   - No behaviour a user sees changes, and no spec requirement is touched.
   - About 5 files and 200 changed lines at most, in one PR (more only at `effort:high`).
   - No wire protocol, persistence format, concurrency, process or sandbox boundary, or security
     check changes.

   It does not: stop and return `DONE` with `NEXT: bug` (behaviour is broken), `NEXT: bugfix` (a
   spec is wrong) or `NEXT: feature` (new behaviour), and what you found. No PR.
3. **Red first**, on `origin/main`:
   - A flaky test: make it fail on demand (run it in a loop under `scripts/build-lock.sh`, with
     `--test-threads=1` or a shorter timeout) and note the failure rate. It never fails: escalate
     (category 5) with what you tried.
   - Another code or script change: a test that fails for the reason of the change.
   - Docs-only (the set in [../flows/cost.md](../flows/cost.md)): no test, no TDD artifact.
   - Config only: no test.
4. **Do it.** The red command now passes (a flaky test: the same number of runs, zero failures).
5. **Checks.** *Docs-only:* run `scripts/check-doc-set-complete.sh origin/main HEAD` and fix what it
   names; no review round, no prose review. Then check the flow against the real diff
   ([../rules/unit.md](../rules/unit.md), *Check the flow*): a path outside the docs set, or a docs
   path a script or test reads, ends the docs-only chore (a script or CI change stays a chore; changed
   behaviour is `NEXT:`). *Otherwise:* run the cheap checks that fit the diff ([gate.md](gate.md)).
   Meanwhile run the `code-review` skill at `low` on `origin/main...HEAD` in a fresh subagent. Fix
   real findings and a red gate, and repeat. A second round of fixes that still leaves a real
   finding: escalate (category 5). No review B.
6. Open the PR per [pr.md](pr.md). The body says how the change was proven (e.g. "failed 7/200 on
   main, 0/200 here"; docs-only: "completeness check passed, no tests by design"). Record the PR in the ledger.

Hands on: return `DONE` with the PR number, or `DONE` with `NEXT: …` and `PR: none`.
