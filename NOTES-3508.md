# Notes, task #3508 (delete this file before the PR is ready)

Phase IMPLEMENT, plan recorded. Branch task-a68b3ad6 on origin/main 42bc24f45. No PR yet.

## Done
- `ApiOptions::link_checks` (watch): `passes()` asks for a link check at once; the 1 s tick stays.
  A shorter fixed tick broke tests that jump the clock in one step (`leaps`): do not retry it.
- `ApiOptions::pr_poll`: the stand reads GitHub every 500 ms instead of 20 s.
- `worker_pods/pace.rs`: regression test (4 s with the fix, 20+ s without either part).
- 6 targeted tests pass with this.

## Measured
- CI baseline (run 53159148472): 381 worker pod tests, 4,483 s summed; build + test job 54 min, nextest 2,246 s.
- Local cgroup is 2 CPUs: tests are CPU-bound here. 35-test sample: 431 s before, 394 s with the fix (-9 %).
  Not enough for the target (< half).
- CPU profile: test binary, unoptimized; tokio/sqlx/sqlite from DB polling every LOOK = 20 ms.
- Variants (4 tests, CPU s): current 123; upkeep_poll x10 or x50: ~115 (no gain; one 28 was a fluke);
  pod_poll x10: 70; provisioner `poll` x10: 125; all x5: 73.

## Left
1. pod_poll longer in the stand (e.g. LOOK * 5), check CPU/wall and that no test depends on it.
2. Full run of `-E 'test(/^worker_pods::/)'` once (about 70 min locally, -j2), fix failures.
3. fmt, clippy, remove this file, PR (state CI's build + test before/after and the summed time).
