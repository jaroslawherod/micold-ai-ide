# Requirements checklist: coordinator in the web client (2778)

- [x] Every user story has a priority, an independent test and Given/When/Then scenarios.
- [x] Every requirement names an observable outcome.
- [x] Success criteria are measurable and include the e2e test rule (FR-050, SC-007).
- [x] Edge cases cover empty input, failure, concurrency (Principle II) and browser differences (Principle VI).
- [x] No `[NEEDS CLARIFICATION]` marker remains; the three clarify questions (visibility, unit done, who may answer) are answered provisionally in Clarify round 1, for jaro to confirm at design review.
- [x] Out-of-scope items are listed.
- [x] The verified gaps G1 to G6 each trace to a requirement: G1 FR-001, G2 FR-020, FR-025 and FR-026, G3 FR-010 to FR-015, G4 FR-012, G5 FR-030 to FR-037, G6 FR-006, G7 FR-060 to FR-069, G8 FR-070 to FR-079.
- [x] The feature is named as the backlog's M21, with its deviations listed (M16, #2284, the queue as a separate task entity with coordinator reorder against M5's user-only reorder, permission prompts).
- [x] No source product is named; daemons stay invisible (FR-007, FR-013, SC-004).
- [x] The owner's clarifications of 2026-12-20 13:04 are recorded: cross-project confirmed; the one-project-per-worker answer was reversed at 13:20 and 13:22 (see the next item), the queue (US10, FR-060 to FR-069, SC-009, SC-010) and PR monitors (US11, FR-070 to FR-079, SC-011, SC-012) added, the parts of M5 and M8 left out listed in Out of scope.
- [x] The new stories have a priority, an independent test and Given/When/Then scenarios; the new edge cases cover empty, failure, concurrency and the phone layout.
- [x] The owner's reversal of 2026-12-20 13:20 and 13:22 is recorded with his words: a worker per task over a multi-repo workspace (a non-empty set of selected projects, default one; one worktree per project in one workspace; tokens for exactly those projects; one PR per repo) in Clarifications, US3, US5, US10, US11, FR-010, FR-012, FR-014, FR-016, FR-020, FR-060 to FR-067, FR-070, FR-076, SC-005, SC-013, the multi-repository edge cases, and Out of scope; the deviation from plan decision 3 is stated.
