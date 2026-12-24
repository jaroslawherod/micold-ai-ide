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
judged for every kind of ask in one place. Within the classes "returns" and "forward moves" the present order (`first()`: best
position of each coordinator, the longest waiting of these first) stays, so boards without holds behave as before (SC-010). Tasks
without a slot go by the longest wait (FR-013); no existing test has two of them that compete.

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
a place that a `create_worktree` or a coordinator took since the look is seen. Rows change to `resuming` only there.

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
not stored. The column `hold_note` keeps what is to be told until then.

**Rationale**: FR-012 asks for one message; the same body lets the worker prompt treat both alike. Messages and answers stored
meanwhile stay unread in the inbox and are read by the same `read_inbox` (`words` in `board_sessions.rs` types one pointer).

## R8. Starting a first task

**Decision**: `first_start_tick`, called in the watch before `auto_start_tick`, picks with `queue::first_start_pick` and starts through
`serve_queue("start_task")`, as auto-start does; the two share the loop body. The result is told with the events `auto_started` and
`auto_start_failed`, which get `"first": true`. An item whose last start failed (`queue_tasks.held` or `last_start = failed`) is not
picked; marking it first again clears both.

**Rationale**: one start path (access checks, branch, brief, pods). Note the name clash: the column and the code word `held` of #2910
mean "auto-start passes over it". New names use `on_hold`, and the `held` of `Candidate` is renamed to `passed_over` in the same change.

## R9. Giving a held worker's pod back

**Decision**: `worker_pods` rows get three states, `suspending`, `suspended` and `resuming`. The files of a unit that was closed on hold are a
`suspended` row whose `over` is set; they need no state of their own. A `suspended` row is no claim in the `Book`.

*The orchestrator* (`fleet/provisioning/{mod,crd,supervisor}.rs`, `provisioning/state.rs` of core). `Supervisor::start` cannot bring the pod
back as it is: for a worker, `CrdProvisioner::start_instance` deletes the instance, and the listener its claim, when the bound for room
passes, when the bound to enrol passes and on a cancel. So `StartRun` says what giving up means, `GiveUp::Delete` (all starts of
today) or `GiveUp::Suspend`, and the three exits call one function that does the one or the other. Two methods of the `Supervisor` use it:

- `bring_back(id)`: `start` with `GiveUp::Suspend`.
- `suspend(id)`: cancels a start that is under way and sets `spec.suspended`, from every state but `Removing`; doing it again changes nothing.
  `Failed` to `Stopping` becomes a legal transition, for the exits that leave the instance as it is (listener or API down).

*The listener* (`reconcile.rs`, `spec.rs`, `listener/executor.rs`), for an instance of role `worker` only:

- it reports `Suspended` when the pod is gone (`PodState::Absent`), not already when it scales to zero; until then the instance counts;
- `Suspended` fills no place of the template: `DaemonInstanceStatus::counts` takes the role, as the status alone does not know it;
- the branch `replicas == 0` compares with `maxInstances` before it scales to 1, and otherwise sets `Pending` with `TemplateFull` and does
  not scale. The present check is only in `apply`, for an instance without a workload.

A coordinator's and an owner's daemon keep today's rules. The place counts as free when the listener reports `Suspended`.

**Rationale**: suspending exists: the listener scales to zero and keeps the claim, the identity and the secrets, `pod_ports::cluster` leaves
suspended instances out already, and a stopped coordinator comes back this way. What is new is one choice at three exits and one rule for
one role. Without the change of the listener the orchestrator would give the place away and the listener refuse the next pod.

**Rejected**: a retention policy `keep` for the claim and a new instance at the resume (a new identity and new secrets, against FR-028;
worker templates may not use it, as nothing would delete the claims of ended workers); a second provisioner for come-backs (the same waiting
loop twice); keeping the pod of a held worker, as M1 does (D8, FR-028: the hold would free nothing where pods are scarce); a snapshot of the
workspace in the orchestrator (size, stashes, a second truth).

## R10. The try after a cluster without space

**Decision**: the silence of #2915 (`room_backoff`) is the clock for a first task too: "the next try is due" is `!quiet`. A new column
`worker_pods.on_node` is set when the pod was placed and cleared at each resume; the silence is ended when a row with `on_node` is
released or becomes `suspended`, no longer by `running_since`.

**Rationale**: FR-016 wants exactly these moments. `running_since` stays set for a pod that came back and found no node, whose removal
frees nothing and would end the silence at once: a loop of tries.

## R11. Work saved after a unit closed on hold

**Decision**: what is unsaved is read (`check_unsaved_work`) in `suspending`, before the pod goes, and stored in the row; it is "unknown"
when it cannot be read in 20 s. A unit that ends while `suspended` is released when nothing is unsaved;
otherwise the row stays `suspended` with `over` set: files without a pod. `start_worker_session` on such a row notes the wish; the place is given in `settle` as an ask
with host room only, in the class of returns; then the row is `kept` as #2915 knows it. A discard releases it with no pod.

**Rejected**: starting the pod to check at the close (FR-030 forbids it; it may never get a place).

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
M2 extends `tests/orchestrator/worker_pods.rs`, where every played pod is a real daemon with a home of its own; the played listener gets
`suspended`. One new kind check, because only a cluster shows that the pod goes and a new one comes back on the same claim (FR-032).

**Rejected**: a kind test of the whole flow (minutes, and it proves nothing more about the orchestrator's code, constitution I).

## R14. Milestones

**Decision**: two pull requests. M1 is everything without giving pods back; M2 is the pods. **Rationale**: jaro wants few, large pull
requests; M1 alone gives hold, resume and run first on every installation, and where workers have pods a held worker's pod keeps its
place until M2, as a parked worker's does today, and the board says so. **Rejected**: three or more (hold; run first; client;
pods): hold without the web board or run first is not what was asked.

## R15. A certificate that expired during the hold

**Fact**: a daemon's certificate lives 24 hours by default and 7 days at most (`access/ca.rs`) and is renewed only over an open link. After a
longer hold the link of the daemon that comes back is refused, in the TLS handshake (`fleet/link_listener.rs`) or at the challenge
(`fleet/link.rs`), and it gets no token again (`already_enrolled`).

**Decision**: a link with an expired certificate is accepted while, and only while, the orchestrator itself waits for that daemon: it started
its pod and `LinkOutcomeSink` has an open `expect` for the id (new: `awaits(id)`), which ends with the link or the bound to enrol. All
other checks stay: the chain to the CA, the proof of the key, the id, the revocation. `EnrollmentService::check_connect` gets the answer as an
argument and gives such a link an identity that ends in 60 seconds; the daemon renews at once, since its renewal is past due, and the
present `renew` and `expiry` do the rest: without a renewal the link is closed. In the listener the client verifier asks the same question
when the only fault is the date. The row leaves `resuming` when the daemon is linked and `EnrolledDaemon.current_expires_at` is in the future, so a link
that breaks before the renewal is a failed attempt and not a worker that can never link again. The same holds for the files of a closed unit.

**Rationale**: the identity, the key and the volume stay (FR-028), nothing of the daemon and nothing in the pod changes. What the short life of
a certificate protects from, a stolen key that is used later, stays: it opens a link only in the minutes in which the
orchestrator starts that very daemon. The rule names no worker, so a coordinator's daemon that was stopped for longer than a day links again as well.

**Rejected**: a new enrolment token at the resume (the listener would have to change the pod's init containers and secrets, the daemon to
overwrite its key; the service refuses a second enrolment of an id by design); certificates without an end for workers; starting the pod
once a day to renew (it may get no place).
