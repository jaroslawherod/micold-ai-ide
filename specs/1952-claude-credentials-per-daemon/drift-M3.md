# Plan drift, M3

Paths the diff touches that no M3 task names, and why:

- `apps/client/src/features/settings/ClaudeStateLine.tsx`, `DaemonConnections.tsx` (T017 names
  `DaemonSettingsSection.tsx`): the daemon row with the details from the orchestrator (last seen,
  certificate) is `DaemonRow` in `DaemonConnections.tsx`; `DaemonSettingsSection.tsx` holds a
  daemon's switches, not its details. The state line is its own component beside the row.
- `StateIndicator` (plan, principle VIII) is typed to session states (working, idle, ...); the state
  line uses plain text naming the state, never colour alone, and the shared `RelativeTime`.
- `apps/client/src/components/DocsLink.tsx`, `apps/client/src/platform/docs.ts`: the shared docs
  link and its URL constant ("docs URL constant shared").
- `packages/protocol/src/api.ts`, `src/real/RealOrchestratorApi.ts`, `src/mock/index.ts`,
  `tests/api.test.ts`: the client reaches the orchestrator only through `@micold/protocol`, so
  `DaemonDetail.claudeState` and `refreshClaudeState` are mapped there.
- T016, T018a: the tests are under `apps/client/tests/` (the client's Jest root), not
  `src/features/`; T018a's test is in the existing `tests/transcript/TranscriptView.test.tsx`.
  The plan says vitest; the client runs Jest.
- `docs/user-guide/web-client.md`: the guide's transcript section names the sign-in notice, so it
  now names the docs link and the Settings row (T019's "settings page of the guide").
- `apps/client/src/i18n/en.json`, `apps/client/src/i18n/pl.json`: T017's `{en,pl}.json`;
  `plan-drift.sh` does not expand the braces, so it lists them as unplanned.

Recorded at close (full paths, so `plan-drift.sh` matches them; its path pattern has no `.ts`/`.tsx`, so it lists even planned TypeScript files):

- `apps/client/src/features/settings/DaemonConnections.tsx`: the daemon row.
- `apps/client/src/features/transcript/TranscriptView.tsx`: planned by T018 (the docs link on the sign-in notice).
- `apps/client/tests/settings/claudeState.test.tsx`, `apps/client/tests/transcript/TranscriptView.test.tsx`: the T016 and T018a tests under the client's Jest root.
- `packages/protocol/src/mock/index.ts`, `packages/protocol/src/real/RealOrchestratorApi.ts`, `packages/protocol/tests/api.test.ts`, `packages/protocol/tests/real/daemons.test.ts`: `DaemonDetail.claudeState` and `refreshClaudeState` mapped in `@micold/protocol`, with their tests.
