# Plan drift, M4

- `packages/protocol/src/api.ts`, `packages/protocol/src/real/RealOrchestratorApi.ts`, `packages/protocol/src/mock/index.ts`, `packages/protocol/tests/real/daemons.test.ts`: the client's `DaemonDetail` gains `memory` (the orchestrator already relays it in `daemon_details`, M3), the real mapping and a mock `setMemory` control, so the banner has data to render (FR-013).
- `apps/client/src/features/sidebar/useDaemonMemory.ts`, `apps/client/src/features/sidebar/Sidebar.tsx`: reads the details every 30 s and renders the banner in the daemon row (T024).
- `apps/client/src/i18n/en.json`, `apps/client/src/i18n/pl.json`: the banner's message in both locales.
- `apps/client/tests/sidebar/memoryBanner.test.tsx`: T022; the repo keeps client tests under `apps/client/tests/`, not beside the component.
- `docs/user-guide/web-client.md`: T025's guide page (a section of the web client guide).
- `scripts/autopilot/supervisor.sh`: planned by T026's gate precondition only; not edited.
- T026 (Playwright visual check): see the ledger's *Open escalation*.
- `apps/client/src/features/sidebar/MemoryBanner.tsx`: the banner component itself (T024 names the directory, not the file). No generic shared notice primitive exists (`Notice` is the sidebar's message-id-only block, `ConnectionBanner` is connection-specific), so it mirrors `ConnectionBanner`'s styling (T023).
- `apps/client/src/components/NoticeBanner.tsx`: the shared alert strip `MemoryBanner` composes (review B F1, Constitution VIII).
