# Spec: coordinator (epic #2286)

Formerly "orchestrator bots"; renamed to "coordinator" on 2026-12-17 so it is not confused with the
orchestrator server.

The epic's requirements live in the body of issue #2286: a coordinator is a top-level session
assigned one or more projects. It receives work from the user, delegates it to worker sessions up to
a depth limit, and is the only path for questions (up to the user, answers back to the asking
session). Decisions, milestones and tests are in [plan.md](plan.md); the MVP cut is in
[mvp.md](mvp.md). Each milestone has its own spec directory (for example
`specs/2414-stored-role-and-depth`).
