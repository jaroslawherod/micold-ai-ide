# Orchestrator bots: minimal distributed set and dedicated pods

Issue #2446, epic #2286. This file cuts [plan.md](plan.md) to the smallest set of milestones that
lets coordinators and workers run **unbound to one project and one daemon, placed automatically**,
and then plans the move of daemons to **dedicated pods**. It does not change the plan: milestone ids,
scopes and decisions are the plan's and [the decisions log](../../docs/design/orchestrator-roles-decisions.md)'s.
Where this file cuts a milestone smaller, the cut is named; the rest of the milestone stays in the
plan for later.

## Goal of the minimum

- **(a) Roles.** `coordinator` and `worker` are stored by the runtime and enforced by it.
- **(b) No project binding.** A coordinator has no project; the user selects the projects it may use
  at creation; the runtime enforces the selection.
- **(c) Automatic placement.** The orchestrator chooses the daemon for every coordinator and worker
  from registry facts (capacity, health, project reachable), never the agent or the user.

User rules kept: the runtime does as much as possible, agents little (plan decision 2); one session
per worktree (decision 3).

## Decisions taken here

| # | Question | Decision | Why |
|---|---|---|---|
| D1 | Is restart on another daemon (M19) in the minimum? | **No, deferred.** | The issue asks for it "if that is cheap". It is not: M19 needs M22 fencing, which needs M6 messages and M9 the restart ladder, which needs M7 events; a restarted coordinator also needs M13 to M15 (git server, pushed state, lease). That is six or more milestones, three at `effort:high`. Same-daemon recovery already exists (auto-resume after a daemon restart, #2383). |
| D2 | Where does a coordinator's state live in the minimum? | **A local state area on the daemon it is placed on** (M14 cut, no M13). | Decision 3 needs a worktree that belongs to no project; a local git repo gives it. Durability across a daemon loss comes with M13 to M15, which only matter once D1's restart exists. |
| D3 | Is the queue (full M5) in the minimum? | **No: unit rows only.** | Placement needs to know where a unit runs; ordering, overlap holds and deps do not. A start without capacity is refused with `no_capacity`; the coordinator retries (today's skill already does). |
| D4 | How does a project-less coordinator reach its workers? | **M24 cut to project-qualified refs forwarded by the orchestrator.** | Today's micold tools are scoped to the caller's project; a coordinator has none. Without M24 (b) and (c) cannot be used together. |
| D5 | Templates (M16) and the web creation page (M21)? | **Deferred.** | Creation needs only the M12a user API; the template parameter is optional. |

## Kept milestones, in dependency order

| Order | Milestone | Issue | Needed for | Depends on | Smallest acceptable scope | Size |
|---|---|---|---|---|---|---|
| 1 | M1a depth limit | #2413 | (a) | none | As specified in `specs/2286-orchestrator-bots-m1-depth`. | M |
| 2 | M1b stored role | #2414 | (a) | M1a | `role` and `depth` stored at creation, agents cannot set them, `neighbourhood` reports them. | S |
| 3 | M2 one session per worktree | #2415 | (a), user rule | M1b | Second session in a worktree refused; resume and `/clear` keep the binding. | S |
| 4 | M3 role policy rows | #2416 | (a) | M1b | Worker cannot create or delete sessions or worktrees; coordinator cannot write repo files or push; warn mode per row. | M |
| 5 | M23 refusal codes | #2448 | (b) `project_not_assigned`, (c) `no_capacity` | M3 | Table with the codes the minimum uses (M3 rows, `depth_limit`, `no_capacity`, `project_not_assigned`); later milestones add theirs. | S |
| 6 | M4 start gate and cap | #2449 | (c) capacity | M3 | Pure core gate from the daemon's own cgroup, coordinator one third; replaces `supervisor.sh cap/gate`. | M |
| 7 | M5 unit record (cut) | #2450 | (c) where a unit runs | M4 | Implicit coordinator row and unit rows (project, worktree, attempt, state, PR, daemon). No queue, deps or gates (D3). | S |
| 8 | M12a coordinator creation, project selection | #2451 | (b) | M5, M23 | User-only `create_coordinator {name, projects[]}` and `set_coordinator_projects`; template optional (D5). | M |
| 9 | M12b selection enforcement, project-less parent | #2447 | (b) | M12a | `project_not_assigned` at worker creation; project-less parent in the parent link and `neighbourhood`. | S |
| 10 | M17 daemon registry facts | #2452 | (c) | M4 | Each daemon reports limit, headroom, live units, load, projects held, health over its link. | M |
| 11 | M14 coordinator state area (cut) | #2453 | (b) a worktree with no project | M2, M12a | Local git repo on the placed daemon, session bound to it; no push, lease or template (D2). | S |
| 12 | M18 daemon selection and start | #2454 | (c) | M5, M14, M17 | Pure `placement.rs`; reserve 120 s, start, confirm, retry on the next candidate; no daemon id in any result. M13 and M16 not needed (D2, D5). | L |
| 13 | M24 cross-project tools (cut) | #2455 | (b) with (c) | M12b, M18 | Project-qualified refs for the coordinator's tools, forwarded by the orchestrator to the daemon holding the unit; worker replies routed back (D4). | L |

The plan's edges M18 → M13, M16 and M12a → M5 (full) are replaced by the cuts above; M14 here
depends on M12a instead of M13. Parallel lines: M17 can start after M4, beside M5, M12a and M14; the
pods line below can start at once.

Total: 13 milestones, 4 already filed (#2413 to #2416), 9 new (#2447 to #2455). Two are L, five M,
six S.

## Deferred milestones

| Milestone | Why it can wait |
|---|---|
| M5 rest (queue order, overlap hold, deps, decision gate) | Placement needs only unit rows (D3). |
| M6 durable typed messages | Today's `send_parent_input` and `Q`/`A`/`DONE` text work once M24 routes them; ids, replay and acks are robustness. |
| M7 events to the coordinator | The skill's heartbeat keeps working; events make it prompt, not possible. |
| M8 PR events | The coordinator reads PR state with `gh` today. |
| M9 restart ladder and reset | Same-daemon auto-resume exists (#2383); the ladder is needed for M19 (D1). |
| M10 cleanup after done | The skill's cleanup rule keeps working. |
| M11 approvals and runtime merge | Merges follow today's rule (standing permission in the skill). |
| M13 internal git server | Needed only for state that survives a daemon loss (D2). |
| M15 lease, epoch and move | No move or takeover without D1. |
| M16 templates | Creation works without one (D5). |
| M19 restart on another daemon | Not cheap (D1). |
| M20 role preambles, skill shrink | The skills stay the instructions until the rules they carry move into the runtime. |
| M21 web registry and question inbox | Creation goes through the M12a API; questions keep reaching the user through the bot session. |
| M22 attempt and reader fencing | Only needed once a unit can have two attempts on two daemons (M19). |
| M25 budgets and audit | The cap and per-rule audit of M3 and M12a cover the minimum. |

## Dedicated pods

Today (verified in `deploy/helm/micold`): one orchestrator Deployment holds `daemons.count` daemon
**sidecars** (`templates/deployment.yaml`, `range` at about lines 46-73 for the seed init containers
and 250-286 for the daemons). They share the pod's `run` emptyDir at `/run/micold`, where each daemon
dials the orchestrator's Unix socket (`/run/micold/orchestrator.sock`, `SEED_ORCHESTRATOR_SOCKET`;
derived by `crates/micold-core/src/endpoint.rs` `orchestrator_beside`). In persistent mode every
daemon's directory is `daemon-<i>` on the orchestrator's own `data` PVC mounted at
`/var/lib/micold-daemons` (`_helpers.tpl` `micold.daemonDir`, `micold.daemonMount`). Each sidecar has
its own `/tmp` emptyDir because its endpoint socket lives there. `daemons.resources` (limit 8Gi and
4 CPU, request 512Mi and 500m) applies per container.

The remote path already exists: the mTLS link listener (`link.enabled`, port 8443, Service and
optional TLSRoute), the enrollment listener (`orchestrator.enroll`) and the daemon's TLS WebSocket
dial (`crates/micold-daemon/src/orchestrator_link/mod.rs`). The orchestrator never dials a daemon;
the daemon dials out (`orchestrator/directory.rs`). The desktop client also creates one pod per
daemon in a cluster already (`docs/user-guide/kubernetes-daemons.md`).

### What breaks when the pod is no longer shared

| Assumption | Where | In its own pod |
|---|---|---|
| Daemon reaches the orchestrator through a Unix socket on the shared `/run/micold` | `deployment.yaml` (`run` volume, `SEED_ORCHESTRATOR_SOCKET`), `files/seed-catalog.sh`, `endpoint.rs` `orchestrator_beside` and `link_endpoint` | Use the link Service over mTLS; seed writes a URL and CA, not a socket. |
| Daemon directories live on the orchestrator's PVC | `_helpers.tpl` `micold.daemonDir`, `micold.daemonMount`; `hostData` `daemon-<i>/` | One PVC per daemon pod (`volumeClaimTemplates`). |
| Daemon identity is the sidecar index | `SEED_NAME=local-<i>` in `deployment.yaml` | StatefulSet ordinal, client certificate per pod through enrollment. |
| Test daemon and e2e use the shared socket via `kubectl exec` into the orchestrator pod | `deployment.yaml` `test-daemon`, `crates/micold-daemon/src/e2e_link.rs` | Dial the link Service from a test pod. |
| Builds share one `target-shared/` and one lock beside the root checkout | `scripts/build-lock.sh` (target dir from the common git dir; lock on the git dir) | Per-pod cache and lock; size each PVC for one cache (about 30 GB for this repo per the script's comments) or share a read-only cache. |
| Worktrees under `<clone>/.claude/worktrees` of one clone root | `crates/micold-daemon/src/runs.rs`, `storage.clone_root` | Fine per pod (each pod clones); no cross-daemon worktree paths may be stored. |
| One cgroup limit sets the number of live units (host daemon 6 GiB, three units) | `scripts/autopilot/supervisor.sh` cap and gate, `scripts/lib/memory.sh` | Per-pod cgroup: M4's gate is per daemon, M17 sums them; see below. |
| Hook relay to loopback | `crates/micold-daemon/src/status_relay.rs` posts to `127.0.0.1` | Within the daemon's own pod; expected to keep working. Not verified. |
| `git stash` shared across worktrees of one clone | CLAUDE.md | Per pod; no change needed. |

Not verified: the shape of the directory's daemon record (`orchestrator/directory.rs`), and whether
the 6 GiB host figure is set anywhere in the repo (only test fixtures use it:
`crates/micold-daemon/tests/sampler.rs`, `crates/micold-core/tests/fixtures/memory-budget.json`).

### Per-pod limits and the live-unit cap

- Each daemon pod has its own `resources`; Kubernetes gives it its own cgroup, which M4's gate reads
  (`crates/micold-daemon/src/memory.rs`, `CgroupSource::host()` in `server.rs`). The cap per pod is
  `floor((limit - 1536) / 1536)` workers with a coordinator at one third, as on the host today.
- The cluster-wide live-unit cap is the sum over healthy pods, from M17 facts; M18 places on the pod
  with headroom and refuses with `no_capacity` when none has it. The "three live units" rule of the
  6 GiB host daemon stays only for a single host daemon.
- With one pod per coordinator and per worker (Pods 5) the cap becomes the namespace's quota, and a
  coordinator pod gets a small limit, a worker pod a build-sized one.

### Steps, in safe order

| Order | Step | Issue | Depends on |
|---|---|---|---|
| P1 | Daemons in their own pods (StatefulSet, PVC per pod, mTLS link, enrollment), `daemons.mode: sidecar\|pod`, default `sidecar` | #2456 | none |
| P2 | Remove shared-pod assumptions from tests, seeding and scripts; kind e2e in pod mode | #2457 | P1 |
| P3 | Per-pod limits, per-pod build cache, cluster-wide cap | #2458 | P1, M4 #2449, M17 #2452 |
| P4 | Migrate: both modes, drain sidecars, flip default, delete sidecar mode one release later | #2459 | P2, P3, M18 #2454 |
| P5 | One daemon pod per coordinator and per worker, created on demand | #2460 | P4, M18 #2454; durable coordinators need M13 to M15, restart needs M19 |

P1 to P3 are independent of the role work and can run beside M1a to M5. No data is copied in P4:
worktrees come back from pushed branches, and the old sidecar directories stay read-only until the
sidecar mode is deleted.
