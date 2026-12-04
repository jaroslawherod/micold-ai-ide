# Research: Orchestrator-owned GitHub tokens

Every decision names what was rejected. Code references were checked against the tree at plan time.

## D1. Where token values are stored

- **Decision**: one owner-only file per token, `<data_dir>/github-tokens/<token-id>` (dir 0700, file
  0600, written with `micold_core::owner_only::write`), metadata in the SQL store.
- **Rationale**: FR-003 asks that only the orchestrator's user can read values. The SQL store may be
  PostgreSQL, whose dumps and replicas have their own readers. The helper already exists and M5d2 used the
  same mode.
- **Rejected**: value column in the SQL store (leaks through dumps, no file-mode rule); encrypting the
  column (a new crypto crate to vet under the Dependencies rule and a key file that has the same
  problem); an external vault (Out of scope).

## D2. Token identity

- **Decision**: a token has a stable `token-id` (UUID) and a unique, user-chosen `name`; mapping and
  deliveries refer to the id, the UI to the name. Rename is not offered (replace the value keeps
  id and name).
- **Rationale**: the migration may rename on a collision (`<name>-<daemon>`, FR-024); an id keeps
  mappings stable.
- **Rejected**: name as key (collision renames break mappings).

## D3. How the orchestrator reads GitHub

- **Decision**: REST over `ureq` (workspace dependency, rustls, already used by the Jira read in
  `jira_reads.rs`), module `orchestrator/github_api.rs`, base URL overridable by
  `MICOLD_GITHUB_API_URL` for tests. Results map to the existing `GithubRefusal` codes and the
  existing `IssueRow`, `WorktreeReview`, `ChangeFileDiff` wire rows.
- **Rationale**: the orchestrator image is distroless (`Dockerfile.orchestrator`) and cannot run `gh`
  or `git`; the daemon must not run `gh` (FR-011, FR-018). A loopback HTTP fake makes the real call
  path testable, which the `gh` fakes never were.
- **Rejected**: ship `gh` in the orchestrator image (a second binary, a login per token, an
  environment variable carrying the token, FR-002); GraphQL only (REST covers issues, pulls, checks,
  files); a new HTTP client crate.

## D4. How a token travels

- **Decision**: new `ClientMsg::WorkOrder`, `TokenUpdate`, `TokenRevoke`, `ListHeldTokens` and
  `DaemonMsg::WorkOrderAck`, `HeldTokens`, `MigrationUpload` over the existing authenticated link.
  The token field is `SecretToken`, a newtype whose `Debug` and `Display` print `<redacted>` and which
  serializes only through the wire codec, with a test that formatting a message never shows the
  value.
- **Rationale**: the link is mutually authenticated (`cert_serials`, `enrollments`); no new channel
  or credential. A bump of `PROTOCOL_VERSION` is required (`SCHEMA_HASH`).
- **Rejected**: the daemon fetching tokens over HTTP (a second authenticated surface); passing the
  token in environment or arguments (FR-002).

## D5. Where the daemon keeps a task's token

- **Decision**: memory only, in `task_tokens.rs`, keyed by `TaskId`. The git credential helper and the
  `gh` shim reach it over a Unix socket `<runtime_dir>/tasks/<task-id>/sock` (dir 0700, socket 0600),
  the path given to the task in `MICOLD_TASK_SOCK` (not secret). The directory is removed at task end
  and on daemon start (sweep, FR-009).
- **Rationale**: SC-004 (0 readable copies) and the crash edge case need no file at all. Separate
  sockets per task make "never another project's token" a property of the lookup, tested at SC-002.
- **Known limit**: processes of the same OS user on an unsandboxed host can open any socket. The
  sandboxed daemon (`micold-core/src/sandbox`) gives a session only its own task directory; the user
  guide states this. This is the same limit M5d2's 0600 file had.
- **Rejected**: a per-task token file (copy survives a crash until sweep); env var (FR-002).

## D6. Rotation and lease (FR-010)

- **Decision**: on replace or removal the orchestrator sends `TokenUpdate` or `TokenRevoke` to every
  daemon that holds a hand-over of that token; the daemon applies it before answering the next
  helper request. Each hand-over also carries a lease (`LEASE_SECS = 300`) renewed by link
  keepalive; with the link down past the lease the helper answers with an error naming the token and
  "orchestrator unreachable" instead of a possibly stale value.
- **Rationale**: the spec requires either the next command uses a good token or the work fails
  naming the token. The lease is the offline bound.
- **Rejected**: no lease (a revoked token could be served indefinitely while offline).

## D7. Capability announcement (FR-025)

- **Decision**: names in the existing `LinkAnnouncement.capabilities` set: `work-order/1` (daemon),
  `migration/1` (orchestrator, sent in the verdict preamble). Missing name means the older behaviour.
  The orchestrator persists the set per daemon (`daemons.capabilities`, exists).
- **Rationale**: the set is opaque, additive and already stored; older sides ignore unknown entries
  (announce.rs: "additive-only").
- **Rejected**: a protocol version check alone (lockstep is not assumed, FR-015); a new hello field.

## D8. Migration format

- **Decision**: contracts/migration.md. One upload per daemon carrying `migration_id`; three
  acknowledgements; a ledger in the registry's SQL store; two projects are the same by
  `ProjectIdentity`; token name collisions per FR-024.
- **Rejected**: one message per project (partial states multiply); the orchestrator reading the
  daemon's files (the orchestrator never reads a daemon's filesystem, `project_identity.rs`).

## D9. Which daemon runs a task when a project has several placements

- **Decision**: explicit request daemon wins; else online placement with the fewest running
  sessions; ties by id; none online refuses `no_daemon_online`.
- **Rationale**: predictable, testable, needs no new setting; users can still choose.
- **Rejected**: round robin (needs state); a user-set priority (extra setting nobody asked for).

## D10. Restart in the middle of a task

- **Decision**: see plan.md *Mid-task restart*: idempotent setup phase re-sent automatically; a
  running session becomes `interrupted` with a user Restart action.
- **Rejected**: automatic re-run of agents (repeats prompts, cost); silent drop (violates the spec's
  "tells the user which task needs a restart").

## D11. The "settings-write permission"

- **Decision**: the orchestrator's existing roles (`micold-core/src/orchestrator/auth.rs` `Role`:
  Owner, Operator, Viewer) define it: `may_write_settings(role)` is true for Owner only, in
  `authz.rs` beside `may_drive`. Viewers and Operators read names, mappings and project settings.
- **Rationale**: tokens give repository access; least privilege. One function, so widening to
  Operators later changes one place and its tests.
- **Rejected**: Operator may write (broader reach for an action with credentials).

## D12. Why existing tests missed the missing `gh`

Recorded in plan.md; verified: `github_reads.rs` uses the host's `gh` through `micold-core/src/github.rs`;
`ci/local-fakes.yaml` fakes `claude` and clones but not GitHub's API; #2120 did not call the issue list.
