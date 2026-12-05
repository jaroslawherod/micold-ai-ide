# Plan drift, M6a2b

The design (plan.md *M6a2b design*, updated after review A for the store-first order, the setup lock and forgetting) holds. Paths a task names in prose only:

- T219: `crates/micold-daemon/migrations/{sqlite,postgres}/0005_project_setup.sql`, the upgrade-chain fixtures `crates/micold-daemon/tests/fixtures/orchestrator/{sqlite,postgres}/v0005.sql`, `crates/micold-daemon/src/orchestrator/db/setup.rs` (`SqlSetupStore`), `db/mod.rs`, `tokens.rs` (the store held beside `SqlProjectStore`), `directory.rs` (`held_setup`, `keep_setup`, `kept_setup`), `tests/orchestrator/ws_setup.rs` (restart, forget project, forget daemon); contract `contracts/setup-ws.md`.
- T217: `apps/client/src/features/setup/follows.ts` (one follow per location, shared) and its test `apps/client/tests/setup/follows.test.ts`, `useSetupRun.ts`, `SetupTag.tsx`, `apps/client/src/components/LocationRow.tsx` (`onOpenSetup`), `apps/client/src/features/sidebar/Sidebar.tsx`; user guide `docs/user-guide/web-client.md` *Project setup*.
- T218: `apps/client/src/features/setup/run.ts` (`newFailure`), `apps/client/src/i18n/en.json`, `pl.json` (`setup.notifyTitle`, `setup.notifyBody`), tests `apps/client/tests/setup/setupTag.test.tsx`, `run.test.ts`.
- T221: `apps/client/e2e/stack/setup.spec.ts`.

No protocol bump and no daemon wire change: the command is kept by the orchestrator, not read back from the daemon.
