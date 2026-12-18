# Quickstart: validate `/orchestrator-bot resume`

## A. Script checks (CI runs them)

```bash
scripts/tests/autopilot-bot-ledger.test.sh   # select, owner, restarts, row, event, note, tick
scripts/tests/autopilot-queue.test.sh        # queue.sh after the shared lock moved
scripts/tests/autopilot-schema.test.sh       # owner field validates
scripts/tests/autopilot-schema-drift.test.sh # formats.md quotes the schema with owner
scripts/tests/autopilot-bot-status.test.sh   # status block with an owner field
```

Expected: every line `ok`, exit 0. Contract: [contracts/bot-ledger-cli.md](contracts/bot-ledger-cli.md).

## B. Agent-run scenarios (record the outcome in the PR)

Setup: a scratch `.orchestrator/` in the project root of a test project (`ORCHESTRATOR_DIR` for the
script parts), ledgers made with `schema.sh new bot-ledger bot=<name>` and rows with `queue.sh add`
plus `bot-ledger.sh row`. Copy each ledger before the run to compare after (SC-003).

| # | Prepare | Run in a fresh session at the project root | Expect |
|---|---|---|---|
| B1 | `bot-a` `last_tick` older, `bot-b` newer | `/orchestrator-bot resume` | first line names `bot-b`, `bot-a` listed with its tick; `bot-a.yml` unchanged |
| B2 | same | `/orchestrator-bot resume bot-a` | resumes `bot-a`; `bot-b.yml` byte-identical |
| B3 | no `bot-c` | `/orchestrator-bot resume bot-c` | refusal, ledgers listed, no file changed |
| B4 | three `running` rows, children live | resume | no `send_session_input` to them; status block last; heartbeat scheduled; tool calls at most one heartbeat tick + `whoami` + `bot-ledger.sh select`/`owner` (SC-005), counted from the session output |
| B5 | one dead `running` row, one `asking` row, one `done` row merged with `done_received` | resume | dead child restarted once with `/speckit-autopilot resume` and its orchestrator block, `restart` event; `ESC` with the recommended option; done row cleaned |
| B6 | a row with `news: reset requested`, session `awaiting_input` | resume | one `reset-resume` message, no `/clear` |
| B7 | `owner` set to another live session | resume | refusal naming it; ledger byte-identical |
| B7b | `owner` set to a session `list_sessions` lists as `stopped` | resume | takes over, `owner` is the new session |
| B7c | a bot started with `/orchestrator-bot <bot-name>` is live | resume from a second root session | refusal naming the first session |
| B8 | resume from a child session (depth 1) | resume | refusal, no ledger read |
| B9 | every row `done` and deleted | resume | status, "Finish", no heartbeat |

Steps and outputs: [contracts/resume-command.md](contracts/resume-command.md).

## Results (M1, PR #2707; close unit)

- A: bot-ledger 65 at M1, 83 after the close unit's added cases; queue 33, schema 254, schema-drift 13, bot-status 11 ok, 0 failed.
- B1, B2 (script part): `select` names the newer `bot-b` and lists `bot-a` with its tick;
  `select bot-a` selects `bot-a`; no file changed.
- B3: `select bot-c` prints `refused: no ledger bot-c`, lists both ledgers, exits 1, no file changed.
- B7: `owner` held by a live session prints `HELD S9`, exits 1, ledger byte-identical.
- B7b: `owner` not among live sessions prints `FREE`; `owner` becomes the new session.
- B8: the units ran at depth 1, where `resume.md` step 1 refuses before any ledger read.
- **Not run**: B4, B5, B6, B7c and B9, and the agent part of B1 and B2. They need a fresh root
  session with live children, which an autopilot unit (depth 1) cannot be. They stay open as a
  follow-up for the coordinator (ledger `followups`).
