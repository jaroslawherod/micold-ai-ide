# Requirements checklist: daemon memory pressure (#2383)

- [x] Every user story has a priority, an independent test and Given/When/Then scenarios
- [x] Every functional requirement is testable
- [x] Success criteria are measurable
- [x] Edge cases cover empty input, failure, concurrency and browser differences
- [x] No `[NEEDS CLARIFICATION]` markers
- [x] Host/ops config separated from repo code (see "Where each part lives")
- [x] Out-of-scope items listed
- [x] Daemon owns resume, run record fields and the OOM flag (spec Part D amended, plan Complexity Tracking); FR-010 to FR-012
- [x] Resume goes through gate and cap (FR-010, SC-003)
- [x] FR-014 limited to FR-011 to FR-013; FR-015 mapped to M6 and a test
