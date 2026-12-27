# The daemon state's locks

The daemon's state is split into parts that each own their data and their lock. Input for a session
with a running AI process, or for a named shell, takes only the live sessions' and the input queues' locks, so a long section of the core
lock does not delay it.

## Order

A thread takes these locks from the top of the table down, never the other way round. A lower lock
may be taken while a higher one is held; the same lock is never taken twice.

| Rank | Lock | Holds | Code |
|---|---|---|---|
| 1 | setting change | one change of a setting at a time | `platform/state.rs` |
| 2 | plan usage offer | one plan-usage offer at a time | `platform/state.rs` |
| 10 | task credentials | the tasks of work orders and what their sessions were given | `access/task_credentials.rs` |
| 15 | setup runs | the output of the worktrees' setup commands | `platform/state.rs` |
| 20 | core | the catalog, the clients and what is not in a part | `platform/state.rs` |
| 30 | sessions | the running sessions | `sessions/live.rs` |
| 35 | session gates | the map of the per-session start gates | `sessions/live.rs` |
| 40 | input queues | held and queued input | `sessions/input_queues.rs` |
| 50 | permission prompts | pending permission requests | `sessions/permission.rs` |
| 60 | worktrees | the discovered worktrees and the map of their gates | `workspaces/worktrees.rs` |

The ranks are in `platform/ranked_lock.rs`. In a debug build a lock taken out of order panics, so
every test that runs the code checks the order.

The other mutexes of the state guard one value each and have no rank. Take nothing that has a rank
while holding one, except where `deferred_respawns` is held while the running sessions are read,
under the core lock; nothing takes it while holding the running sessions.

## Rules

- Sessions are added to and removed from the running sessions only while the core lock is held too,
  so a section of the core lock sees a set that does not change under it. Reading a session, and
  writing its input, needs only the sessions' lock.
- No lock of the table is held while git, a process start or the network is waited for. Read what is
  needed, release the lock, do the work, then lock again and check that the state still fits.
- The session gates and worktree gates are not in the table. They are async mutexes that serialize
  the starts and stops of one session, or the worktree changes of one project, and are held across
  git and process starts on purpose. Never wait for a gate while holding a lock of the table.
- A lock guard in the scrutinee of `if let` or `match` lives to the end of the whole statement. Bind
  the value first when the body locks again.
