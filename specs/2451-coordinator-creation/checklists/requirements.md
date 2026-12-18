# Requirements checklist: coordinator creation (2451)

- [x] Every user story has a priority, an independent test and Given/When/Then scenarios.
- [x] Every requirement names an observable outcome.
- [x] Success criteria are measurable and include the e2e test.
- [x] Edge cases cover empty input, failure, concurrency and the PostgreSQL dialect.
- [x] No `[NEEDS CLARIFICATION]` markers remain.
- [x] Out-of-scope items are listed.
- [x] Each refusal named in the spec has a real path in the code: viewer through `may_change`, agents by absence of any route (round 1 F1, F3).
- [x] The spec matches the existing `coordinators` table and `ensure_coordinator` (round 1 F4).
- [x] "Accessible project" means a project in the tenant registry; per-user access is out of scope (round 1 F2).
- [x] The agent-refusal scenario asserts only what the code answers: MCP `invalid_input` "unknown tool"; link messages are typed enums, so no link send is claimed (round 2 F1).
- [x] Both requests classify as write access so a viewer is refused as `forbidden`; `client_api` and `classify.rs` are named as touched (round 2 F2).
- [x] The name `implicit` is reserved and cannot collide with M5's record (round 2 F3).
