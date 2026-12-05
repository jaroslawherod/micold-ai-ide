# Plan drift, M6c3b

T266 lists "unreadable lines" among the entries `client_api::content::entries` leaves out; the code
already shows a line that is not JSON as a `status` entry (since M3a), so `raw` adds nothing for it
and it keeps showing whatever the toggle says. Partial-message deltas (`StreamDelta`) stay out with
`raw` too: each repeats a part of the full message that follows it (the desktop showed only the
stream events it did not know, which the web's model does not tell apart). Besides thinking and
init, `raw` also shows the other CLI lines no entry shows (compaction and reset markers, unknown
event types and content blocks), each as written. Status changes and control answers stay out, as
on the desktop: an `initialize` answer carries the signed-in account (email, organization). The
init line is kept: the desktop shows the session start, and the line holds the model, cwd, tools
and mcp server names, no credential. The toggle is per view and
starts off, as the desktop's did per transcript; it is not kept in settings.

## Unplanned paths

- `plan-drift.sh` does not match `ts`/`tsx`; all named by T266: `packages/protocol/src/api.ts`,
  `packages/protocol/src/real/RealOrchestratorApi.ts`, `packages/protocol/src/mock/index.ts`,
  `packages/protocol/src/mock/fixture.ts` (the mock's structured transcript gains an init line and
  a thinking entry, shown only with `raw`), `packages/protocol/src/generated/client-api.ts` and
  `packages/protocol/schema/client-api.schema.json` (regenerated), `packages/protocol/tests/rawEvents.test.ts`,
  `apps/client/src/features/transcript/TranscriptView.tsx`, `apps/client/tests/transcript/rawEvents.test.tsx`.
- `crates/micold-core/src/client_api/messages.rs`: the `raw` request field on `read_session` and
  `open_transcript`, the entry kinds `thinking` and `raw`, and the `raw` echo on
  `transcript_opened`, `transcript_entries` and `transcript_reset` (review A rounds 1 and 2: a
  switch must not mix two relays' entries, numbered otherwise).
- `crates/micold-daemon/src/orchestrator/transcript.rs`: the relay's `Cursor` carries `raw` and its
  pushes and reset echo it. `crates/micold-daemon/src/orchestrator/ws.rs`: passes `raw` on.
  `crates/micold-daemon/src/orchestrator/directory.rs`: `read`/`transcript` take `raw` and the
  open's answer echoes it.
- `crates/micold-daemon/tests/orchestrator/ws_structured.rs`: the orchestrator test
  `raw_events_are_shown_only_when_asked`, and the lag test opens with `raw` to see its reset echo.
- The `LinkDirectory::read_session` and `open_transcript` signatures gain `raw`, so every test
  double of the trait changes: `crates/micold-daemon/src/orchestrator/feed.rs`,
  `crates/micold-daemon/tests/orchestrator/ws_liveness.rs`,
  `crates/micold-daemon/tests/orchestrator/ws_resume.rs`,
  `crates/micold-daemon/tests/orchestrator/ws_support.rs`.
- `crates/micold-core/src/client_api/content.rs`: `entries` takes `raw` (T266's
  `client_api::content::entries`).
- `apps/client/src/i18n/en.json`, `apps/client/src/i18n/pl.json`: the switch and the two entry
  kinds' labels (T266's "en + pl").
- `docs/user-guide/web-client.md`: the **Raw events** item (T266's "user guide").

## Missing paths

- `structured/transcript/visibility.rs` (in `crates/micold-core/src`): T266 names it as the desktop's
  reference for which entries the toggle governs; it is read, not changed (the web's entries come
  from `client_api::content`).
