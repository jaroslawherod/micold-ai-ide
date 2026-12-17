# Cycle Log: 2632-orchestrator-bot-resume, M1 (#2632)

Append only. Newest last.

## Baseline

- suite: not run in full (autopilot unit rules: changed suites only, CI runs the rest).
  At 567d280cd: `autopilot-schema` 252 ok, `autopilot-schema-drift` 13 ok, `autopilot-bot-status`
  9 ok, `autopilot-queue` 33 ok, 0 failed.

## Cycle 1: U1, U2 (T000, T001) optional `owner` in the bot ledger

- tests: `scripts/tests/autopilot-schema.test.sh` "bot-ledger: owner validates", "bot-ledger: a
  non-string owner is refused"; `scripts/tests/autopilot-bot-status.test.sh` "owner field validates
  in the fixture", "owner leaves the status unchanged".
- red: `bash scripts/tests/autopilot-schema.test.sh` -> `FAIL bot-ledger: owner validates: want
  [valid bot-ledger] got [invalid document: empty document]` (`invalid owner: not a field of
  bot-ledger`); `bash scripts/tests/autopilot-bot-status.test.sh` -> `FAIL owner field validates in
  the fixture: want [valid bot-ledger] got [invalid owner: unknown field]`.
  "a non-string owner is refused" passed on the first run for the wrong reason (unknown field);
  after the field exists it fails for the type: `invalid owner: expected a non-empty string`.
- green: `owner: {type: string, required: false}` in `schemas/bot-ledger.yml`;
  `schema.sh drift --fix` added the line to `.claude/skills/coordinator/formats.md` (the skill was
  renamed from orchestrator-bot on main, decision D2). Suites: schema 254 ok, bot-status 11 ok,
  schema-drift 13 ok, 0 failed.
- refactor: none needed.

## Cycle 2: B1 (T002) ledger lock and atomic write move to `bot_ledger.py`

- structural move, no behavior: `Refused`, `ledger_path`, `write` and the lock-parse-validate-apply
  block of `queue.py` `main` moved to new `scripts/autopilot/bot_ledger.py` (`locked_update(path,
  fn)`); `queue.py` imports them and keeps no copy.
- green: `bash scripts/tests/autopilot-queue.test.sh` -> 33 ok, 0 failed (unchanged suite).
- refactor: none beyond the move.
