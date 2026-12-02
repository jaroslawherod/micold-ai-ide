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
