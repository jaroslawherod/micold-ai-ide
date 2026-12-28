# Data model: 3072

Migration `0042_auto_fix.sql` in `crates/micold-orchestrator/migrations/{postgres,sqlite}/` (new; take the next free number when merging).

| Column | Type | Meaning |
|---|---|---|
| `coordinators.auto_fix` | `BIGINT NOT NULL DEFAULT 1` | the coordinator's value; existing rows are ON (FR-001) |
| `queue_tasks.auto_fix` | `TEXT` | null = default, `on`, `off` (FR-002) |
| `queue_tasks.trouble` | `TEXT` | JSON of the trouble record; null = nothing |
| `pr_monitors.base` | `TEXT` | the pull request's base branch; null before a read |
| `pr_monitors.checks_unfinished` | `BIGINT NOT NULL DEFAULT 0` | a check of the head has no result yet, also beside one that failed |

`task_blocks` takes the new cause `go_ahead` as text. A rejection to TODO clears all of `trouble` but its counter, and keeps `auto_fix`.

## Core types (`crates/micold-core/src/coordination/board/trouble.rs`, new)

- `AutoFix`: `Default | On | Off`. `in_force(coordinator: bool) -> bool`.
- `PrTrouble`: `head`, `checks: Vec<CheckLink>`, `checks_key: Option<String>` (none: no failed check), `conflict: bool`, `base: Option<String>`. One without a failed check and without a conflict does not exist.
- `Trouble`: `BTreeMap<String, PrTrouble>` by `PrFacts::key`. *Same or less than* another: for every pull request the same head, every check name in it (without names: `checks_key` not newer), and a conflict only where the other has one.
- `TroubleRecord`: `seq: u32`, `hold: Option<TroubleHold>`, `returned: Option<Given>`, `told: Option<ToldConflict>`.
- `Given`: `trouble`, `cleared: bool`, `by: Option<String>` (who picked **Go on**). What the last return tells the worker of trouble. Written with every return made while there is trouble, also one for requested changes. `cleared` says whether that trouble went into the evidence: `true` with ON (no `by`) and with `GoOn` (with `by`), `false` only for requested changes with OFF and no `GoOn`. It outlives the hold; an accepted report, or a return without trouble, clears it.
- `ToldConflict`: `n: u32`, `trouble`. The last conflict told in IMPLEMENT, for `returned:<task>:conflict:<n>`; an accepted report or a return clears it.
- `TroubleHold`: `since`, `trouble: Trouble`, `state`:
  - `Unasked`: held while the user has the task on hold; no question yet.
  - `Asked { n }`: question `go_ahead:<task>:<n>` is open.
  - `Left { by, at }`: the user picked **Leave it**.
  - `GoOn { by, at, heads }`: the user picked **Go on**; `heads` are the heads of all its open pull requests at the answer.

The task is *held for the go-ahead* in the first three states: mark `BlockCause::GoAhead`, no pending move.

## Changed core types

- `PrFacts`: `checks: Vec<CheckLink>`, `conflict_unknown: bool`, `base: Option<String>`. `fingerprint` does not change.
- `PrEvidence`: `behind: BTreeSet<String>` (R3).
- `Facts`: `ask_first: bool` (the value in force is OFF, so the default is ON), `now`, `trouble: TroubleRecord`.
- `Judged`: `StillConflicts`.
- `Observation`: `record: TroubleRecord` (a question is to be asked when its `asked()` differs from the stored one), `given: Given`, `uncounted: bool`, `tell_conflict: Evidence`, `forget: Evidence` (conflicts that cleared).
- `Item`: `uncounted: bool`; `enter` clears it.
- `BlockCause::GoAhead`, text `go_ahead`.
- `PrDetails.base`, `PrDetails.checks_unfinished` (also in `PrFacts`).

## What is trouble now

For each latest, open pull request of a task in CI or REVIEW/SHIP:

1. Read since the report: a failed check that is not handed over (`!has_checks || reset_since_report`), and a conflict whose head is not in `evidence.conflicts` (under an approval: as today, `has_refused`).
2. Plus what the hold remembers for the same head, while the read does not say it is gone: checks stay while any check of the head runs (also beside one that failed again: the failed checks of the read are added to them), while they are unreadable or not read since the report; a conflict stays while it is unknown.
3. Another head, a closed or merged pull request, or a newer one of that repository: the remembered part is over.

## Transitions (task in CI or REVIEW/SHIP)

A new commit in REVIEW/SHIP goes first, as today (`NewHead` to CI); the hold ends. `T` is the trouble of now.

| Case | Result |
|---|---|
| a merge is under way (`merging`) | record unchanged |
| `T` empty | hold ends; the task goes on (behind, green and the rest as today) |
| ON | hold ends; return for `T` with today's cause, counted as today |
| changes requested (review or the owner's decision) | hold ends; return for the review only; `T` is not in the evidence. With `GoOn`: `T` too |
| OFF, `GoOn`, some of `T` has the head it had at the answer | return, `uncounted`; the evidence takes the part of `T` with these heads |
| OFF, `GoOn`, no such part | the answer is over; judged as OFF without a hold |
| OFF, no hold | hold with `T`: `Asked`, or `Unasked` while on hold |
| OFF, `Unasked`, resumed | `Asked` |
| OFF, `Asked`, `T` differs | next question, the old one closes |
| OFF, `Left`, `T` same or less | `Left` with `T` (what cleared is forgotten: its return is new) |
| OFF, `Left`, `T` has more | `Asked` (`Unasked` while on hold) |

While held, `behind` does not return the task. `Observation.void` stays empty because nothing is wanted, so an approval is kept; the return voids it.

The answers (`answer_go_ahead`), both only in `Asked { n }` with the question's own `n`: **Go on** sets `GoOn`; **Leave it** sets `Left`. On hold they are stored, and the return waits for the resume.

When the item ends or leaves CI and REVIEW/SHIP, `hold` becomes none. `seq` is never reset, not even by a rejection to TODO, so request ids stay unique; that rejection clears `returned` and `told`.

## IMPLEMENT

- ON, not on hold, no `BounceLimit`, no accepted report waiting: every conflict of an open pull request whose head is not in `evidence.conflicts` goes to `tell_conflict`; `seq` rises by one and `told` is stored with it. Where `resumed` or the answer about too many failed checks names the conflict (research.md R4), it is added to `returned` instead and `seq` stays.
- `judge`: `StillFailed` as today, else `StillConflicts` when a fresh pull request conflicts and its head is in `evidence.conflicts`.
- `forget` applies in every phase after TODO.

## Audit actions

| Action | Subject | Detail |
|---|---|---|
| `coordinator.auto_fix_set` | coordinator id | `before=on after=off` |
| `task.auto_fix_set` | task id | `before=default after=off` |
| `task.go_ahead` | task id | `answer=go_on|leave_it prs=<repository>#<number>@<head>,…` |

Written in the transaction of the change. An unchanged value or a refusal writes none (FR-032).
