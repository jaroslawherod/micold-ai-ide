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
