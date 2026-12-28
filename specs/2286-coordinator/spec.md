# Spec: coordinator (epic #2286)

Formerly "orchestrator bots"; renamed to "coordinator" on 2026-12-17 so it is not confused with the
orchestrator server.

The epic's requirements live in the body of issue #2286: a coordinator is a top-level session
assigned one or more projects. It receives work from the user, delegates it to worker sessions up to
a depth limit, and is the only path for questions (up to the user, answers back to the asking
session). Decisions, milestones and tests are in [plan.md](plan.md); the MVP cut is in
[mvp.md](mvp.md). Each milestone has its own spec directory (for example
`specs/2414-stored-role-and-depth`).

## Bugfix BUG-2899: answer delivery

- **Requirement (M6)**: a pointer ("N messages, call `read_inbox`") that could not be typed into
  its session is not dropped: it is retried on each tick for up to 10 minutes while the answer is unread; the message stays in the inbox after that.
- **Requirement (M6)**: `answer_question` states the delivery of the pointer to the answering
  coordinator as `typed`, `queued` (retried), `parked` (the reader is parked or on hold) or `outstanding` (a batch
  already awaits its ack).
- **Requirement (M6)**: a pointer that could not be typed is retried every second, independently of the capacity
  watch. When the retry window ends, the coordinator gets one `answer_undelivered` event for each unread answer.
- **Requirement (M6)**: `get_session` lists, for each answer to the worker, `read` (acknowledged by the worker),
  `typed`, `queued`, `parked` or `undelivered`.
- **Requirement (M5)**: an answer that comes while the worker is parked in CI or REVIEW/SHIP resumes it (#2814
  FR-030, exception).

Record: [bugs/BUG-2899.md](bugs/BUG-2899.md).
