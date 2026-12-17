---
feature: 2632-orchestrator-bot-resume
loop: inside-out
profile: .specify/memory/tdd-profile.md
spec_criteria: 18
planned_at: 567d280cd
updated_at: 567d280cd
suite_baseline: autopilot-schema (252), autopilot-schema-drift (13), autopilot-bot-status (9), autopilot-queue (33) green at 567d280cd
---

# Test list: #2632, milestone M1

Derived at the milestone unit (no tasks-unit list was written). Scope: M1 (T000-T010). Unit rules
override the loop's full-suite step: only the changed `scripts/tests/*.test.sh` suites run locally,
CI runs the rest. Skill prose (T007, T009, T010) has no executable test: plan.md, Constitution
Check; it is checked by the quickstart scenarios recorded in the PR.

| ID | Behavior | Test (file) | Traces to | Task | State |
|---|---|---|---|---|---|
| U1 | A bot ledger with a string `owner` validates; a non-string `owner` is refused | `scripts/tests/autopilot-schema.test.sh` | FR-018 | T000, T001 | DONE |
| U2 | A ledger with `owner` renders the same status block | `scripts/tests/autopilot-bot-status.test.sh` | FR-014 | T000, T001 | DONE |
| B1 | `queue.sh` behaves the same with the lock and write moved to `bot_ledger.py` | `scripts/tests/autopilot-queue.test.sh` (all cases) | plan *Shared code* | T002 | PENDING |
| A1 | `select`: one ledger; latest `last_tick` wins; tie by mtime with a `tie` line; empty and unparsable `last_tick` rank last; invalid top refuses; invalid lower listed; named ledger; unknown name lists and refuses; no ledger refuses; refusals change no file | `scripts/tests/autopilot-bot-ledger.test.sh` | FR-002..005, SC-004, US2 | T003, T004 | PENDING |
| A2 | `owner`: OWN, FREE (absent, not live) writes `owner`, HELD exits 1 and leaves the file identical, `--me` missing exits 2 | `scripts/tests/autopilot-bot-ledger.test.sh` | FR-018 | T003, T004 | PENDING |
| A3 | `restarts` counts the unit's `restart` events | `scripts/tests/autopilot-bot-ledger.test.sh` | FR-009 | T005, T006 | PENDING |
| A4 | `row` sets fields, refuses unknown unit, `unit`, `queue` and an invalid value, never reorders `units` | `scripts/tests/autopilot-bot-ledger.test.sh` | FR-006, SC-003 | T005, T006 | PENDING |
| A5 | `event`, `note` (including the lowered limit note, FR-015), `tick` append or set and keep the ledger valid; concurrent writers lose no update | `scripts/tests/autopilot-bot-ledger.test.sh` | FR-009, FR-014, FR-015 | T005, T006 | PENDING |

## Verification commands

- `bash scripts/tests/autopilot-bot-ledger.test.sh`
- `bash scripts/tests/autopilot-queue.test.sh`
- `bash scripts/tests/autopilot-schema.test.sh`
- `bash scripts/tests/autopilot-schema-drift.test.sh`
- `bash scripts/tests/autopilot-bot-status.test.sh`
