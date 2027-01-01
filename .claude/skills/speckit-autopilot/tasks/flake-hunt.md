# Task: hunt a flaky test (bug unit)

When: a bug issue names a test that fails now and then (labels `flow:bug` or `flow:chore`,
`area:flaky-test`). One hunt is one issue. A unit that only meets a flake while doing something else
reports it as an issue and does not hunt ([report-flake.md](report-flake.md)).

Tools: `scripts/flake-hunt.sh <crate> <test> --profile cpu|io|single|order [--iterations N]` loops
the one test (default 500) under a stress profile and stops at the first failure, saving that
iteration's whole output and printing profile, seed and iteration. It builds the crate once and runs
only that test. A profile whose load tool is missing exits 2: install the tool, never drop the load.
The same loop runs as four parallel jobs in CI: `gh workflow run flake-hunt.yml -f crate=<crate> -f
test=<test> -f iterations=<n>` (`.github/workflows/flake-hunt.yml`, log uploaded as
`flake-hunt-<profile>`). On the host run one profile at a time (the daemon has 8 GiB); use CI for all
four at once.

1. **Reproduce** on `origin/main`: run the four profiles, `cpu`, `io`, `single`, `order`, at 500
   iterations each (host: one after the other; or the CI matrix). Note which profile failed, at which
   iteration, with which seed, and keep the saved log. Re-run the failing profile with `--seed` to
   see how often it fails.
2. **Root-cause** from the saved log, with `systematic-debugging`. Check these first:
   - **Races**: shared state read before a spawned task wrote it; a result read before its writer
     finished; two tests on one port, file or env var.
   - **Unbiased `select!`**: `tokio::select!` picks a ready branch at random, so a test that needs
     one branch first passes on some polls only. Use `biased;`, or await the event.
   - **Wall-clock waits**: `sleep`, a fixed timeout or a deadline that a loaded runner overruns. Wait
     on the event (a channel message, a file, a state change, `Notify`, a readiness probe) with a
     generous timeout as the failure bound, never as the pacing. `tokio::time::pause` for time logic.
   - **Leaked daemons**: a child process, server or task from an earlier test (or iteration) still
     holding a port, a lock or a directory. Make the test own and tear down what it starts.
3. **Fix to wait on events.** No longer sleep, no retry loop that hides the race, no `#[ignore]`.
4. **Verify**: `scripts/flake-hunt.sh <crate> <test> --profile <the failing profile> --iterations 200`
   must end with 200 green iterations, and the same 200 under the other three profiles (CI matrix
   with `iterations=200` on the branch is fine). Put the before and after counts in the PR body
   ("failed at iteration 37 of 500 under single on main; 200/200 under all four profiles here").
5. **Open the PR** per [pr.md](pr.md) and finish as the flow's task file says.

**Nothing reproduces** after the 500 iterations of every profile, with the seeds you tried recorded:
do not fix by guessing. Add an entry to `ci/flakes.yaml` instead (format in that file's header):
`id`, `issue` (the link to the bug issue, required), `signature` (an ERE matching one line of the CI
failure's log that names this test). Run `bash scripts/tests/ci-triage.test.sh`. The PR comments the
profiles and iteration counts tried and keeps the issue open for the next occurrence; its title ends
`(#<issue>)`, its body `Refs #<issue>`. Nothing in the issue names a CI log line: escalate (category 5)
with what you tried instead of adding a signature that matches nothing.

Hands on: return `DONE` with the PR number.
