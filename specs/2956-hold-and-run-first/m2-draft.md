# M2 draft: give a held worker's pod back (#2956)

Not part of this plan: see [research R9](research.md). This is the design of the first plan review round (commit 7abb1df1b), kept because
that commit does not reach `main`. Its R10 is replaced by R10 of research.md, and its R15 (an expired certificate accepted) was rejected.

## From research.md

### R9. Giving a held worker's pod back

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

### R10. The try after a cluster without space

**Decision**: the silence of #2915 (`room_backoff`) is the clock for a first task too: "the next try is due" is `!quiet`. A new column
`worker_pods.on_node` is set when the pod was placed and cleared at each resume; the silence is ended when a row with `on_node` is
released or becomes `suspended`, no longer by `running_since`.

**Rationale**: FR-016 wants exactly these moments. `running_since` stays set for a pod that came back and found no node, whose removal
frees nothing and would end the silence at once: a loop of tries.

### R11. Work saved after a unit closed on hold

**Decision**: what is unsaved is read (`check_unsaved_work`) in `suspending`, before the pod goes, and stored in the row; it is "unknown"
when it cannot be read in 20 s. A unit that ends while `suspended` is released when nothing is unsaved;
otherwise the row stays `suspended` with `over` set: files without a pod. `start_worker_session` on such a row notes the wish; the place is given in `settle` as an ask
with host room only, in the class of returns; then the row is `kept` as #2915 knows it. A discard releases it with no pod.

**Rejected**: starting the pod to check at the close (FR-030 forbids it; it may never get a place).

### R15. A certificate that expired during the hold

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
## From data-model.md

#### `worker_pods` (0035, M2)

| Column | Meaning |
|---|---|
| `on_node` INTEGER DEFAULT 0 | its present pod was given a node (R10) |
| `wanted_since` BIGINT NULL | a user asked for the pod of the files of a closed unit |

`attempts`, which counts the failed attempts of a start, is set to 0 with `suspended` and then counts those of the come-back.

### `WorkerState` (M2, `worker_pod.rs`)

| State | Place | Leaves by |
|---|---|---|
| `running` | yes | item on hold and session ended → `suspending` |
| `suspending` (new) | yes | check of unsaved work read or 20 s over, `Effect::Suspend`, instance seen `Suspended` → `suspended`, or `releasing` when the unit is over and nothing is unsaved |
| `suspended` (new) | no | admitted in the tick → `resuming`; unit over → `releasing` when nothing is unsaved. With unsaved work it stays, with `over` set: *files without a pod*. Then: wanted and admitted → `resuming`; discarded → `releasing` |
| `resuming` (new) | yes | `Effect::BringBack`; daemon linked with a certificate that is valid (R15) → `running` (or `kept` when the unit is over); no space → `suspending`, silence begins; held again → `suspending`; third failed attempt → `suspending` and the item BLOCKED `worker_failed` |
| `starting`, `checking`, `kept`, `releasing` | as today | a hold while `starting` ends the start as `cancel_task` does, with the item `OnHold` in TODO |

- `suspending` that was entered from a failed `resuming` makes no new check: the files did not change since the last one.
- The row's change to `resuming` is written in the board's transaction of the tick (`Beside.pods`, expected state `suspended`), with the slot.
  So slot and place are taken together or not at all, and a restart finds both. The place is counted in the same transaction, from the rows
  read under the board lock that an insert takes as well (`worker_pods_store.rs`), so that none is given twice (R5).
- The change to `suspended` clears `room_backoff.quiet_until` when `on_node` was set, and so does the delete of a row.
- `Book.claims` leaves out `suspended`. In the listener, a `Suspended` instance of role `worker` does not count against `maxInstances`; it
  is reported `Suspended` only when its pod is gone, and its next start is checked against the limit before it is scaled up (R9).
- No way out of `resuming` deletes the instance: `Effect::BringBack` and `Effect::Suspend` are the two calls of R9.

