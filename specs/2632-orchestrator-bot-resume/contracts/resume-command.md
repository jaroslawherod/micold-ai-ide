# Contract: `/orchestrator-bot resume [<bot-name>]`

Skill text in `.claude/skills/orchestrator-bot/resume.md`. `SKILL.md` `argument-hint` adds
`resume [<bot-name>]`; "Inputs and limits", "Ledger" and "Wake and recover" link here.

## Steps and the calls each makes

| Step | Calls | Stops with |
|---|---|---|
| 1 Where am I | `whoami`, `neighbourhood` | depth above 0: `resume refused: a bot runs from the project root (depth <d>)`; no ledger read |
| 2 Which ledger | `bot-ledger.sh select [<bot>]` | its refusal printed as is; for no ledger add `start a new bot with /orchestrator-bot <bot-name> ...` |
| 3 Live state | `list_sessions`, `list_worktrees` (unfiltered) | none |
| 4 Owner | `bot-ledger.sh owner <bot> --live-sessions "<ids of list_sessions rows not stopped>" --me <whoami.session>` | `HELD <id>`: `resume refused: bot <bot> is live in session <id>` |
| 5 Reconcile | `read_session_output` (~12 lines) per running session; per row the rule of its class ([../data-model.md](../data-model.md)); `runs-of-parent.sh --check` before each send; ledger writes via `bot-ledger.sh row|event|note` | none |
| 6 Cleanup, queue | "Cleanup of done units", `queue.sh pop` | none |
| 7 Heartbeat or Finish | `ScheduleWakeup` (or `/loop`) at the "Heartbeat" interval, unless the step-7 stop condition holds: then "Finish" | none |
| 8 Report | `bot-live.sh`, `bot-status.sh` (printed unchanged, last), `bot-ledger.sh tick` | none |

## Output

- First line on success: `Resuming <bot> (last tick <last_tick>)`, with `, tie broken by file time`
  when `select` printed `tie`; then one line per `other` ledger, marking the invalid ones.
- When the limit is lowered: `depth limit <old> lowered to the daemon maximum <max>` (and a note).
- Last output: the `bot-status.sh` block unchanged.

## Guarantees

- Refusals (steps 1, 2, 4) change no file and start no session (SC-004).
- No input to a healthy or CI-waiting child (FR-008, SC-002).
- Rows, queue order and existing events change only by the rules of step 5 and 6 (FR-006, SC-003).
