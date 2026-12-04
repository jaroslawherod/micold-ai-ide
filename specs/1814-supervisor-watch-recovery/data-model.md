# Data model: supervisor watch loop and recovery (#1814)

All state is in `.autopilot/supervisor.md` (local, gitignored). Nothing here is stored elsewhere.

## Intervention row

Section `## Interventions`, table `| Run | When | What |` (the shape #1816 reads; created by
`recover record` when missing).

| Cell | Value | Rule |
|---|---|---|
| Run | the run's branch | no `|`; keys the rows of one run |
| When | epoch seconds | digits only; rows are appended, never rewritten or deleted |
| What | `restart`, `nudge`, `interrupt-resume`, `clear-resume`, `escalate` | any other kind exits 2 |

## Run row additions

No new column. The existing **Note** cell holds the `escalated` marker (text starting `escalated`,
then the reason) or a failure text (`ledger set <n> Note "<error>"`). A failure overwrites the
marker only on a run that was just acted on, which an escalated run is not.

## Classifier input

| Input | Source | Used for |
|---|---|---|
| run-status JSON | `run-status.sh --json <worktree>` | `state`, `since` |
| session rows | `list_sessions` (array or `{sessions: [...]}`) | `ref`, `lifecycle`, `activity`, `parent`, optional `last_activity`, `context_tokens` |
| session id, branch | ledger runs table (Session cell), run-status `ledger`/worktree | pick the row, the *Interventions* rows |
| `--me <ref>` | the supervisor's own worktree ref | refuse a row whose `parent` differs |
| `--started`, `--grace` | runs table Started, header Grace | `dead-no-ledger` within Grace |
| `--escalated yes|no` | Note starts with `escalated` | only to print `recovered` and clear the Note |
| `--now` | clock | every age, clamped at 0 |
| limits | `AUTOPILOT_SUP_DWELL`, `AUTOPILOT_SUP_RESTART_CAP`, `AUTOPILOT_SUP_CONTEXT_CAP` | thresholds |

## Classifier output

One line: `<action> <reason>`. Actions: `none`, `restart`, `nudge`, `interrupt-resume`,
`clear-resume`, `escalate`, `route`, `report`. Reasons (fixed words, tested): `healthy`, `done`,
`foreign`, `grace`, `lost-grace`, `sessions-unreadable`, `blocked`, `asking`, `dead`, `dead-cap`,
`stalled-first`, `stalled-nudged`, `stalled-wait`, `stalled-spent`, `over-cap`, `over-cap-done`,
`escalated`, `recovered`.

## Decision order (first match wins)

| # | Condition | Output |
|---|---|---|
| 1 | state `done` | `none done` |
| 2 | session row has `parent` and it is not `--me` | `none foreign` |
| 3 | state `dead-no-ledger` | within Grace `none grace`, past it `report lost-grace` |
| 4 | session list missing, unreadable or empty | `none sessions-unreadable` |
| 5 | state `blocked` | `report blocked` |
| 6 | session dead (research D5): restarts so far below the cap | `restart dead` |
| 6b | session dead: restarts at or above the cap, no `escalate` row after the newest `restart` row | `escalate dead-cap` |
| 6c | session dead: restarts at or above the cap, an `escalate` row at or after the newest `restart` row | `none escalated` |
| 7 | state `asking` | `route asking` |
| 8 | `context_tokens` known and above the cap, no `clear-resume` row at or after `since` | `clear-resume over-cap` |
| 8b | same, a row at or after `since` exists, run not stalled | `none over-cap-done` |
| 9 | stalled (`stuck`, or `running` with `last_activity` older than the dwell limit), by ladder below | see ladder |
| 10 | otherwise: Note marker `escalated` set (`--escalated yes`) | `none recovered` (the skill clears the Note and, after a `dead-cap` escalation, records a `restart` row to re-arm the death rule) |
| 11 | otherwise | `none healthy` |

## Stall ladder

Episode start E: `since` of the run-status reading for `stuck`; `last_activity` minus the 60 s reaction window for an idle
`running` run (a session's answer to our own nudge or interrupt lands within the window and is not progress; activity later than that, or a newer `since`, is). Rung rows: the run's rows with When at or after E. N = newest `nudge`; I = newest
`interrupt-resume` or `clear-resume` (a `clear-resume` taken while stalled is the interrupt rung,
US4.2). Age = `max(0, now - time)`.

| Rows in the episode | Output |
|---|---|
| none | `nudge stalled-first` |
| N only, age(N) below the dwell limit | `none stalled-wait` |
| N only, age(N) at or above it | `interrupt-resume stalled-nudged` |
| I present, age(I) below the dwell limit | `none stalled-wait` |
| I present, age(I) at or above it, no `escalate` row in the episode | `escalate stalled-spent` |
| I present, age(I) at or above it, an `escalate` row in the episode | `none escalated` |

Over cap and stalled (8 before 9) takes `clear-resume` at once, whatever rung the run is on; the row
then is the I rung. A stalled run whose `since` is newer than all its rows starts again at `nudge`. Escalation dedup is by row, per episode: an `escalate` row counts only at or after E (stall) or after the newest `restart` row (death), so a later stall or death escalates again. The Note marker is only a hint for `recovered`; the classifier never uses it to suppress an escalation.

## State transitions of a run's ladder

```text
healthy --stall--> nudged --dwell--> interrupted/cleared --dwell--> escalated (Note flag: a hint only, never suppresses)
   ^                  |                      |                          |
   +---- progress (newer since / activity) --+----- leaves stall -------+  (flag cleared on `recovered`)
dead: restart (count 1) -> restart (count 2) -> escalate at the next death (count is never reset);
      a person's restart of an escalated dead run shows as `recovered`, whose effect records a `restart` row, so the next death escalates again
```
