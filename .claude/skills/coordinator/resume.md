# Resume a bot from its ledger

`/coordinator resume [<bot-name>]` (also `/orchestrator-bot resume [<bot-name>]`, the alias) continues
a bot whose session ended, from its ledger `.orchestrator/<bot-name>.yml`. Use it in a fresh session at
the project root. It continues, never rebuilds: it reads the ledger, checks the live state, applies the
rules of [SKILL.md](SKILL.md) to each row and ends with the status block. Spec:
`specs/2632-orchestrator-bot-resume/` (issue #2632).

All ledger writes go through `scripts/autopilot/bot-ledger.sh` (lock, validate before and after,
atomic replace; it refuses a write that would make the ledger invalid) and `queue.sh`. Resume never
adds, removes or reorders a row, never changes the queue order by hand and never edits an existing
event: rows change only by the rules of steps 5 and 6.

## Steps

1. **Where am I.** `whoami` (your session id and worktree ref) and `neighbourhood` (`max_depth`, your
   `depth`). Depth above 0: print `resume refused: a bot runs from the project root (depth <d>)` and
   stop. Read no ledger, change no file. A daemon whose `neighbourhood` reports no `depth` still
   names your worktree: anything but `default` (the project root) is depth 1 or more, so refuse the
   same way.
2. **Which ledger.** `scripts/autopilot/bot-ledger.sh select [<bot-name>]`.
   - Exit 1: print its stderr and stdout as they are and stop; no file changed. For
     `refused: no bot ledger ...` add `start a new bot with /coordinator <bot-name> ...`.
   - Exit 0: the `selected` line names the bot and its `last_tick`. Print
     `Resuming <bot> (last tick <last_tick>)`, with `, tie broken by file time` when a `tie` line
     follows, then one line per `other` ledger with its tick, marking each `invalid: <fault>`. No
     name given means the latest `last_tick` wins without asking (decision D1); the other ledgers
     are only listed, never read further or written.
3. **Live state.** `list_sessions` into `<scratch>/sessions.json` and `list_worktrees` with no filter
   into `<scratch>/worktrees-all.json`. One call each for the whole resume.
4. **Owner.** `scripts/autopilot/bot-ledger.sh owner <bot> --live-sessions "<ids>" --me <your session
   id>`, where `<ids>` are the ids of the `list_sessions` rows whose status is not `stopped` (absent or
   stopped = dead, as in "Wake and recover").
   - `HELD <id>` (exit 1): print `resume refused: bot <bot> is live in session <id>` and stop; the
     ledger is unchanged and no session is started.
   - `OWN` or `FREE`: you hold the ledger (`FREE` has written `owner: <your id>`).
5. **Reconcile rows.** First the depth limit: the latest ledger note whose text starts `limit <n>`
   ("Inputs and limits"; none means `max_depth`), lowered to step 1's `max_depth` when above it (no `max_depth`
   reported: keep the ledger's limit). When lowered, print
   `depth limit <old> lowered to the daemon maximum <max>` and record it with `bot-ledger.sh note <bot>
   "limit <max> (lowered from <old>)"`. Pass that limit in every orchestrator block you send. Then
   `read_session_output` (about 12 lines) once per session the ledger names as running and
   `list_sessions` reports live. Give each row the first class that fits, and apply its rule:

   | Order | Class | Test | Rule |
   |---|---|---|---|
   | 1 | other project | `project` is not this project | stays `unreachable`; no tool call names it |
   | 2 | worktree gone | not `done`, `worktree` set and absent from `worktrees-all.json` | report it under "needs the user"; never create a worktree for it |
   | 3 | dead | `starting`, `running` or `asking`, and its session absent, `stopped` or never recorded | "Wake and recover" with the count from `bot-ledger.sh restarts <bot> <unit>`. 0 restarts: first `bot-ledger.sh event <bot> restart <unit> --cause restart` and `row <bot> <unit> state=starting`, then restart once (`/speckit-autopilot resume` and the orchestrator block) and write the new `session` and `state=running`. 1 or more: escalate to the user, no restart. An `asking` row keeps its question for the restarted child to ask again |
   | 4 | asking | `state: asking`, session live | `ESC` it to the user again from `question` and `recommended` (see "Questions up, answers down"); send nothing to the child |
   | 5 | reset half done | `news` holds `reset requested` and no later `reset done`, session live | "Context reset on request" step 3 once the session is idle or `awaiting_input`, then step 4 |
   | 6 | CI-waiting | `running`, last output is a CI or merge wait | send nothing; not counted in `--running` |
   | 7 | healthy | `running`, session live | send nothing |
   | 8 | the rest | `done`, `queued`, `blocked`, `failed` | left to step 6 and the heartbeat's own rules |

   A proposal of a worker setting outlives you (#2996): read `list_worker_settings` before you propose one, as yours may still be
   open, and `read_inbox` for a `worker_proposal_answered` that came meanwhile. Its unit is not `asking` for it.

   Before every send to a session, check it is yours:
   `scripts/autopilot/runs-of-parent.sh <your ref> --check <ref> --rows <scratch>/worktrees-all.json`.
   Write each change before its effect with `bot-ledger.sh row <bot> <unit> <field>=<value> ...`
   (`session` and `state` on a restart, `news` on a report or a reset step) and record what happened
   with `bot-ledger.sh event`.
6. **Cleanup and queue**, as one heartbeat tick: steps 3 to 5 of "Heartbeat" ("Cleanup of done units",
   then "Queue" with `queue.sh pop` when a slot is free; pass `--gate` from `start_capacity`).
7. **Heartbeat or Finish.** When the "Heartbeat" step 7 stop condition holds, schedule nothing and run
   "Finish". Otherwise schedule the heartbeat (`ScheduleWakeup`, or `/loop 30m /coordinator <bot>`)
   at the "Heartbeat" interval.
8. **Report.** `scripts/autopilot/bot-live.sh` into a file (as in "Heartbeat" step 6), the tick's
   events already in the ledger, then `scripts/autopilot/bot-status.sh --ledger <ledger> --live
   <file>`; print its block unchanged. Then `bot-ledger.sh tick <bot>` (it prints nothing), so the
   status block stays your last output.

## Guarantees

- The refusals of steps 1, 2 and 4 change no file and start no session.
- A healthy or CI-waiting child gets no input.
- Rows, the queue order and existing events change only by the rules of steps 5 and 6; ledgers other
  than the selected one are never written.
- Tool calls on a ledger whose children are all healthy: one heartbeat tick, plus `whoami` and
  `bot-ledger.sh select` and `owner`.
