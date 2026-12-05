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
  serializes only through the wire codec (the existing `SecretToken` in
  `micold-core/src/scoped_credential/mod.rs` is reused; Display and the test are added if absent), with a test that formatting a message never shows the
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
  helper request. Each hand-over also carries a lease (`LEASE_SECS = 60`) renewed by link
  keepalive; with the link down past the lease the helper answers with an error naming the token and
  "orchestrator unreachable" instead of a possibly stale value.
- **Rationale**: the spec requires either the next command uses a good token or the work fails
  naming the token. The lease is the offline bound.
  Online, revocation is immediate (`TokenRevoke`); only a link down for up to the lease can serve a
  revoked value, at most 60 s, the bound of FR-010's "same bounded delay". Recorded in Complexity Tracking.
- **Rejected**: no lease (a revoked token could be served indefinitely while offline); 300 s (a
  stale value for five minutes).

## D7. Capability announcement (FR-025)

- **Decision**: daemon to orchestrator: names in the existing `LinkAnnouncement.capabilities` set
  (`work-order/1`). Orchestrator to daemon: `LinkVerdict::Accepted` is a unit variant today
  (`announce.rs`), so it becomes `Accepted { #[serde(default)] capabilities: BTreeSet<String> }`
  carrying `migration/1`. Missing set means the older behaviour. The orchestrator persists the
  daemon's set (`daemons.capabilities`, exists). Core unit tests: the old frame
  `{"verdict":"accepted"}` parses as empty capabilities, and the new frame parses on an old
  `Accepted` reader (serde ignores unknown fields on an internally tagged unit variant; the test
  pins it). A new message is sent only to a peer that announced its capability.
- **Rationale**: additive and already stored; older sides ignore unknown entries (announce.rs: "additive-only").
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

## D13. Version compatibility on the link (FR-015, FR-025, SC-012)

Checked in the code: `Registry::claim` (`micold-core/src/orchestrator/registry.rs`) accepts only
`announcement.protocol_version == PROTOCOL_VERSION` and answers anything else `NeedsUpdate`, which
`orchestrator/link.rs` turns into `RefuseReason::VersionMismatch`. Bumping `PROTOCOL_VERSION` in M5a
would therefore refuse every daemon of the previous release, and no FR-015, FR-025 or SC-012 pair could
connect.

- **Decision**: add `MIN_COMPATIBLE_PROTOCOL_VERSION` beside `PROTOCOL_VERSION` (`protocol/version.rs`);
  `claim` accepts `MIN_COMPATIBLE_PROTOCOL_VERSION..=PROTOCOL_VERSION` and refuses only outside it.
  The minimum is raised only when a wire change breaks the older side, with a test naming why.
  New messages go only to a peer that announced the capability, so an in-range older daemon sees none.
  The range and its check land in M1 with no bump and `MIN_COMPATIBLE_PROTOCOL_VERSION = PROTOCOL_VERSION`
  (red test: `claim` with injectable bounds `(PV-1, PV)` accepts `PV-1`; with the production bounds
  `PV-1` is refused), so the M1 range is exercised without a wire change. M5a bumps `PROTOCOL_VERSION`
  and leaves the minimum at the old value, so the M5a orchestrator accepts the daemons of M1-M4 (red
  test: such an announcement links and gets no work order). An orchestrator of M1-M4 still refuses an
  M5a daemon: its upper bound is its own `PROTOCOL_VERSION`. Version-pair tests in M7 run the range both ways.
- **Known limit**: an orchestrator already shipped checks exactly and refuses a newer daemon. That is
  fixed only by upgrading the orchestrator first, as for any version bump today; the "old
  orchestrator, new daemon" pair is tested against a stand-in orchestrator that answers the old verdict
  (no capabilities), the only shape the daemon can meet from an older orchestrator that accepts it.
- **Rejected**: keeping the exact match and relying on lockstep (the spec forbids it, FR-015); no bump
  (the wire changes must be visible to `SCHEMA_HASH`).

## D14. How the session's `gh` gets the token (FR-002, SC-003)

`gh` has no credential-helper mode (`gh_shim.rs` header), so the shim, as today, runs `gh-token` per
call and sets `GH_TOKEN`/`GH_HOST` on that one `gh` child only; the shim asks the per-task socket
(D5), so the value is never in the daemon's, the session's or the shell's environment, nor in any
argument list, nor on disk.

- **Residual**: while that call runs, a process of the same OS user can read the child's
  `/proc/<pid>/environ`. This is the same exposure as the socket in D5 and today's shim; FR-002 is read
  as "visible to other users' processes". Recorded in Complexity Tracking.
- **Test**: SC-003's scan covers `/proc/*/environ` of the daemon, the session process and its shell
  (must hold no value at any sampling) besides logs and argv; only a running `gh` child may hold one.
- **Rejected**: a per-call `hosts.yml` or `gh auth login --with-token` (writes a copy to disk, SC-004).

## D15. How a remote daemon is paired

- **Decision**: a one-time link that bundles the orchestrator URL, the CA's SHA-256 and a #1729
  enrollment token, carried in a URL fragment; a `curl | sh` installer served by the orchestrator
  that verifies the binary's checksum and runs `micold-daemon pair`. The link is a rendering of #1729's enrollment token, not a new record.
- **Rationale**: one step on the remote machine, no copy-paste of three values; the CA pin closes the
  first-contact trust gap; the token is single use and short lived, so a leaked link is of little use.
- **Rejected**: a long-lived shared join secret (reusable if leaked); asking the person to copy the CA
  file by hand (error prone); a package repository (needs signing infrastructure we lack).

## D16. Where per-session limits are set and resolved

- **Decision**: per session, defaulting from the project, then the daemon, then none; resolved in the
  orchestrator and sent in the work order.
- **Rationale**: the person asked for limits per agent run; project defaults avoid retyping; one place
  resolves and validates, so the daemon only enforces.
- **Rejected**: daemon-only limits (already exist and are whole-daemon); limits per user (no use case).

## D17. How per-session limits are enforced

- **Decision**: one cgroup v2 child group per session inside the daemon's delegated cgroup, on every
  daemon kind; capability probe at start; unenforceable limits refused before dispatch.
- **Rationale**: one mechanism for host, VM, container and kube daemons; no extra runtime per session;
  kernel-enforced CPU, memory and pids; works inside a Pod whose node runs cgroup v2.
- **Rejected**: a container or Pod per session (new image, mount and credential plumbing per session,
  much slower start; may come later); `setrlimit` (per process, not per session; no CPU share);
  `systemd-run --scope` per session (absent in containers).

## D18. Storage limit and reporting

- **Decision**: measured, not enforced by the filesystem: a periodic sum over the session's
  directories, freeze on exceed, resume after re-check; usage and hits reported every 30 s and on hit.
- **Rationale**: filesystem quotas depend on XFS project quota or a loop device per worktree, which
  few hosts have; freezing keeps the session's state for the person to act.
- **Rejected**: a loop-mounted image per worktree (root, slow, fragile); deleting files (data loss).


## D19. How the relay reaches the upstream (sub-epic E)

- **Decision**: a second loopback listener on the daemon's own bounded head read (`http.rs`), with a
  relay-owned header-aware parser, request-body cap and streaming writer (new, plan D19), forwarding with
  `ureq` in `spawn_blocking` through a bounded channel, redirects off, host pinned to the credential's URL; the agent sees a localhost URL
  and a per-(task, upstream) token.
- **Rationale**: the hook receiver and the tool server already prove the loopback plus bearer pattern;
  `ureq` is in the tree and no `hyper` or `reqwest` is, so no new crate and no second TLS stack.
- **Rejected**: an HTTP proxy variable (the agent would still hold the credential in its tool
  configuration); a new crate for the relay; routing through the tool server (shared credential space).

## D20. Upstream credential model

- **Decision**: a named credential with URL, an auth kind enum (a static header or API key now, OAuth
  with refresh later) and a write-only value; metadata and project mapping in SQL, values in owner-only
  files; explicit mapping only, no matching by owner.
- **Rationale**: the GitHub token pattern (D1, D2) is proven and reviewed; the enum keeps OAuth additive.
  Confirmed (FR-038, jaro 2026-12-05).
- **Rejected**: OAuth refresh first (an orchestrator-side token service, much larger, no stated need);
  storing values in SQL (FR-003).

## D21. How upstream credentials travel and end

- **Decision**: in the work order as handed tokens under the capability `mcp-relay/1`, held per task in
  memory with the D6 lease, updated and revoked on the D5 path, swept on start.
- **Rationale**: FR-039 asks for FR-007 to FR-009 rules; reusing `task_tokens.rs` gives lease, sweep and
  isolation for free.
- **Rejected**: the daemon fetching on demand (a new inbound path and a daemon that can reach credentials
  without work); a separate holding store (a second sweep to get wrong).

## D22. How a session and a setup script get their environment

- **Decision**: one pure builder in `micold-core` yields the whole environment (basics, daemon-set,
  allowlisted); each spawn clears the environment and applies it.
- **Rationale**: today nothing clears the daemon's environment (`apply_env_hygiene` only edits), so an
  edit-list cannot be made complete; an allowlist can. One builder serves terminal, structured, setup and
  local mode (FR-046).
- **Rejected**: extending the strip list (a denylist leaks the next secret); filtering in each caller
  (drifts).

## D23. Where the allowlist lives and what it may name

- **Decision**: per project in the registry plus a daemon-wide default, union, names only in the work
  order; one reserved list built on the daemon config's `is_reserved` plus four credential names.
- **Rationale**: the spec's own assumption; the work order already carries per-project settings; the
  daemon default covers local mode and projects with no entry. Confirmed (FR-045, jaro 2026-12-05).
- **Rejected**: per session (retyped each time); a second reserved list (drifts from `is_reserved`).

## D24. The upgrade notice

- **Decision**: names of the variables no longer passed, shown once per daemon through an attention item,
  made once by an owner-only marker written after the item is raised; resent on each link connect until
  acknowledged, best-effort with respect to project allowlists.
- **Rationale**: FR-046 forbids a silent drop; names only keeps values off the screen.
- **Rejected**: a log line only (invisible); a permanent banner (noise).
