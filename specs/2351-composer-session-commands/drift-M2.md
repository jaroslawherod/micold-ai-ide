# Plan drift, M2 and M3 (redone on current main, one PR)

- Client paths are `apps/client/src/features/sessions/transcript/*` and `apps/client/tests/features/sessions/transcript/*`.
- T029 dropped: since #3030 the composer's notes area scrolls and reveals the highlighted row, so the palette has no scroll of its own.
- The queued-message edit (`queue.ts`, `QueueCard`, `QueuedEdit`) refuses from the same rows (new since the plan).
- The skill kind label reuses `settings.project.flow.kind.skill` (one string, one id, #2168).
- T018, T026: no default fixture list; `control.reportCommands` sets it (T038, T044), so fixed-list scenarios stay as they were.
- T022-T023, T036, T041: fewer, combined Playwright scenarios. A reload resets the mock, so US3-3 is a reopen there.
- T024, T042 dropped: the stack e2e harness was removed (#2827); the orchestrator `ws_structured` tests cover the server.
- T035, T048: the user guide is `docs/user-guide/sessions.md`.
