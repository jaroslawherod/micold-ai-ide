# Requirements checklist: 1733 always-authenticated access

- [x] Every user story has a priority, independent test and Given/When/Then scenarios.
- [x] Functional requirements are testable and name observable outcomes.
- [x] Success criteria are measurable and technology-agnostic (SC-007 reworded to observable outcomes; SC-001/SC-004 name no implementation).
- [x] Edge cases cover empty input, failure, concurrency and browser differences.
- [x] Out-of-scope items are listed.
- [x] One `[NEEDS CLARIFICATION]` marker remains (FR-018, account linking); it goes to the clarify unit.
- [x] Existing groundwork (AuthStore, authz, ws default role, client sign-in) is named as a base, not respecified.
- [x] Owner rules covered: e2e per milestone with a fake provider (FR-024, SC-009), jest for client mocks (FR-023), i18n (FR-022).
