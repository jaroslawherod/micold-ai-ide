# Research: 2904 dead worker slot

Paths are under `crates/`. `core` is `micold-core/src/coordination`, `orch` is `micold-orchestrator/src/coordination`.

## R1. A released item is a fourth way to be without a slot

- **Decision**: `Slot::Released` (new) in `core/board.rs`, beside `Paused`, `OnHold` and `AfterHold`. When the worker runs again it
  becomes `Slot::AfterHold { since: now }`.
- **Rationale**: every count, the cap, the merge gate and the review clock read `Open::holds_slot`, so a variant other than `Taken` is
  left out of all of them (FR-004). `AfterHold` already is "a started task without a slot": it is ordered by its time, passes neither the
  limit nor the cap, takes nothing while BLOCKED, returns by the rules for returns, and its worker is parked by `leave` once its turn
  ends (2956 FR-013, FR-035). FR-011 and FR-012 ask for exactly these rules.
- **Rejected**: a flag beside `Paused` (each match on `Paused` would need the second condition, and `Paused` takes a slot while
  BLOCKED); removing the slot by moving the item to TODO (it would lose its column, plan and approval).

## R2. *Dead since* is stored on the item, not derived from the marks

- **Decision**: `Item::dead_since: Option<i64>` (new), column `queue_tasks.dead_since`. `absorb` sets it to `now` when one of the four marks
  is there and it is empty. Only *runs again*, a resume that takes the mark away, TODO and an ending clear it.
- **Rationale**: `task_blocks.since` starts anew with each cause and goes with a mark that is away for a moment (FR-002).
- **Rejected**: `MIN(since)` over `task_blocks` (wrong after a change of the cause); a column on `units` (the board transaction decides
  the release, and an item sent to TODO has no unit).

## R3. The release happens in the board step

- **Decision**: `absorb` releases an item with a slot, or a paused one, when one of the four marks is there and
  `now - dead_since >= DEAD_SECS` (900, new constant). It reports `Change::Slot { holds: false }`. `advance` runs every tick of
  `watch_worker_exits` through `board_changed`, so the release comes within seconds and in the first look after a start.
- An `AfterHold` item holds no slot and takes none while BLOCKED, so it needs no release to free room. It becomes `Released` at once when its
  worker is *stopped* or *failed*: `guard` in `orch/holds.rs` refuses a start of a session whose task waits for room, and `run` in
  `orch/board_sessions.rs` leaves such tasks out of the workers it takes back, so nothing could bring this worker back otherwise.
- **Paused** is included, because `asks_of` gives a paused item its slot while it is BLOCKED (FR-005).
- **Rejected**: a timer of its own (a second writer, races with the start of an item).

## R4. Who says that a worker runs again

- **Decision**: `board_sessions::run` collects the units that run again and passes them to `advance` as `Projects::back` (new), beside
  `lost`. Each unit that `started_again` takes back is in it in that same look, so the `advance` that removes the mark clears `dead_since` too:
  `started_again` has seen the session live twice already. Any other unit (its machine answers, its workspace is there, or the process died
  after `set_state`) is in it when its unit is `running`, its item has `dead_since`, its workspace is there, and its session is `Live` on two
  looks (set `Looks::back`, new), or it is parked and its daemon answers. `absorb` applies it only when none of the four marks is seen in
  the same step. It clears `dead_since`, whatever the slot, and turns `Released` into `AfterHold`.
- `run` does not call `leave` for a `Released` item: `leave` comes before the `advance` of the look, and would stop an idle worker that this
  `advance` gives a free slot. If the item gets none it is `AfterHold` in the next look, and `leave` parks its worker then.
- **Rationale**: it is a level, not an edge. If the process dies between `set_state(Running)` in `started_again` and the board change, the next two
  looks find it again.
- **Rejected**: clearing `dead_since` when the marks are gone (spec, *Dead since*: a moment without a mark does not move it).

## R5. A failed worker that was restarted unseen

- **Decision**: `units.seen_down` (migration 0036) is what lets `started_again` take back a failed worker. Today only a look at the sessions
  sets it, every 10 seconds. It is now also set (a) by that look for a failed unit whose session is `Starting`, and (b) by
  `UnitSupervision::observe` in `orch/unit_supervision.rs`, for a failed unit when the summary that its daemon pushed has any lifecycle other
  than `Running`, and (c) when a daemon links with another `boot_id` than before: `fleet/link.rs` already gets `restarted` from
  `TaskBook::observe_restart`, and then marks every failed unit of that daemon (new `note_daemon_restarted` in
  `orch/board_sessions_store.rs`, one `UPDATE`). `watched_daemons` in `micold-orchestrator/src/fleet/directory.rs` keeps a watch on the daemon of a failed unit too, not only
  on that of a running one. And (d) by the orchestrator's own restart of a session (`InProcess::relaunch`, for the card, the session's menu
  and the board): the new `note_session_restarted` marks the failed unit of that session, once its daemon has read the stop and the start.
- **Rationale**: `fleet/watch.rs` hands every `CatalogChanged` and `SessionChanged` of a daemon to `observe`, and a daemon announces each start with
  such a push (`begin_start`, then `broadcast_catalog`). So (b) sees a restart whoever ordered it: a client, a coordinator, or a session's
  `stop_session` and `start_session`, which its daemon carries out without the orchestrator. (c) is for the restart of
  the daemon itself: `micold-daemon/src/platform/server.rs` awaits `resume_after_restart` before the link comes up, so its sessions can be live
  in the first summary, and neither a look nor (b) sees them down. No process outlives its daemon, so another `boot_id` proves that each was.
  `TaskBook` keeps the new `boot_id` before the `UPDATE`, so the link retries an `UPDATE` that fails. If the orchestrator dies between the two, the
  mark stays until the worker is restarted once more (**Restart worker** is on its card); this is accepted.
  (d) is for a restart while no watch is open: one is opened within 5 seconds and again after each lost link, and a push before that is told
  to nobody.
  A restart by the daemon's own session tools in that gap was first accepted as unseen. #3266 closes it: each summary names the
  run of the session's AI CLI process (`SessionSummary::run`), the orchestrator keeps the last one per unit (`units.seen_run`,
  migration 0058), and another run of a failed unit's session marks it seen down. It needs no event, so it covers any time
  without a watch. A worker marked failed while live keeps its run and stays failed.
- **Rejected**: a note at the orchestrator's own restart requests alone (it misses the session tools that run in the daemon);
  taking back every failed worker that is live (spec, *Runs again*: a worker marked failed while live stays failed).

## R6. Shared daemons (FR-018)

- **Decision**: the exit watch keeps `LostWatch::away` for every daemon in the snapshot that is offline, and for the daemon of a running unit whose
  record is gone; today it holds only those of unparked units. After each look it stores the state of each daemon in
  `CoordinationService` (new field `daemon_looks`), and `Projects::read` hands it to the board. For a unit without a pod row:

  | Daemon | `Facts::machine` |
  |---|---|
  | offline for longer than `UNREACHABLE_SECS` | `Away` |
  | online | `Answers` |
  | offline for less, waits for an update, or not looked at yet | `Unknown`: an existing mark stays, no new one |

  `blocks` marks `Away` when the worker is `Running` (a stopped, failed or lost one has its own cause) and it is not parked, or the item
  needs it, or it is marked already.
- *Needs it* is `needs_worker(item, judged)` (new): `wants_session` as if the item had no mark of its worker and, when it is `Released` or
  `AfterHold`, as if it had its slot. An item on hold or `Paused` does not need its worker, so one that is parked gets no mark; the first look
  after a resume marks it if the daemon is still away. It also replaces the body of `Loaded::wants_session_again`, except that this one still asks for the slot.
- The mark adds no message: `tell_mark` returns nothing for `Unreachable`, and `tell_away` stays the one that tells.
- **Rejected**: a state column per daemon (the 180 seconds may start anew, spec Edge Cases); marking from `Seen::Unknown` (it
  has no time and holds during an update).

## R7. A resume takes the mark away at once

- **Decision**: `Loaded::resume` clears `dead_since` and reads the worker as running when it was stopped or failed, in the transaction in which
  `revive` sets the unit to `running`. Otherwise R3 would release the item in the same step. When `revive` refuses, the next step
  marks it again, with a new *dead since*, and it can be restarted. For *cannot be reached* and *workspace is gone* the
  resume leaves both as they are.

## R8. Going on after the slot is back

- **Decision**: a transition from `Released` to `AfterHold` sets `units.go_on_due` in the board transaction. `run` keeps the note while the item
  has `waits_since`, and sends it when the item wants its session and the session is live. A move clears it, because the move tells the worker itself.
  `go_on_due` counts as `due` only when the item wants its session, so a waiting item does not list the daemons on every tick.
- A worker that was parked while it waited is told by `bring_back`, not by the note: `run` sends the note only for a unit that is not parked,
  and `unpark_unit` clears `go_on_due` with the parking. Otherwise both would tell it. `started_again` unparks before it sets the
  note, so its order stays.
- **Rejected**: the note of a hold (`HoldNote`): its text names a person who put the task on hold.

## R9. The restart uses `start_worker_session`

- **Decision**: the card sends the existing `start_worker_session { unit }`. It finds the daemon and the session itself, needs the rights
  of `restart_session`, and restarts a live session.
- **Rejected**: `restart_session { daemon, session }` (the card would have to find the daemon of a session that may not be in the snapshot).
- `start_worker_session` has the access class of `restart_session` (owner and operator, never a viewer) and asks for no coordinator, so it works
  for a task of another coordinator (US3 scenario 6).
- *On its way* ends with the answer. Until the mark goes the action is there again; a second restart then is harmless (Edge Cases, two users).

## R10. Items that are dead when the release is installed

- **Decision**: the migration fills `dead_since` with the earliest `since` of the four marks, so an item that was dead for hours gives its slot
  up at the first look.
- **Rejected**: leaving it empty (15 more minutes, and an old mark would count as new).
