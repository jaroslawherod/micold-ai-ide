# Research: `/orchestrator-bot resume`

No item of the Technical Context was left as NEEDS CLARIFICATION. Each decision below names what
was chosen, why, and what was rejected.

## R1. Ledger selection is a script, not skill prose

- **Decision**: `bot-ledger.sh select [<bot>]` lists `.orchestrator/*.yml`, validates each with
  `schema.validate("bot-ledger", ...)`, ranks by `last_tick` and prints the choice and the rest.
- **Rationale**: ranking, ties by mtime, unreadable `last_tick` and "no fallback past an invalid top
  ledger" are mechanical and easy to get wrong in prose; one process call also keeps SC-005 (one
  listing plus validations) to a single tool call. A shell test can pin every edge case of FR-002 to
  FR-005.
- **Alternatives**: the bot runs `ls` and `schema.sh validate` per file and compares by eye
  (rejected: several calls per resume, untestable, tie and empty-value rules left to the model);
  extend `queue.sh` (rejected: `queue.sh` is the queue's only writer by #2591, and selection reads
  many ledgers, not one).

## R2. `last_tick` comparison

- **Decision**: parse with `datetime.fromisoformat` after mapping a trailing `Z` to `+00:00`; a
  value that is empty or does not parse ranks below every parsed one; equal values break by file
  mtime (latest first), and the output says a tie was broken.
- **Rationale**: the spec orders by time; ISO strings with mixed offsets do not sort as text.
- **Alternatives**: plain string comparison as `bot_status.py` does for events (rejected for
  ranking across files, which may carry different offsets; kept unchanged in `bot_status.py`, where
  one file's own values are compared).

## R3. Own session id comes from `whoami`

- **Decision**: resume calls `whoami` once; its `session` is the id for the owner check and its
  `worktree` is the bot's ref for `runs-of-parent.sh`.
- **Rationale**: a fresh session does not know its id; `neighbourhood` returns the caller's depth
  and role but no id (`standing_json` in `crates/micold-daemon/src/mcp/tools.rs`). SC-005 was amended
  to count this one call.
- **Alternatives**: match the caller in `list_sessions` by worktree `default` (rejected: several
  sessions can run at the project root, which is exactly the case the owner check guards).

## R4. Owner rule in Python, same outcomes as `supervisor.sh check-owner`

- **Decision**: `bot-ledger.sh owner <bot> --live-sessions "<ids>" --me <id>` prints `OWN`, `FREE`
  or `HELD <id>` (exit 1) with the supervisor's rule; on `OWN` or `FREE` it writes `owner: <me>`
  under the lock (a no-op write is skipped on `OWN`). `HELD` writes nothing.
- **Rationale**: the spec names the supervisor's rule; one command does check and take, so no
  second session can slip in between a check and a separate write (both happen under the lock).
- **Live ids**: the skill passes the `list_sessions` rows whose status is not `stopped`; a stopped
  old bot session (the usual reason to resume) is therefore free.
- **Who writes it**: both a normal start or wake (`/orchestrator-bot <bot-name>`, right after the
  ledger is created or read) and a resume, as the supervisor writes its owner at `ledger init`. A bot
  that wrote no owner could otherwise be taken over while live.
- **Alternatives**: call `supervisor.sh check-owner` (rejected: it reads the Markdown header of
  `.autopilot/supervisor.md`, not YAML); check in one command and write with another (rejected:
  race between the two).

## R5. One shared locked writer

- **Decision**: move `ledger_path` and the lock, validate and atomic replace of `queue.py` into
  `bot_ledger.py` as `ledger_path` and `locked_update(path, fn)`; `queue.py` imports them. Every
  ledger write of the resume (`owner`, `row`, `event`, `note`, `tick`) and every `queue.sh` command
  use it.
- **Rationale**: the spec's concurrency edge case requires every resume write to go through the
  existing lock; one copy of that code keeps `mise run duplication` in budget and makes the queue and
  the resume take the same lock file (`<ledger>.lock`).
- **Alternatives**: the bot edits the YAML with `Edit` as a tick does today (rejected: no lock, a
  child's `queue.sh` write can be lost); a second copy of the lock code in a new script (rejected:
  duplication).

## R6. Restart count from events

- **Decision**: `bot-ledger.sh restarts <bot> <unit>` prints the number of `restart` events of the
  unit; resume restarts only when it is 0, else escalates (FR-009).
- **Rationale**: the count survives a lost context only in the ledger (spec Assumptions).
- **Alternatives**: a counter field on `bot-row` (rejected: schema change for data the events
  already hold).

## R7. Resume steps in their own skill file

- **Decision**: `.claude/skills/orchestrator-bot/resume.md`, linked from `SKILL.md` "Inputs and
  limits", "Ledger" and "Wake and recover".
- **Rationale**: `SKILL.md` is about 400 lines and read on every bot start and tick; the resume
  steps are needed only on `resume`. `supervisor.md` is the precedent.
- **Alternatives**: a section in `SKILL.md` (rejected: every tick would re-read it).

## R8. Classes of a row on resume

- **Decision**: each row falls into exactly one class, checked in this order: other project
  (`unreachable`), worktree absent from `list_worktrees` (report), `asking`, `news` says `reset
  requested` with no later `reset done`, `running` and session dead (absent or stopped), `running`
  and CI-waiting, `running` and live (healthy), `done`/`queued`/`blocked`/`failed` (handled by
  cleanup and queue as a tick does).
- **Rationale**: a fixed order makes "one rule per row" decidable and keeps the dead-child restart
  from firing on a row that is really unreachable or missing its worktree.
- **Alternatives**: let the tick's prose decide (rejected: a half reset would look like a stalled
  child and get a second `/clear`).

## Spec edits checked at planning (from clarify)

- FR-018 and its edge case: consistent with R4 (own, free, held; absent `owner` is free; holder is
  named; nothing changes on refusal). The supervisor reference is to the rule, not the script.
- F2 (FR-017 scenarios): each of the three outcomes has a Given/When/Then in its edge case; the plan
  maps them to `resume.md` steps 1 and 5.
