# Plan drift, M1

Paths the diff touches that no M1 task names, or tasks name but the diff does not touch.

- `.gitignore`, `mise.toml`, `apps/client/package.json`: the `dist-local` export and the `web:export:local` script T010 needs for its stack run.
- `apps/client/e2e/stack/local-mode.spec.ts`: T010's spec (matching limit of the script).
- `apps/client/tests/api/select.test.ts`, `packages/protocol/src/real/index.ts`: T009/T013 derive the orchestrator URL from the page origin (R5).
- `crates/micold-core/src/client_api/origin.rs`: gains `with_origin` so the own origin passes the check without `--allow-origin` (FR-005, T005).
- `crates/micold-daemon/tests/orchestrator/store_scan.rs`: registers the T002 store cases.
- `migrations/*/0015_local_binding.sql`, `tests/fixtures/orchestrator/*/v0015.sql`: T001's migration (renumbered to 0015 after main took 0012 to 0014) and its fixtures.
- MISSING `scripts/local-stack.sh`: T010 allows an alternative; the spec spawns the daemon itself.
- MISSING `store_migrations.rs`: the 0013 migration is exercised by the existing fixtures scan, no edit needed.
- MISSING `packages/protocol/src/real/httpAuth.ts`: the link exchange needed no change there (T013 touches `index.html`/`index.ts` only).
