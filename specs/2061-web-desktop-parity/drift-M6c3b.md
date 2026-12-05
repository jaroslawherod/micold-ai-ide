# Plan drift, M6c3b

T266 lists "unreadable lines" among the entries `client_api::content::entries` leaves out; the code
already shows a line that is not JSON as a `status` entry (since M3a), so `raw` adds nothing for it
and it keeps showing whatever the toggle says. Partial-message deltas (`StreamDelta`) stay out with
`raw` too: each repeats a part of the full message that follows it (the desktop showed only the
stream events it did not know, which the web's model does not tell apart). Besides thinking, init
and status, `raw` also shows the other CLI lines no entry shows (control answers, compaction and
reset markers, unknown event types and content blocks), each as written. The toggle is per view and
starts off, as the desktop's did per transcript; it is not kept in settings.

## Unplanned paths

- `plan-drift.sh` does not match `ts`/`tsx`; all named by T266: `packages/protocol/src/api.ts`,
  `packages/protocol/src/real/RealOrchestratorApi.ts`, `packages/protocol/src/mock/index.ts`,
  `packages/protocol/src/mock/fixture.ts` (the mock's structured transcript gains an init line and
  a thinking entry, shown only with `raw`), `packages/protocol/src/generated/client-api.ts` and
  `packages/protocol/schema/client-api.schema.json` (regenerated), `packages/protocol/tests/rawEvents.test.ts`,
  `apps/client/src/features/transcript/TranscriptView.tsx`, `apps/client/tests/transcript/rawEvents.test.tsx`.
- The `LinkDirectory::read_session` and `open_transcript` signatures gain `raw`, so every test
  double of the trait changes: `crates/micold-daemon/src/orchestrator/feed.rs`,
  `crates/micold-daemon/tests/orchestrator/ws_liveness.rs`, `ws_resume.rs`, `ws_support.rs`.
