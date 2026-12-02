# Drift — #2071 M3

Plan files checked for M3 (T020–T026) against the M3 diff.

## Files in the plan that M3 did not change

| File | Checked | Why no change |
|---|---|---|
| `docs/development/kube-e2e.md` | yes | It does not mention `MICOLD_LOCAL_KEEP`, `kind delete cluster` for the local stack, or local-stack teardown; `down`/`reset` are documented in `docs/user-guide/web-client.md` (T024). Nothing in it is wrong after M3. |

## Test-first gaps

- T020/T021: the down/reset tests were written in the same commit as T022. The red run was produced
  afterwards by running the M3 test file against origin/main's scripts (see tdd/cycle-log.md).
- T026: SC-003 timing cannot be measured in the cloud (no kind); it comes from CI's
  `local-stack-kind` job on PR #2086.

## SC-003 figures (M4, T034)

CI `local-stack-kind` job on PR #2086: fresh `up` 409 s, reuse `up` 40 s (10 percent of fresh,
within SC-003's 70 percent). From M4 on, `scripts/local-stack-kind-live.sh` fails the job when the
reuse `up` exceeds 70 percent of the fresh one.


The T034 check that `orchestrator/` holds files was dropped after PR #2091's first live run: with
`state.mode=postgres` the orchestrator writes nothing there (`nothing was written to .../orchestrator`).
The live check now asserts files in `postgres/` and `daemon-0/` and that the orchestrator pod's
`data` volume is `/var/micold-local/orchestrator`. That run measured fresh `up` 325 s, reuse 38 s.
