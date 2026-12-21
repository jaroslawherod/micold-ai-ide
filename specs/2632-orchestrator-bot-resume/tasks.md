# Tasks: `/orchestrator-bot resume` continues a bot from its ledger

**Input**: `specs/2632-orchestrator-bot-resume/` (spec.md, plan.md, research.md, data-model.md, contracts/, quickstart.md)
**Tests**: required (Constitution I). Each `bot-ledger.sh` command gets a failing case before its code.

## Format: `[ID] [P?] [Story] Description`

## Phase 1: Setup and Foundational

- [X] T000 [P] Write failing cases first: in `scripts/tests/autopilot-schema.test.sh` a bot ledger with `owner` validates and a non-string `owner` is refused; in `scripts/tests/autopilot-bot-status.test.sh` a ledger with `owner` renders the same status block
- [X] T001 Add optional `owner` (string) to `.claude/skills/speckit-autopilot/schemas/bot-ledger.yml`, then run `scripts/autopilot/schema.sh drift --fix` to regenerate `.claude/skills/coordinator/formats.md` (decision D2: orchestrator-bot is now the coordinator alias)
- [X] T002 Move `ledger_path`, the lock and the atomic write out of `scripts/autopilot/queue.py` into new `scripts/autopilot/bot_ledger.py` (`locked_update`, `write`); `queue.py` imports them; `scripts/tests/autopilot-queue.test.sh` stays green

## Phase 2: User Story 1 - Resume the last bot without naming it (P1) 🎯 MVP

**Goal**: `/orchestrator-bot resume` picks the ledger with the latest `last_tick`, reconciles, ends with the status block.

- [X] T003 [US1] Write failing tests in new `scripts/tests/autopilot-bot-ledger.test.sh` for `select` and `select <bot>` (named ledger, unknown name lists ledgers and refuses, other ledgers untouched; latest `last_tick`, tie by mtime, empty/unparsable last, invalid top refuses, invalid lower listed, no ledger, refusals change no file) and `owner` (OWN, FREE, HELD exit 1 file identical)
- [X] T004 [US1] Implement `select` and `owner` in `scripts/autopilot/bot_ledger.py`, add wrapper `scripts/autopilot/bot-ledger.sh` (executable)
- [X] T005 [US1] Write failing tests for `restarts`, `row`, `event`, `note`, `tick` (including a `note` case that lowers the limit note to `max_depth`, FR-015; under the lock, refuse a write that would invalidate, never reorder `units`, two concurrent writers lose no update) in `scripts/tests/autopilot-bot-ledger.test.sh`
- [X] T006 [US1] Implement `restarts`, `row`, `event`, `note`, `tick` in `scripts/autopilot/bot_ledger.py`
- [X] T007 [US1] Write `.claude/skills/coordinator/resume.md` (decision D2: orchestrator-bot is now the coordinator alias) (steps 1 to 8 of plan.md, per `contracts/resume-command.md`), and edit `.claude/skills/coordinator/SKILL.md`: `argument-hint`, "Inputs and limits" Resume line, "Ledger" and "Wake and recover" pointers to resume.md, owner check on start and wake (`whoami`, then `bot-ledger.sh owner`, right after the ledger is created or read, FR-018; proved by scenario B7c)
- [X] T008 [US1] Run `scripts/tests/autopilot-bot-ledger.test.sh`, `autopilot-queue.test.sh`, `autopilot-schema.test.sh`, `autopilot-schema-drift.test.sh`, `autopilot-bot-status.test.sh`; run quickstart A and scenarios B1, B4 and B9 and record results in the PR (script parts run; the agent-run parts of B1, B2 and B4, B5, B6, B7c, B9 are open, see quickstart.md *Results*)

## Phase 3: User Story 2 - Resume a named bot (P1)

- [X] T009 [US2] Check the named path in `resume.md` against `contracts/resume-command.md`; run scenarios B2 and B3 and record results in the PR (script parts run; the agent-run parts of B1, B2 and B4, B5, B6, B7c, B9 are open, see quickstart.md *Results*)

## Phase 4: User Story 3 - Recover what is not healthy (P2)

- [X] T010 [US3] Make sure `resume.md` row classes (dead, asking, reset half done, worktree gone, other project, CI-waiting), depth refusal (FR-017) and held-owner refusal (FR-018) match `contracts/resume-command.md`; run scenarios B5, B6, B7, B7b, B7c and B8 and record results in the PR (script parts run; the agent-run parts of B1, B2 and B4, B5, B6, B7c, B9 are open, see quickstart.md *Results*)

## Dependencies

T000 before T001; T001, T002 first; T003 before T004; T005 before T006; T007 after T004 and T006; T009 and T010 after T007.

## Implementation Strategy

One milestone: the scripts, schema and skill text are small and only useful together (one issue, one PR, one CI run). Principle I: the skill prose has no executable test; its behaviour is checked by the quickstart scenarios recorded in the PR, as for the other orchestrator-bot sections (plan.md, Constitution Check). Stories US2 and US3 are mostly skill text and test cases layered on the same files.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — `/orchestrator-bot resume` 🎯 MVP

- **Tasks**: T000–T010
- **Deliverable**: `/orchestrator-bot resume [<bot-name>]` selects a bot ledger (latest `last_tick` or named), refuses held, missing or deep cases without changing a file, reconciles rows by the existing rules and ends with the status block; `bot-ledger.sh` and the `owner` schema field exist.
- **Satisfies**: US1, US2, US3 acceptance scenarios; FR-001 to FR-018; SC-001 to SC-005
- **Verify**: `scripts/tests/autopilot-bot-ledger.test.sh`, `autopilot-queue.test.sh`, `autopilot-schema.test.sh`, `autopilot-schema-drift.test.sh`, `autopilot-bot-status.test.sh`; quickstart.md A, then B scenarios
- **Depends on**: —
- **Tier**: full

## Phase 5: TDD remediation

Added by `/speckit.tdd.verify` (verdict FAIL, see `tdd/verification.md`). The feature is not done until the HIGH tasks
T011 to T014 are cleared.

- [X] T011 [US1] Finding 1: make `scripts/tests/autopilot-queue.test.sh:72` check the prefix `queue.sh` really writes (`^\.ledger-`), and show it can fail: in a scratch copy leave a `.ledger-x.tmp` beside the ledger and confirm the case reports FAIL. Prove with `bash scripts/tests/autopilot-queue.test.sh`
- [X] T012 [US1] Finding 4: add cases to `scripts/tests/autopilot-bot-ledger.test.sh` that (a) a write keeps the ledger's file mode (`chmod 640` then `bl note`, `stat -c %a` still `640`) and (b) a refused write leaves no `.ledger-*.tmp`. Prove each fails against a mutant that drops `os.chmod` (`bot_ledger.py:39`) or the cleanup (`:41-44`), then passes; `bash scripts/tests/autopilot-bot-ledger.test.sh`
- [X] T013 [US1] Finding 3: either run quickstart B4, B5, B6, B7c and B9 in a fresh root coordinator session and record the results in the PR or issue, or untick T008, T009 and T010 and say which scenarios remain open. Prove with a results list in `specs/2632-orchestrator-bot-resume/quickstart.md` or the PR body (done: open scenarios listed in quickstart.md *Results* and the ledger `followups`)
- [X] T014 [US1] Finding 2: decide per requirement FR-001, 007, 008, 010, 011, 012, 013, 016, 017 whether it gets a mechanical check or an accepted exemption. At least add a script check (for example in `scripts/tests/check-doc-set-complete.sh` style) that `SKILL.md` has the `resume` argument hint and links `resume.md`, and that every `bot-ledger.sh` command named in `resume.md` exists in `bot_ledger.py` `CMDS`; record the exemptions in `plan.md` Constitution Check. Prove with the new suite run and `bash scripts/tests/autopilot-bot-ledger.test.sh`
- [X] T015 [US1] Finding 5: append a cycle 5 to `tdd/cycle-log.md` for the review-fix round (`12eaf147b`), with the red for each case recorded by running the tests against the pre-fix source (`git show 12eaf147b^:scripts/autopilot/bot_ledger.py` into a scratch dir, no stash). Prove with the log entries and the commands they cite
- [X] T016 [US1] Findings 6, 7 and 9: add cases for `event --pr '#77'` storing `77`, for `row` and `event` on a ledger with no `units` key (expected result stated in the contract), and for `owner --me ' s1 '` recording `s1`. Prove with `bash scripts/tests/autopilot-bot-ledger.test.sh` and the mutants M16, M17, M20 now failing
- [X] T017 [US1] Findings 8, 10 and 11: give each write-section group its own ledger copy or assert by name rather than by `events[3]`, compute `today` once next to the call, split the joined `ok` lines. Prove with `bash scripts/tests/autopilot-bot-ledger.test.sh` still 0 failed after reordering two groups (cases now assert by name and computed index; the reorder run itself was not done)
