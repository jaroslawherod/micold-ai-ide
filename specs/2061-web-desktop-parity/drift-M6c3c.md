# Plan drift, M6c3c

The design (plan.md *M6c3 design*, *Spawn tree* and its *As built* paragraph) holds. T268 names
the fields and behaviour, not the files; every path below is where that behaviour lives.

## Unplanned paths

- Client API (T268 `ContentEntry.parent_tool_use_id`, `turn_end`, a result's `tool_use_id`):
  `crates/micold-core/src/client_api/messages.rs`, `crates/micold-core/src/client_api/content.rs`.
- Generated from those types by `scripts/api-types.sh`: `packages/protocol/schema/client-api.schema.json`,
  `packages/protocol/src/generated/client-api.ts`.
- T268 "mock": `packages/protocol/src/mock/index.ts` (a prompt mentioning "subagent" runs one),
  `packages/protocol/tests/mock.test.ts`.
- T268 "real": the stack e2e's stand-in CLI `apps/client/e2e/stack/fake-cli/claude` streams a Task
  call and its subagent, `apps/client/e2e/stack/structured.spec.ts` checks the tree.
- T268 client tree, header and folds: `apps/client/src/features/transcript/spawnTree.ts`,
  `apps/client/src/features/transcript/TranscriptView.tsx`,
  `apps/client/src/features/transcript/TranscriptHeader.tsx`,
  `apps/client/src/components/FoldToggle.tsx` (the fold toggle shared by tool details and runs,
  constitution VIII, review B F4), `apps/client/tests/transcript/spawnTree.test.tsx`,
  `apps/client/tests/transcript/attachments.test.tsx` and `apps/client/tests/support/entries.ts`
  (shared entry fixtures, review A r2).
- T268 "en + pl": `apps/client/src/i18n/en.json`, `apps/client/src/i18n/pl.json`.
- T268 "user guide": `docs/user-guide/web-client.md`.
- Contract: `specs/2061-web-desktop-parity/contracts/structured-ws.md` (the `ContentEntry` fields
  `parent_tool_use_id`, `tool_use_id` on a result, `turn_end`; review B r3 F1).
