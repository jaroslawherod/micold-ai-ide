# Research: Put tasks on hold and run one task first (#2956)

Code read: `origin/main` at a05e6b6e2 and PR #2961 (`origin/claude/project-thread-s11lfm` at d85f76c57), on which this feature
is built. Paths without a crate are in `crates/micold-core/src/coordination/` (*core*) or
`crates/micold-orchestrator/src/coordination/` (*orch*).

## R1. Where "on hold" and "waits after a hold" live

**Decision**: replace `Open.holds_slot: bool` (core `board.rs`) by one enum, `slot: Slot`, with `Taken`, `Paused` (for the
dependency, as today), `OnHold` and `AfterHold { since }`. `Open::holds_slot()` is `slot == Taken`. The first mark is a field of
`Item`. Stored in new columns of `queue_tasks`; the column `holds_slot` stays.

**Rationale**: an item then cannot be on hold and hold a slot (Principle V). `Occupancy`, the global cap, `ReviewClock::tick`, the
merge gate and `ready` read only whether the slot is held, so FR-004, FR-005 (review clock), "nothing merges" and "a dependent
waits" follow with no code of their own.

**Rejected**: a `BlockCause::OnHold` (a BLOCKED item keeps its slot, and `blocks` is computed anew from facts on each look); a
sixth phase (a held item stays in its column, and must remember the phase it had); two more booleans (sixteen states, four valid).

## R2. What the runtime does with facts of a held item

**Decision**: `observe` goes on for every item, so marks, checks and endings stay shown. For `OnHold` its result is stored but not
acted on: `settle` skips the item, `absorb` leaves `bounces` alone, an approval is not voided, `DoneWithoutPr` ends nothing, and no
event is stored. At the resume the same facts are read again and everything follows from them.

**Rationale**: the board reads levels, not edges ("a restart or a replayed event changes nothing"), so there is no queue of missed
events to keep: the failed check is still failing, or a newer run replaced it. This gives FR-008, FR-011, FR-035 and US3.4 at once,
and SC-005 (exactly once) through one event with a key per hold.

**Rejected**: a table of pending events replayed at the resume: it would need its own rules for what a newer result replaces.

## R3. One order and one admission for all that waits

**Decision**: `settle` no longer tries four fixed steps with their own group logic. It builds the list of *asks* (who, what it needs,
what it takes, its class), sorts it by FR-013 and applies the first one that fits and that no first task holds up; then it starts
over. The exchange of #2814 FR-009 stays the last step. Classes: first tasks, returns, tasks without a slot, forward moves.

**Rationale**: the order now crosses the steps (a first task's forward move goes before another's return), and keeping room has to be
judged for every kind of ask in one place. Within the classes "returns" and "forward moves" the present order (the groups
`(project, phase)` in key order, in a group `first()`: best position of each coordinator, the longest waiting of these first) stays, so boards without holds behave as before (SC-010). Tasks
without a slot go by the longest wait (FR-013); this differs from today only where paused tasks of different groups compete under the limit over all projects.

**Rejected**: a fifth step in front of the four: it cannot stop the others from taking the room a first task keeps.

## R4. How a first task keeps room without stopping the board

**Decision**: a pure function `keepers(board, rooms)` gives the first tasks that keep room now (FR-018). An ask `X` is held up when,
after `X` took its places and then each keeper before `X` took one of each kind it needs, one of them would lack a kind that `X`
takes, unless `X` is in the set *waited for* by that keeper. That set is a closure: the holders of every kind of which none is free
for the keeper; for each of them that itself waits, the holders of the kinds it lacks, and the item it comes after when that is what
it waits for.

**Rationale**: this is FR-017 word by word, over data the board has. Because it is derived at every look and never stored, it cannot
be left behind by a crash. The generated boards of `board/returns.rs` (`World`, `no_generated_board_locks_up`) already prove that a
board moves on; they get holds, first marks and rooms (SC-006).

**Rejected**: a stored reservation of a slot (it blocks the holders it waits for, spec review F1; it needs an owner after a crash);
keeping room from everybody (stops the board, spec D10).

## R5. Host room in the board's transaction

**Decision**: a new pure type `Rooms` says per pool (a machine, or the pods of the template) how many places are free and who has the
others, and per item whether it has its host room, needs a place in one of some pools, or is not known. The capacity watch
(`messages.rs`, every 2 s) makes it from `placement::room` and `worker_pods.book`. Every board transaction reads the last one, less the
places taken on the board since, to judge what is kept and whether a start is admitted. **Only the transaction of the tick, with a
`Rooms` made just before it, gives slot and host room together** (`Rooms.fresh`); in any other an ask that needs host room waits.
What the database knows (a failed start, the silence, a dependency, a block) is read in the transaction and not from `Rooms`, so that
a task marked a moment ago keeps the room that the same transaction frees (FR-020). Before the first `Rooms` after a boot, a first
task keeps the slots it needs as if only host room were not known.

Places for pods are different: the claims on them are rows, and every insert counts them under the board lock. So each board transaction
makes the pool `Pods` from the rows it reads itself (`book_in`, with the template's limit and the pods without a row from the last look), and
a place that a `create_worktree` or a coordinator took since the look is seen.

**Rationale**: the room of a machine is not in the database, so it cannot be locked. One serialized place of admission avoids most races; what
is left (a user starts a session between the look and the resume) is corrected: `bring_back` that finds no room puts an item that was
admitted after a hold back into `AfterHold`. A return that was never on hold keeps its slot and `machine_wait` (SC-010), and has an ask
for host room from then on, in the class of returns or first tasks: so no resumed task goes before it, and a first task that came back
to a full machine keeps the next place there. A wait of at most one tick more is nothing against the 60 s of SC-004.

**Rejected**: asking the daemons inside each transaction (seconds of lock on the board); taking the slot first and marking
`machine_wait` as a return does today (D12: with the slot alone it can block the workers that hold the pods).

## R6. Stopping a held worker

**Decision**: the look at the sessions (`board_sessions::run`) gets a branch for held items: whatever the session does, the unit is
parked first (`park`, with "a turn was cut off" when it was in one) and then `LinkDirectory::stop_session` is called; a look that
still sees it live calls it again. A daemon that does not answer is looked at again, and the row says that the worker is not stopped
yet. A failed or stopped worker of a held item is set to parked at the resume, which clears its mark.

**Rationale**: `stop_session` ends the process with everything it runs, and the conversation can be resumed; it is what parking uses
after the turn. Parking first makes the exit count as none in `unit_supervision`, `worker_loss` and `messages.rs`, so nothing reports
the worker as stuck, stopped or lost. The tick is 2 s, so 30 s hold with a wide margin.

A held item whose unit is already `failed` or `stopped` is looked at too, on a branch of its own: `park` changes only running units, and such
a unit may still have a live session (it was marked failed for its silence, or somebody started it again). A session that is seen live or
starting is stopped; the unit keeps its state, and nothing is parked. `due` names such an item for as long as the last look saw its session
live or its machine did not answer, and no longer.

**Rejected**: interrupting the turn (`interrupt_session`): background commands and the host room would stay. A direct stop from the
request: a second path that a restart in between would lose; the look makes every step good again.

## R7. One message after the resume

**Decision**: event `resumed` for the worker, stored when the item first needs its worker after the resume and has room; its body is that
of `returned` plus who held it, since when and whether a turn was cut off. The `returned` or `phase_open` event of the same move is
not stored. The column `hold_note` keeps what is to be told until then, and after it
which move and report the message covered: the runtime tells moves again at each boot, by keys that this one never stored. It is stored just
before the words are typed into the live session, so a resume that finds no room goes back to waiting untold.

**Rationale**: FR-012 asks for one message; the same body lets the worker prompt treat both alike. Messages and answers stored
meanwhile stay unread in the inbox and are read by the same `read_inbox` (`words` in `board_sessions.rs` types one pointer).

## R8. Starting a first task

**Decision**: `first_start_tick`, called in the watch before `auto_start_tick`, picks with `queue::first_start_pick` and starts through
`serve_queue("start_task")`, as auto-start does; the two share the loop body. The result is told with the events `auto_started` and
`auto_start_failed`, which get `"first": true`. An item whose last start failed (`queue_tasks.held` or `last_start = failed`) is not
picked; marking it first again clears both.

**Rationale**: one start path (access checks, branch, brief, pods). Note the name clash: the column and the code word `held` of #2910
mean "auto-start passes over it". New names use `on_hold`, and the `held` of `Candidate` is renamed to `passed_over` in the same change.

## R9. Giving a held worker's pod back: open (M2)

**Decision**: none in this plan. M1 leaves a held worker's pod where it is, as a parked worker's is today. No design was found that gives the pod
back, meets FR-028 and FR-029 for a hold of any length, and relaxes no security check.

**The problem**: the pod can be given back and its volume kept, built on `DaemonInstance.spec.suspended`. But a daemon's certificate lives 24
hours by default and 7 days at most (core `access/ca.rs`), its key is only on the volume, and it is renewed only over an open link, in the last
third of its life (`EnrollmentService::renew` refuses `not_due` before and `cert_expired` after). A pod that comes back later is refused the link, so
its files are there and nobody can reach them. An enrolled daemon gets no second certificate by any other way:

- `EnrollmentService::create` makes no token for its id (`DaemonEnrolled`);
- the listener's endpoint answers `already_enrolled` (`fleet/listener_api.rs`), and the pod is built without enrolment;
- the store takes no token for an id that exists (`redeem_enrollment_issuing`, `DaemonExists`).

That is on purpose: #1729 FR-012 has an expired daemon enrol again, and it then gets a new id (`docs/user-guide/remote-daemons.md`).

**Options** (the user's decision; it changes the scope or a requirement of the spec):

| | What | Security checks | Against the spec | Cost |
|---|---|---|---|---|
| A | A new one-time token for the same id and volume, made when the orchestrator brings the pod back | all three refusals above get an exception; who may use it has to be designed | nothing | an issue of its own with a security review; also the listener and the pod: a scale-up builds no new pod today, and the container `enroll` skips a volume that has a CA file |
| B | A new daemon id on the old volume | no check changes | FR-028 (the worker keeps its identity) | the pod changes too: today's enrolment does nothing on a volume that has a CA file (core `fleet/provisioning/pod.rs`); the claim is named after the instance; unit, session and routes move to another id |
| C | The pod comes back for a minute in the last third of each certificate, renews and goes | none | FR-028, FR-029: when there is no place or node in that time, the files are out of reach for good | a schedule, and places taken by held tasks |
| D | No M2: a held worker's pod keeps its place until the unit is closed | none | FR-028 to FR-030 and SC-008 leave this feature: a hold frees slots, but no pod; FR-004's second sentence ("Its host room MUST be free as soon as its session has stopped") is not met for workers with pods | none |

**Recommended**: D now, so that M1 ships, and A as an issue of its own; M2 follows when A is there. The rest of a design for M2 (suspending in the
listener, the states of the row, the come-back, the files of a unit closed on hold) is kept in [m2-draft.md](m2-draft.md). Two review rounds left no finding open against that part; it can be taken up from there.

**Rejected**: to accept the expired certificate while the orchestrator waits for the daemon (R15 of that commit). It relaxes the check of the date in
two places, and plan review round 2 found four ways round it.

## R10. The try after a cluster without space

**Decision**: the silence of #2915 (`room_backoff`) is the clock for a first task too: "the next try is due" is `!quiet`. A new column
`worker_pods.on_node` is set when the cluster gives the pod its node (the instance's state is `AwaitLink` with no `waiting`, or `Running`: `placed()` of
`worker_pods_store.rs`), whether its daemon ever links or not. The silence is ended when a pod with `on_node` goes, no longer by `running_since`: its
row is deleted, or it is removed for a further attempt, which starts at `on_node` = 0. `AwaitLink` with no `waiting` is also the state before
the scheduler looked at the pod, so `on_node` is set back to 0 whenever the instance is seen waiting for room, and when the start ends
`Failure::NoRoom`: else the delete of that row would end the silence that the same start began, against FR-016. A pod that is removed in
that first moment, before the scheduler looked, ends a silence early; that costs one try.

**Rationale**: FR-016 wants the try when a pod that had a node goes. `running_since` is set only when the session runs, so a pod released while
it pulls its image, waits to be online, clones or is held while it starts would free a node, and the first task would still wait up to 60 minutes.

## R12. Client

**Decision**: four requests that change (`hold_task`, `resume_task`, `run_task_first`, `clear_task_first`) and one that reads
(`get_first_room`), all of them on the existing socket. The rows carry the marks; counts of held items are derived from the rows, as
the others are. The dialog is a new `RunFirstDialog` on `AppDialog`, with `Choice role="checkbox"`; no new primitive is needed.
Whether the picks free enough is computed in the client from numbers the server sent, so that it answers without a request.

**Rejected**: a drag to the top of TODO as "first" (the order in TODO stays, FR-015; it cannot name tasks to hold).

## R13. Tests without a cluster

**Decision**: M1 has its own target `tests/hold_and_first.rs`, beside and like `tests/bounce_limit.rs` (#2961): a real orchestrator, a
real daemon over the link, the agents' tools over the daemon's tool server, the user over `/api/ws`, a scripted GitHub. It runs the
CLI of `structured::fake_stream_cli` with a turn that starts a child process, so that cutting a turn off is seen on real processes.
What concerns workers with pods of their own (a hold while the pod starts, the tries after a cluster without space, a held worker whose pod stays) is
tested in `tests/orchestrator/worker_pods.rs`, where every played pod is a real daemon with a home of its own.

**Rejected**: a kind test (minutes, and M1 has nothing that only a cluster shows: no pod is given back, FR-032).

## R14. Milestones

**Decision**: one pull request, M1: everything without giving pods back. M2, the pods, waits for the answer to R9. **Rationale**: jaro wants few, large
pull requests; M1 alone gives hold, resume and run first on every installation and needs nothing of M2. Where workers have pods, a held worker's
pod keeps its place, as a parked worker's does today, and the board says so. **Rejected**: more parts (hold; run first; client): hold without the web
board or run first is not what was asked.
