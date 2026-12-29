# Working notes for #2979 (task eaf6b417). Delete this file before opening a pull request.

Phase: PLAN. `record_plan` has not been called yet. No code changed.

## Found

Issue #2979, two tests plus a third in its comment (all in `crates/micold-orchestrator/tests/orchestrator/worker_pods.rs`):

1. `a_start_goes_on_after_a_restart_at_every_step`: "the worker runs: nothing within 20s".
   CI run 51691597690 attempt 1, job 159791431474. Failed after 20.8 s. The log has only the panic, no state dump.
2. `a_close_goes_on_after_a_restart_and_a_failed_deletion`: "two pods listed for one worker", seen locally.
   The test was rewritten after the issue was filed (2026-12-25) by #2968 (6adbbde4f, 6542bfd09): it now waits with
   `is_back` / `is_seen` and moves time with `leaps`. Old version: `git show 733831a1c:<that file>`. No assertion in
   today's version obviously matches the message.
3. Comment: `a_kept_pod_is_discarded_as_it_was_seen_or_its_session_saves_the_work`, "a server message arrives:
   nothing within 20s" (job 162421663532). Already fixed on main by #3190 (PR #3211, 8281de43f): product bug,
   a discard waited on the daemon of a pod that was being given back. #3185 (bb94d43ad) fixed a related wait.

Ideas not yet checked: stands use a stopped `TestClock`, so anything in a start that retries after a clock-based
delay would hang rather than be slow (candidate for 1). `within`/`WITHIN` = 20 s is in `tests/orchestrator/support.rs`.

## Reproducing here

- This sandbox has a cgroup quota of 1 CPU (`/sys/fs/cgroup/cpu.max` = 100000 100000). 24 threads is 4 times the
  issue's load per core: 153 of 275 failed, 140 with "the orchestrator never listened". That run says nothing
  about the flakes. 6 threads is the same tests-per-core ratio. The acceptance's "24 on 4 cores" cannot be run here.
- Toolchain: `mise exec -- cargo ...`; the test binary needs `rustc` on PATH (stand-in build):
  `PATH=$(dirname $(mise exec -- rustup which rustc)):$PATH`.
- Build: `scripts/dev/build-lock.sh mise exec -- cargo test -p micold-orchestrator --test orchestrator --no-run`
  (13 min cold). Run the printed binary from `crates/micold-orchestrator`: `<bin> worker_pods --test-threads=6`.

## In progress

Three runs at 6 threads on unchanged code; logs `/tmp/r2979/s{1,2,3}.log`.

## Left

- Read those runs; run the two named tests repeatedly under load.
- Find each cause (or show with evidence that main fixed it), `record_plan`, then fix, without skipping or
  weakening tests or only raising timeouts.
- One crate at a time, full suites in CI, do not merge, `report_done` with the handoff.
