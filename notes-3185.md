# Notes for #3185 (task 342304e3) - delete this file before the PR

State: PLAN. No plan recorded yet (`record_plan`), no code changed. Branch task-342304e3, no PR.

## Test
`worker_pods::away::a_kept_pod_whose_volume_is_gone_is_released_in_silence`
(crates/micold-orchestrator/tests/orchestrator/worker_pods/away.rs:382).
CI: run 52481148921, job 162372609006, b39f252ed: `nothing_left` timed out ("nothing within 20s", 21.6 s total).
Main since then has #3190 (8281de43f): GiveBack now calls `hang_up` -> `hub.end_link`.

## Read
- Flow: close_unit -> "kept" (row Kept, pod Present) -> driver does put_away/Check/GiveBack while the test
  kills the daemon -> goes_offline -> volume_gone -> `emptied` -> lost -> Releasing.
- Test-side kill only parks the hub routes (15 min), so a check in flight waits out its deadline:
  8 s (directory.rs UNSAVED_DEADLINE); `list` is 2 s per daemon. `check_limit` is 8+12 = 20 s = test WITHIN.
- Supervisor stop only sets suspended (immediate). With Play::Refuse the listener never says Suspended,
  so only `emptied` (needs unlinked) ends a Suspending row (worker_place.rs `step`).
- Root cause of the full 20 s: NOT found.

## Runs
- Build: `mise exec -- scripts/dev/build-lock.sh cargo test -p micold-orchestrator --test orchestrator --no-run`
- Binary needs rustc at run time: run it via `mise exec --`, cwd the crate.
  target-shared (main checkout) .../debug/build/micold-orchestrator/f063b9829ca52ef0/out/orchestrator-f063b9829ca52ef0
- Script /tmp/stress3185.sh <bin> <outdir> <runs> <parallel> (keeps only failing logs).
- Alone: 2/2 pass (2-3 s). Parallel 2: 40/40 pass. Parallel 4: cut by a 580 s timeout, no panic seen.
- Parallel 8: ~96 of 100 logs left; the one read timed out earlier, at "the worker runs" (row stuck at
  step Workspace), so it says nothing about the release.

## Left
1. Reproduce the release stall (CPU load rather than many copies), or force it: hold the unsaved read
   (hold.rs SlowRead) while the daemon is killed and the volume goes.
2. record_plan, fix (failing test first), push, PR, report_pr. Report shared cause with #3190.
