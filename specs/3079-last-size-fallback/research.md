# Research: 3079

## R1. How the choice reaches the pod

- **Decision**: a boolean `spec.keepLastSize` on `DaemonInstance`, patched by the orchestrator as `suspended` is; the listener reads the size from `status.applied`.
- **Rationale**: #2996 FR-037 and FR-038 allow only the custom resources and no size in an instance. `status.applied` is what the pod last bound to a node was made from,
  is kept while there is none, and is what the wait is judged by. The right to patch exists (`provisioner-crd-rbac.yaml`).
- **Rejected**: a size in the instance's spec (forbidden); an entry per worker in `WorkerSettings` (it is the project's values, and every change starts a comparison for all workers);
  an annotation (no schema, so an older installation could not be told apart); the orchestrator patching the Deployment (no such right).

## R2. The order of the row and the cluster

- **Decision**: the row first, then the flag; a definitely refused patch takes the row back, an unclear one does not; the driver sets or drops the flag until it is as the row says.
- **Rationale**: the row's compare-and-set decides between two users, a discard and the driver. After a crash the choice is there and is carried out. An unclear patch (time-out) may have landed, and a smaller pod may already be placed. Taking the row back then would leave a worker at its last size that nobody chose there, started again for the old kill.
- **Rejected**: taking the row back on every failure (see above); the flag first (a crash leaves a smaller pod without a choice in the row, against SC-004); a write-ahead row as `worker_settings_writes` (needed there for a value
  whose loss cannot be seen; here one read shows the flag).

## R3. When the flag goes

- **Decision**: at the end of the choice (for *back*: when the session is up, not when the daemon links), as an effect repeated until it is seen gone. The worker is told as back without a wait for it.
- **Rationale**: a placed pod is not touched by a change of values, so nothing restarts. Waiting would keep a working worker "away" while the API server is down.
- **Rejected**: the listener drops it when the pod is bound (it writes only status today, and a pod that fails before the worker is back would lose the choice, against the edge case).

## R4. The kill from before the choice

- **Decision**: the row keeps time and memory limit of the choice; one core function compares `WorkerFailure.at` and a limit with them, for `wants_restart` and for the workers that a proposal starts again.
- **Rationale**: the evidence stays as it is, so the diagnostics still show the kill. It holds after a lowered value (still at most the limit at the choice) and ends with a value above it, without a write.
- **Rejected**: deleting the failure (evidence lost, and a proposal could not cite it); a flag "do not restart" (does not know of later kills or raises).

## R5. The answer about room without a new right

- **What is readable today**: the orchestrator reads `DaemonInstance`s and their status. The listener also reads pods and Deployments of the sessions' namespace. Nobody reads nodes,
  `ResourceQuota`s or pods of other namespaces.
- **What it proves**: a pod that no node takes, with the scheduler's words `0/3 nodes are available: 2 Insufficient memory, 1 node(s) had untolerated taint…`. The scheduler looks at taints and closed
  nodes before resources and names one of the first or all lacking resources per node. Our worker pods have no tolerations, selectors or affinity. So when `Insufficient memory` plus the closed nodes is all
  nodes, each open node has less free memory than the pod's request `r`. The scheduler looks again at each change that could help, so the words are of now.
- **Decision**: *no room* for a resource when `asked >= r + b`, with `b` the largest request that a worker to be started again gives back (0 for one more worker).
  Proof: an open node with `w` of the `k` old pods has less than `r + w*b` free after they end. For `w = 0` that is less than `asked`: no new pod fits. For `w > 0` it is at most `w*(r + b) <= w*asked`: fewer than `w` fit.
  So fewer than `k` fit in all. A worker whose old size is not known gives *not known*. Only the text before `preemption:` is read.
- **A quota's refusal gives *not known***: the ReplicaSet controller tries again after up to 1000 s, so its words can be older than FR-020 allows.
- ***There is room*** needs the free size of the nodes and the quotas. Neither is readable. It stays in the contract (FR-018) for a later change; no code pretends to compute it.
- **Rejected**: a `ClusterRole` for nodes, also an optional one, and a `Role` for `resourcequotas` (the coordinator's decision: no new right); a probe pod (takes room, and is a new kind of pod);
  "there is room" when no pod waits (a guess, against SC-007).

## R6. A request of its own for the answer

- **Decision**: `get_proposal_room`, asked by the open card.
- **Rationale**: the questions are pushed to all windows on every change; a cluster call in that path could hold them up (FR-022), and a pushed answer would grow old (60 s).
- **Rejected**: a field of `WorkerProposal`; a loop that keeps an answer for each open proposal.

## R7. The last size in the row

- **Decision**: written into the row while the worker waits.
- **Rationale**: the board's rows are made from the database alone. It is shown only; the listener's `status.applied` decides.
- **Rejected**: a read of the cluster for each board.
