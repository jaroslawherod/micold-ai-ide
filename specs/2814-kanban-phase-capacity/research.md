# Research: Workers manage work as a kanban with phase capacity

Facts checked in the tree at origin/main `9c59c642`; PR #2812 at `5452050d`. GitHub API behaviour is from knowledge of
the API, not tested here; the points marked **to check** are the first tests of their milestone.

### R1. One pure engine decides every move

**Finding.** The queue rules are pure functions over a `Task` list (`crates/micold-core/src/orchestrator/queue.rs`), and
the service calls them around single conditional updates (`src/orchestrator/queue.rs` of `micold-daemon`).

**Decision.** `board.rs` in core: `start_check`, `observe`, `settle`. The service only loads, calls and stores.

**Rejected.** Rules in SQL (two dialects, no table tests, no chain). A handler per event that moves its own item (the
exchange of FR-009 and the slot rule of FR-019 need the whole board). A workflow library (a dependency for one table).

### R2. A row lock per tenant serializes the board

**Finding.** `StoreHandle::begin_write` (`src/orchestrator/db/mod.rs`) starts with `DELETE FROM bootstrap WHERE 1 = 0`.
On SQLite that takes the write lock. On PostgreSQL a `DELETE` that matches no row locks no row, so two transactions can
both count `2` and both take the third slot.

**Decision.** Each board transaction first runs `INSERT INTO board_versions (tenant_id, version) VALUES ($1, 1) ON
CONFLICT (tenant_id) DO UPDATE SET version = board_versions.version + 1`. It locks that row on PostgreSQL until the
commit and works on both dialects. A test with two PostgreSQL connections shows one start and one refusal.

**Rejected.** `SELECT ... FOR UPDATE` and advisory locks (not in SQLite). `SERIALIZABLE` with retries (every caller needs
a retry loop). A mutex in the process (wrong as soon as two orchestrators overlap during a rollout).

### R3. Effects are reconciled, not fired

**Decision.** A move is stored first. What must follow (park, resume, comment, merge, close) is derived again from the
stored state on every run, with a marker of what is done (`parked_at`, `posted_version`, the result per PR on the
decision). Messages carry a key, so storing one twice stores it once, as `event_key` does today.

Overlapping runs (many triggers and a 2 s tick) would both find an effect due. A per-task lock orders them in one
process; a claim column with a 60 s expiry (`posting_at`, `resume_started_at`, `merging_at`) orders them across two
orchestrators and a crash. `merging_at` also holds the item, because a merge that is under way cannot be called back:
only a read of its outcome ends that hold.

**Rejected.** An outbox table with a worker (a second queue with its own retries, and a stale entry can act after the
item moved on). Effects inside the transaction (a GitHub call would hold the board lock). Effects once after the commit
(a crash in between loses them, and SC-004 needs the restart case). Only a lock in the process (wrong while two
orchestrators overlap in a rollout).

### R4. Parking is `SessionStop`, not `end_session`

**Finding.** `LinkDirectory::end_session` kills the session and deletes its record. `ClientMsg::SessionStop` is a
"graceful stop, no restart": `stop_session_gated` in `state.rs` marks it stopped and keeps the record. `restart_session`
already sends `SessionStop` then `SessionRestart`, which resumes the conversation. A stopped session is read as a dead
worker in two places: `settle_exited` and `gone_sessions` in `messages.rs`. `apply_room` in `coordinator_calls.rs` counts
every running unit against its daemon, live or not.

**Decision.** Add `stop_session` to `LinkDirectory` over the existing message; no wire change. `units.parked_at` is
written before the stop. The two readers, the stuck rule of #2812 and `apply_room` skip a parked unit.

**Rejected.** A new unit state `parked` (every `match` on `running` would have to allow it, and the index
`units_one_live_per_worktree` would free the worktree). Leaving the session idle (it holds a machine slot, FR-030).

### R5. Resuming

**Decision.** `restart_session`, then deliver the durable event by the built pointer path. A session counts as resumed
when the snapshot shows it live. When it is still not live after 60 s the item shows the cause and the next run tries
again (`resume_started_at`, `resume_failures`). After three failures a new session starts in the same location through
`create_session`. Messages are addressed to a session id (`inbox` in core `message.rs`) and `units.session_id` is written
only on insert today, so one transaction moves both to the new session before brief, plan and cause are sent. Crashes
after a successful resume belong to the ladder of #2812.

**Rejected.** Storing the event a second time for the new session (two messages for one cause, and answers would still
be lost). Always a new session (loses the conversation, costs tokens). A second backoff ladder (the spec forbids it).

### R6. One GraphQL read supplies the new PR facts

**Finding.** `read_query` in `pr_monitor.rs` reads state, head, `reviewDecision` and the first 100 check contexts, up to
50 PRs per request. It reads no links, no mergeability and no single reviews, and it cannot see checks past 100.

**Decision.** Add to the same query: `isDraft`, `mergeable`, `mergeStateStatus`, `latestReviews(first: 20) { id state
submittedAt url }`; `detailsUrl`, `startedAt` on `CheckRun`, `targetUrl`, `createdAt` on `StatusContext`;
`statusCheckRollup { state contexts { totalCount } }`; the repository's `squashMergeAllowed`, `mergeCommitAllowed`,
`rebaseMergeAllowed`. With more than 100 contexts the rollup `state` decides. `mergeable: UNKNOWN` changes nothing: GitHub
computes it later and the next cycle reads it. Requested changes come from `latestReviews`, because `reviewDecision` can
be empty in a repository without required reviews (**to check** against a real repository).

"All checks" stays the rule (spec, Assumptions). Telling required checks apart would need `isRequired(pullRequestNumber:)`
on each context, which one batched query over many PRs cannot vary cheaply; it is left out.

The poll is up to 20 s old (`poll_interval`), so a report of a returned item reads its PRs once at that moment with the
same query. Reports are few, so the reads still grow with PRs only.

**Rejected.** Judging the report on the stored record (a pushed fix would be refused, or an old green would count). REST
calls per PR (reads would grow with checks and reviews). Webhooks (the orchestrator is not reachable
from GitHub in a local install).

### R7. GitHub writes

**Finding.** `HttpGh::run` sends `GET` for every path but `graphql`; there is no write path to GitHub in the orchestrator.

**Decision.** `GhRequest` learns `-X <method>` and sends its fields as a JSON body; `github_writes.rs` wraps the calls:

| Call | Request | Safe to repeat because |
|---|---|---|
| plan comment | `POST /repos/{r}/issues/{n}/comments`, then `PATCH /repos/{r}/issues/comments/{id}` | the claim `posting_at` allows one run at a time, and a hidden marker `<!-- micold:plan:<task id> -->` is searched before a second `POST` |
| merge | `PUT /repos/{r}/pulls/{n}/merge` with `sha`, `merge_method` | GitHub refuses another head, and merges a PR once |
| close | `PATCH /repos/{r}/pulls/{n}` with `state: closed` | closing a closed PR changes nothing |
| labels | `GET /repos/{r}/issues/{n}` | a read |

The method is squash when allowed, else merge commit, else rebase. **To check**: the status GitHub answers for a changed
head and for a conflict; the code does not rely on it, because a refused merge is classified from a fresh read.

**Rejected.** Auto-merge by GitHub (it would merge a later commit, FR-042). Merging in a worker session (tokens, and the
approval would be a prompt). `gh` in the orchestrator image (a new binary; the runner is built).

### R8. A second start of a rejected item

**Finding.** The worker's branch is `task-<first part of the id>` (`task_branch`), and `boot` finds a unit by it. A
second start would meet the first one's branch, worktree and unit.

**Decision.** `queue_tasks.attempt`, raised on "back to TODO". The branch of attempt 2 is `task-<part>-2`. The old unit is
closed; its workspace is left to the cleanup of #2812.

**Rejected.** Reusing the branch (the closed PR's commits would be in the new work). A new task (the spec says the item
keeps its position, brief, plan and note).

### R9. The kind end-to-end tests drive the API

**Decision of jaro (2026-12-21).** The end-to-end tests run against the backend API. No browser: it takes too long. The UI is
tested in parallel against a fake backend. He asked for another approach if this risks many regressions; R12 answers that.

**Finding.** The Rust suite `crates/micold-e2e/tests/coordinator` already does this for #2778: a client connection
(`src/ws.rs`), the agent tools through the token of a real session's MCP binding file (`src/mcp_tools.rs`), a fake GitHub
scripted by `POST /__pr`, PR polls every 5 s (`ci/tokens.yaml`). It runs in shard `tokens` of the job `kube-e2e` on every pull
request with code. The daemons there run the image's real `claude`, not signed in. `binding_files` reads one of the two
daemon containers, so a worker placed on the other one cannot be driven by its tools today.

**Decision.** `board.rs` in that suite holds K1 to K3. `binding_files` takes the daemon's container, so the tests reach a worker
on either. "The board shows" becomes: `list_queue` answers it and a second client connection gets the row within 5 s. The
content a worker reads (`returned`, answers) is read from the inbox of its session's new process.

**To check first in M2**: a `claude` that is not signed in has no conversation to resume. If the restarted process does not stay
live, the runtime must replace the session (R5), which K2 then proves; the resume with a conversation is proved in
`board_sessions.rs`.

**Rejected.** A browser on kind with a shard of its own (the first version of this plan). New specs on the process-mode
stack: they are UI tests against the real backend too, and each one runs in three engines.

### R10. Generated boards without a new dependency

**Finding.** No crate uses `proptest` or `quickcheck`.

**Decision.** A small seeded generator in the test module of `board.rs`: boards with random limits, `after` edges, over-full
phases and pending facts. Each run delivers the pending facts in random order and asserts that every item ends or waits
for something pending. A failure prints its seed.

**Rejected.** `proptest` (a dependency for one test; shrinking is useful, not needed). Exhaustive search (too many states
past five items; small boards are enumerated in addition).

### R11. Limits in configuration

**Decision.** `[kanban]` beside `[limits]` in `daemon_config`, install-wide; overrides in `project_registry.kanban` (JSON),
as `jira` is stored. The global cap has no override (FR-012).

**Rejected.** `coordinator.toml` (written by the runtime, never read back; per coordinator). A table with a column per
value (each new rule would need a migration).

### R12. One contract for the real and the fake backend

**Finding.** The client has a fake backend: `packages/protocol/src/mock`, built into the mock export and driven in three
engines by `apps/client/e2e/*.spec.ts` (job `client-e2e`). Its types come from the Rust types through the JSON schema, and a
stale schema or a stale TypeScript file fails CI. `mockContract.test.ts` checks some of its answers through the real decoder.
So names and shapes cannot differ. Behaviour can: which refusal, which rows change, which field is absent. Nothing
compares that with the orchestrator today.

**Decision.** Contract scenarios in one JSON file, read by three tests (contracts/client-api.md, *Contract scenarios*):
the Rust types, the real orchestrator and the fake backend. Nobody writes an expectation twice. A change of the
orchestrator turns `ws_board_contract.rs` red until the scenarios change, and changed scenarios turn the fake red until it
follows. CI's selection fits: a file under `packages/protocol` selects the whole Rust workspace and all of jest
(`scripts/ci-plan.sh`), and a change in `micold-daemon` or `micold-core` selects the tests of the daemon.

The fake backend does not repeat the engine. It answers the user's requests, and everything the runtime would do comes as
pushed rows, so there is no second set of flow rules to keep right.

**Risk that is left, and what lowers it.** Splitting the tests removes the only new test of browser and orchestrator together.
Order and timing of frames, reconnects and sign-in are shared by all features and stay covered by the existing stack specs.
`coordinator-queue` and `coordinator-journey` among them must change anyway, because the board replaces the queue region.
They are moved to the new ids and not deleted, so one real path through the board (queue, refused start, reorder, cancel)
stays, at no extra run. This is the approach we recommend; dropping those two as well would save little and lose that path.

**Rejected.** Recording real frames into fixtures (recorded values differ per run, and nobody reviews them). Validating against
the JSON schema only (does not see behaviour). A consumer contract tool such as Pact (a dependency and a broker for one
repository). The orchestrator's engine compiled to WebAssembly as the fake (the UI tests would then test the engine again).

### R13. No item passes a full phase

**Decision of jaro (2026-12-21).** Items over the capacity of a phase are paused and wait for a free slot. This replaces the
*needed item* of the first version, which passed full phases.

**The lock-up to avoid** (spec review round 1, F1). B is `after` A. A returns, B is approved and fills REVIEW/SHIP; A cannot
enter, B cannot merge.

**Decision.** B enters REVIEW/SHIP only when A is DONE or holds a slot there. B gives up its slot in CI once it is green, and in
REVIEW/SHIP when A goes back. The argument is in plan.md, *The engine*; the generated boards of SC-008 check it.

**Rejected.** The entry rule without giving up the slot: green dependents fill CI, and A cannot come back through it. The
same rule at the entry of CI: finished dependents fill IMPLEMENT, and A cannot return there when `return_overflow` is 0. A
start only when the dependency is DONE: safe, but against flow rule 5 of the issue. Moving dependents back to TODO: loses
their work and approval.

### R14. Merging without an approval, and GitHub's own rules

**Decision.** A project setting, on by default, changed by the owner only (FR-049). It is a column of its own and not a key of
`[kanban]`: a default for the whole install would switch the gate off in projects nobody looked at. The runtime's own
decision is a row of kind `auto`, so an automatic merge has the same claim, hold and restart as an approved one.

**GitHub.** From knowledge of the API, **to check** in M3: a merge over REST with a token of an administrator can pass a
required review when the rule does not include administrators. So waiting for GitHub to refuse is not enough. The runtime
reads `reviewDecision` (`REVIEW_REQUIRED`) and `mergeStateStatus` (`BLOCKED`) first and sends nothing while either says
no.

**Rejected.** A role or a list of second approvers in Micold (GitHub has it, and it also holds outside Micold). GitHub's
auto-merge (it would merge a later commit, FR-042).
