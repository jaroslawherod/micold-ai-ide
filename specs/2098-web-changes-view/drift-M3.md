# Drift — M3 (#2098)

Files changed outside the paths tasks.md names for T033–T037, and why:

- `scripts/local-stack.sh`: T036 must stop the daemon alone. In process mode a daemon exit ended
  the whole stack, so the offline state could not be reached. The script now writes
  `<dir>/daemon.pid` and, with `MICOLD_LOCAL_DAEMON_OPTIONAL=1`, keeps the orchestrator and web
  server up when only the daemon exits (default unchanged). Covered by
  `scripts/tests/local-stack.test.sh`.
- `apps/client/e2e/stack/stackProcess.ts`: `StackOptions.daemonOptional` passes that variable.
- `apps/client/src/features/review/useReviewStatus.ts`: an optional `generation` argument so the
  Changes view's Refresh re-reads the PR and CI badge (FR-008, review A F2). Other callers are unchanged.
- `plan-drift.sh` also lists `ChangesView.tsx`, `useChanges.ts`, `changes.spec.ts` and the two
  `tests/changes` files as unplanned for M3: plan.md names them (Project Structure), and T033–T037
  extend the files M2 created. No drift.
