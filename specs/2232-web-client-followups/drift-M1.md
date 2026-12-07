# M1 plan drift

- state.rs (crates/micold-daemon/src/state.rs) — not changed: the shutdown kill goes through `StructuredSession::kill` in crates/micold-daemon/src/structured.rs, which sets `stop_asked`; the `turn_ends` withdraw was already a no-op for a turn never opened (pinned by test).
- crates/micold-daemon/src/permission.rs — a refused call's error result needed `is_error` carried there.
- crates/micold-core/src/structured/insights/digest.rs, crates/micold-core/src/structured/insights/mod.rs — the open-turn tracking of T006 is fed from the digest.
- crates/micold-core/tests/structured_insights.rs — T001 usage behaviour at the integration level.
- crates/micold-daemon/tests/structured_lifecycle.rs — existing lifecycle tests pinned the old idle-exit behaviour; updated.
- apps/client/src/features/transcript/TranscriptHeader.tsx — the spawn-tree labels render in the header, not TranscriptView.tsx (T009).
- apps/client/tests/support/entries.ts — shared entry fixtures (`failedResult`, `exited`) for T003.
- apps/client/e2e/transcript-state.spec.ts — existing e2e pinned the old end state; updated.
- packages/protocol/schema/client-api.schema.json — generated with client-api.ts for the new `is_error` field (T008).
- packages/protocol/src/generated/client-api.ts, packages/protocol/src/mock/index.ts — named in T004/T008 without the repo-root path.
- spawn.sh — not a file; tasks.md names `spawnTree.ts`, the script matched the prefix. No change.
- apps/client/e2e/background-subagent.spec.ts, apps/client/src/features/transcript/spawnTree.ts, apps/client/tests/transcript/spawnTree.test.tsx — named in T003/T004/T009 relative to apps/client.
