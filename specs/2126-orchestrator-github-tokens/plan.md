# Implementation Plan: Orchestrator-owned GitHub tokens, handed to daemons per project

**Branch**: `claude/project-thread-btae6m` | **Date**: 2026-12-04 | **Spec**: [spec.md](./spec.md)

**Input**: Feature specification from `specs/2126-orchestrator-github-tokens/spec.md` (issue #2126)

## Summary

The orchestrator becomes the owner of every GitHub token and of all project configuration; a daemon
becomes a worker that is handed a **work order** (repository URL, base branch, branch, issue details,
git identity, Jira and review settings, and that project's token) per task and keeps nothing between
tasks. Seven decisions carry the design (details in [research.md](./research.md)):

1. Token values live in owner-only files in the orchestrator's data directory; the SQL store holds
   metadata, the project registry and the mapping (D1, D2).
2. The orchestrator reads GitHub itself over REST with `ureq` (already a dependency), so no process
   outside a session needs `gh` (D3).
3. A work order and its token travel as new `ClientMsg` variants over the already authenticated link;
   the token is a redacting `SecretToken` newtype that has no `Debug`/`Display`/`Serialize` leak (D4).
4. On the daemon the token lives in memory only and is served to the task's git credential helper and
   `gh` shim over a per-task Unix socket; nothing is written to disk, so there is nothing to leave
   behind, and a lease bounds how long a stale token can be served (D5, D6).
5. Capabilities ride in the existing `LinkAnnouncement.capabilities` set (daemon to orchestrator) and in
   a new `capabilities` field of `LinkVerdict::Accepted` (orchestrator to daemon); a compatible
   protocol range replaces the exact version match so old and new peers still link (D7, D13).
6. Migration is one resumable `MigrationUpload` exchange per step (format 1 projects and token in M6, format 2 settings in M8) with a migration id (D8, contracts/migration.md).
7. The three plan-level items clarify left open are decided here: daemon choice (D9), mid-task restart
   (D10), migration message format (D8). None is escalated: each has a reversible default and the
   user's own decisions (Q1 to Q5) do not constrain them.

The feature ships as three sub-epics (A, B, C; ten milestones) exactly as spec.md *Milestone sizing*.

## Technical Context

**Language/Version**: Rust, stable toolchain (via `mise`); TypeScript + React Native web client.

**Primary Dependencies**: existing only: `sqlx` (Any: SQLite and PostgreSQL), `ureq` 3 (rustls), `serde`,
`schemars` (generated TypeScript types, `docs/development/api-types.md`), `tokio`. No new crate (D1,
D3: the owner-only file helper `micold_core::owner_only` and `ureq` are reused).

**Storage**: orchestrator SQL store (`crates/micold-daemon/migrations/{sqlite,postgres}/0002_*.sql`,
new numbered file; `0001` is never edited) for token metadata, registry, mapping, placements and
migration ledger; token values as owner-only files `<data_dir>/github-tokens/<token-id>` (0600, dir 0700).
Daemon: memory only for tokens; local mode keeps `projects.json`, `settings.json` and the M5d2 token file.

**Testing**: `cargo test` per crate (core unit, daemon unit, daemon `tests/orchestrator/*`
integration with a loopback fake GitHub), `packages/protocol` jest, `apps/client` jest and Playwright
(`e2e/ui`, `apps/client/e2e`), kind e2e (`crates/micold-e2e`, `scripts/e2e-kind.sh`,
`scripts/local-stack-kind-live.sh`), image smoke test (new, `scripts/` + `crates/micold-e2e`).

**Target Platform**: Linux orchestrator and daemons; web client on Chromium, Firefox, Safari.

**Project Type**: Rust workspace (`micold-core`, `micold-daemon` which also holds the orchestrator
under `src/orchestrator/`, `micold-e2e`) plus the TypeScript client (`packages/protocol`, `apps/client`).

**Performance Goals**: a token or mapping change reaches running work within one link round trip plus
the lease bound (D6); the hand-over adds one message per task.

**Constraints**: a token value never appears in a reply, log, error or argument list, and in no
environment but the one `gh` child of a call (FR-002, SC-003, D14); version-skew pairs both ways keep working (FR-015, FR-025); local mode needs no
orchestrator (Principle IV).

**Scale/Scope**: tens of tokens, hundreds of projects, tens of daemons; ten milestones in three
sub-epics (A, B, C).

## Constitution Check

*GATE: passes before research; re-checked after design.*

- [x] **I. Test-First**: every milestone starts with failing tests; each requirement has a named test
  layer in *Test strategy*. No path without a covering test (tasks unit derives the test list).
- [x] **II. Multi-Session Support**: a hand-over is scoped to one session or task id; two sessions on
  one daemon hold separate tokens and separate sockets; sessions persist and restore (D10: an
  interrupted session is restorable by the user).
- [x] **III. Worktree Integration**: the worktree is created by the daemon from the work order
  (FR-019); no manual git step for the user; every session still maps to a worktree or the project
  root "Default".
- [x] **IV. Local-First (NON-NEGOTIABLE)**: local mode without an orchestrator keeps the daemon's own
  files, token file and `gh` use unchanged (FR-023, M9 test). The new store, registry and reads exist
  only in the opt-in orchestrator. Nothing leaves the device: tokens go from the orchestrator to its
  own daemons over the authenticated link and to github.com only as the Authorization header.
- [x] **V. TypeScript + React Native client, Rust core**: the client reaches everything through new
  `RequestBody`/`ServerBody` variants whose TypeScript is generated (`scripts/api-types.sh`); the
  `SecretToken`, `TokenName`, `TaskId` newtypes and an enum for the choice reason make a
  token-less or mismatched hand-over unrepresentable in the order type.
- [x] **VI. Linux daemons, web reach**: the password field, clearing after save and no autofill are
  covered by Playwright on the three browsers; Rust code is host-agnostic.
- [x] **VII. Documentation**: user-guide pages `docs/user-guide/orchestrator-mode.md` (tokens,
  projects), `daemon-configuration.md`, `kubernetes-daemons.md`, `remote-daemons.md`, plus a
  migration note, change in the same milestone as the behaviour.
- [x] **VIII. Reusable UI components**: the tokens section and project settings page reuse the
  shared list, field, confirm dialog and select primitives under `apps/client/src`; a new secret
  input is promoted to the shared library, not feature-local (tasks unit confirms the exact set).

Post-design re-check: PASS; one tension recorded in Complexity Tracking.

## Project Structure

### Documentation (this feature)

```text
specs/2126-orchestrator-github-tokens/
├── plan.md  research.md  data-model.md  quickstart.md
└── contracts/
    ├── client-api.md       # RequestBody / ServerBody additions, error codes, permission
    ├── work-order.md       # orchestrator -> daemon messages, capability names, daemon socket
    └── migration.md        # MigrationUpload / Ack / Confirm, ids, idempotence
```

### Source code (new or changed; "new" marked)

```text
crates/micold-core/src/
├── github_tokens.rs          # kept for local mode and old daemons; M6 gates it behind capability
├── github_token_store.rs     # new: TokenName, owner-only value files, validation (SecretToken is reused from scoped_credential/mod.rs)
├── project_identity.rs       # reused: identity key of the registry
├── project_registry.rs       # new: ProjectEntry, GitIdentity, Placement, `choose_project_token` (FR-006)
├── work_order.rs             # new: WorkOrder, TaskId, capability constants
├── migration.rs              # new: MigrationUpload/Ack, merge and dedupe rules (pure)
├── orchestrator/announce.rs  # `LinkVerdict::Accepted { capabilities }` (serde default); `boot_id` on the announcement
├── orchestrator/registry.rs  # `claim`: accept MIN_COMPATIBLE_PROTOCOL_VERSION..=PROTOCOL_VERSION, not exact (D13)
├── client_api/{messages,classify}.rs   # new requests; classify marks writes
├── protocol/{messages,version}.rs      # ClientMsg/DaemonMsg additions; PROTOCOL_VERSION bump (97 upward); new MIN_COMPATIBLE_PROTOCOL_VERSION
crates/micold-daemon/src/
├── orchestrator/github_api.rs   # new: ureq REST client, base URL override, per-project token (FR-018)
├── orchestrator/tokens.rs       # new: store service, audit (FR-016), choice, deliveries
├── orchestrator/projects.rs     # new: registry service, placement, work-order builder
├── orchestrator/migrate_daemon.rs # new: import with ledger (FR-024)
├── orchestrator/{ws,directory,authz,hub}.rs  # route new requests; `may_write_settings`
├── orchestrator/link.rs         # verdict carries capabilities; range check replaces VersionMismatch on in-range peers
├── orchestrator/db/{tokens,projects}.rs      # new SQL modules over migrations 0002/0004
├── task_tokens.rs               # new: daemon in-memory holdings, lease, per-task socket, sweep
├── git_credential.rs, gh_shim.rs, credential_config.rs  # read the per-task socket, never a global token
├── project_clone.rs, repo_clone.rs, catalog.rs, settings.rs   # work-order execution; local mode keeps files
├── github_reads.rs              # local mode keeps `gh`; orchestrator mode stops calling it (M2)
├── orchestrator_link/           # announce capabilities; upload migration; apply order
packages/protocol/ (generated types + RealOrchestratorApi + mock), apps/client/ (sections, screens)
Dockerfile.orchestrator          # daemon stage installs `gh` (sessions only, M3); new `fake-github` stage (local stack only)
scripts/image-binaries.list      # new (M3): binary, image; `gh` listed from M3
deploy/helm/micold/{values.yaml,templates/deployment.yaml}  # new `orchestrator.env` value (M3)
scripts/ crates/micold-e2e/ deploy/helm/micold/ci/   # smoke test, kind e2e, fake GitHub (REST and smart-HTTP git)
docs/user-guide/ docs/development/
```

**Structure Decision**: extend the existing split: pure rules and wire types in `micold-core`
(host-agnostic, unit-tested without a GUI), services and SQL in `micold-daemon/src/orchestrator/`,
daemon-side execution beside the code it replaces, client through generated types.

## Design

### Requirement map

| Requirement | Where |
|---|---|
| FR-001, 002, 003 | `github_token_store.rs`, `orchestrator/tokens.rs`; D1, D2; contracts/client-api.md (list shape, no value) |
| FR-004 | `authz.rs` `may_write_settings`, `classify.rs` marks the new writes; D11 |
| FR-005, 006 | `project_registry.rs` `choose_token`; `projects` table `token_id`; data-model.md |
| FR-007, 008, 009, 011 | work-order.md; `task_tokens.rs`; D4, D5; `git_credential.rs`, `gh_shim.rs` |
| FR-010 | D6 lease and `TokenUpdate`/`TokenRevoke` in work-order.md |
| FR-012, 024 | migration.md; `migration.rs`, `migrate_daemon.rs`; D8 |
| FR-013, 025, 015 | capability names in work-order.md; D7, D13; `registry.rs` range check; `ws.rs` `unsupported` branch |
| FR-014 | `apps/client` i18n (en, pl) plus a core test that every key has both; SC-006 |
| FR-016 | `db/audit.rs` (existing) gets `token.*` events; no value, tested by log scan |
| FR-017 | `ClientMsg::ListHeldTokens` / `DaemonMsg::HeldTokens`; `task_tokens.rs` |
| FR-018 | `github_api.rs`; D3 |
| FR-019 | `WorkOrder` carries branch and issue; `project_clone.rs` / worktree path of the daemon |
| FR-020, 021, 022 | M3, M7, M10: smoke test, e2e, *Why existing tests missed it* below |
| FR-023, 026 | registry service, `ProjectEntry`; client project page (M8); daemon stateless (M9) |
| FR-037, 039 | `upstream_credentials.rs` (core), `orchestrator/upstreams.rs`, `WorkOrder.upstreams`; D19, D20, D21 (sub-epic E) |
| FR-038, 040, 041 | `mcp_relay.rs` (daemon), `binding::plan` relay entries; D19, D20 |
| FR-042, 043 | `UpstreamUpdate`/`UpstreamRevoke`, `mcp-relay/1`, audit `upstream.*`; D21 |
| FR-044, 046, 047 | `micold_core::session_env`, `supervisor.rs` and `setup.rs` spawns, upgrade notice; D22, D24 |
| FR-045, 048 | `session_env::is_reserved_env_name`, registry `env_allowlist`, work order, client; D23 |

### Token choice (FR-006)

`choose_project_token(project, tokens) -> ProjectTokenChoice` in `micold-core` (not `TokenChoice`,
which clashes with `scoped_credential::token_choice`), a pure function: `Mapped(id)` when
`project.token_id` is set and the token exists; else `ByOwner(id)` when exactly one token has an owner
equal (ASCII case-insensitive) to the repository owner; else `Ambiguous(ids)` (two or more: none
chosen, client shows it) or `None`. The work-order builder accepts only `Mapped` and `ByOwner`, so
`Ambiguous` and `None` cannot become a token (Principle V).

### Daemon choice among placements (plan item 1, D9)

`pick_daemon(project, request_daemon, daemons)`: an explicit `daemon` in the request wins when it is a
placement of the project; else the placement that is online and has the fewest running sessions
(from the orchestrator's session table), ties by daemon id; none online: refuse `no_daemon_online`
naming the project. Pure function in `project_registry.rs`.

### Mid-task restart (plan item 2, D10)

The orchestrator keeps each task's state (`pending`, `running`, `interrupted`). When a link drops
and returns with the daemon's announcement shows a new `boot_id` (an additive field: `LinkAnnouncement` gains
`#[serde(default)] boot_id`), every task `running` there becomes
`interrupted`. A task still in its setup phase (clone or worktree creation, idempotent) is re-sent
automatically with a fresh token. A running session is not restarted automatically (an agent
re-run repeats prompts and costs money); it is shown `interrupted` with a Restart action that sends
a fresh work order. No token is on disk in either case.

### Migration (plan item 3, D8)

Format and states in [contracts/migration.md](./contracts/migration.md): one `MigrationUpload` with a
daemon-generated `migration_id` (UUID, persisted in the daemon's `migration.pending` marker until the
final confirmation), `projects[]`, `token?`; `MigrationAck` lists imported project ids and the token
name; the daemon then sends `MigrationComplete`, and the orchestrator answers `MigrationConfirmed`;
only then the daemon deletes its files. Ledger table `migrations(migration_id, daemon_id, state)`
makes a retry finish the rest.

### Reads and the fake GitHub (FR-018, FR-021)

`github_api.rs` reads `https://api.github.com` (override `MICOLD_GITHUB_API_URL`, tests and kind
only) with `Authorization: Bearer`, mapping 401/403/404/429 to the existing `GithubRefusal` codes
and naming the token.

The kind fake (M3) is a small server, binary `micold-fake-github` in `crates/micold-e2e`, that
speaks REST (issues, pulls, checks, diffs) and git smart-HTTP (`/<owner>/<repo>.git`, backed by bare
repos it creates at start), and logs the `Authorization` header of every request. It ships as a
`fake-github` target of `Dockerfile.orchestrator` (local stack only, never a release image), loaded
into kind by `local-stack-kind.sh` when `MICOLD_LOCAL_FAKES=1`, and runs as a Pod with Service
`fake-github:8080` from `deploy/e2e/fake-github.yaml`. The orchestrator pod reaches it
through a new chart value `orchestrator.env` (rendered like `daemons.env`), set by
`ci/local-fakes.yaml` to `MICOLD_GITHUB_API_URL=http://fake-github:8080`. For the daemon,
`local-fakes.yaml` stops rewriting clones to `file://` (git's `insteadOf` now points
`https://github.com/` at `http://fake-github:8080/`), so the credential helper runs and the log shows
which token each clone and fetch used: M7 asserts each project's clone and fetch carried its own
token, which `file://` clones could never prove.

### Smoke test and list test (FR-020, US7)

`scripts/image-smoke.sh` (run by `crates/micold-e2e`) executes `docker run <image> <bin> --version`
for each entry of `scripts/image-binaries.list` (binary, image). M3 installs `gh` in the daemon image
stage and lists it in the same milestone, so its red test (remove `gh`, smoke test fails naming it)
holds from M3. A unit test in `micold-daemon`
greps `Command::new("<lit>")` over the daemon and core sources and fails on a literal absent from the
list or its documented exceptions (`ssh`, `perl`, `powershell.exe` host-only; `gh` and agent CLIs
are non-literal and listed explicitly).

### Why existing tests missed it (FR-022)

Confirmed in the code: `github_reads.rs` runs `gh` through `micold-core/src/github.rs` (`Command::new(&self.gh)`),
so a host with `gh` always passes unit and integration tests; `deploy/helm/micold/ci/local-fakes.yaml`
fakes `claude` and rewrites clone URLs to local files but fakes no `gh`; the #2120 kind e2e did not call
the issue list. M3 records this in `docs/development/kube-e2e.md` and closes it.

### Sub-epic D: remote daemons with resource limits (US9 to US11, D15 to D18)

Builds on #1729 (CA, enrollment tokens, CSR, renewal, revocation, Daemons-section token UI) and #1730
(daemon link over TLS WebSocket); M11 starts after both merge. Work orders (M5a) carry the limits.

- **Pairing (D15)**: no new entity. #1729's enrollment token gains a rendering: its create reply
  and its row in #1729's dialog show a link and command built from the orchestrator URL, the CA's
  `ca_sha256` and the token; #1729's table gains `used_by_daemon`; revoking is #1729's revoke.
  The link is
  `https://<public-url>/pair#<base64url(json)>` (fragment, never logged by proxies) and the command is
  `curl -fsSL https://<public-url>/install.sh | sh -s -- '<link>'`. `install.sh` is served by the
  orchestrator from `scripts/install-daemon.sh` (new): detects arch, downloads the daemon release asset
  of the orchestrator's `PROTOCOL_VERSION` range (D13), checks its SHA-256 from the orchestrator's
  `/releases/manifest.json`, runs `micold-daemon pair '<link>'` (new subcommand: pins the CA, enrols,
  writes cert and key), writes `micold-daemon.service` with `Delegate=cpu memory pids` (system unit as root,
  `systemd --user` unit with `loginctl enable-linger` otherwise) and starts it. The daemon image accepts `MICOLD_PAIRING_LINK` for the same `pair` step at first start.
- **Daemon choice (D9 reused)**: `pick_daemon` and its `request_daemon` argument come from M4 (T028,
  T031) and the session-from-work-order path from M5a; M12 depends on both and adds only the
  refusals below and the picker in
  `apps/client/src/features/session/` (new-session form) and the placement editor in
  `features/projects/`. Explicit choice offline: `daemon_offline {daemon}`; not a placement:
  `not_a_placement`.
- **Limits model (D16)**: `micold-core/src/session_limits.rs` (new) `SessionLimits { cpu_millis,
  memory_mib, storage_mib, pids }` all `Option`, `resolve(session, project, daemon) ->
  ResolvedLimits` pure; registry columns `projects.default_limits`, `daemons.default_limits` (JSON);
  `WorkOrder.limits: Option<ResolvedLimits>` (`serde(default)`). Validation against the daemon's own
  `DaemonResources` and the announced `session-limits/1` list happens in the orchestrator before
  dispatch.
- **Enforcement (D17)**: `micold-daemon/src/session_cgroup.rs` (new): at start, the daemon moves itself
  to `<own>/daemon` and enables `cpu memory pids` controllers on `<own>` (cgroup v2 "no internal
  processes" rule); per session it creates `<own>/s-<task_id>`, writes `cpu.max`, `memory.max`,
  `memory.swap.max=0`, `pids.max`, and spawns the agent, terminals and tool processes with
  `CLONE_INTO_CGROUP` (fallback: write the pid to `cgroup.procs` before `exec`). A probe at start
  (`probe_session_limits`) decides the announced list: it creates a test group and announces only
  the controllers actually enabled in `cgroup.subtree_control` (`cpu` may be missing under a
  `systemd --user` unit) and only if `memory.swap.max` and `cgroup.freeze` exist and are writable;
  a read-only `/sys/fs/cgroup` announces none. `storage` is announced only when the worktree root is
  walkable by the daemon and `cgroup.freeze` is writable (the pause needs it). Per runtime: Docker
  `--cgroupns=private` with a read-write cgroup (or `--privileged`); Podman `--systemd=always`; kube
  only with chart value `daemon.sessionLimits.enabled` (off by default), which sets a securityContext
  allowing a read-write cgroupfs. Same code for host, VM, container and kube daemons; the sandbox
  runtime's per-daemon limits (`sandbox/argv.rs`, `kube/manifest.rs`) remain the outer bound.
- **Storage and reporting (D18)**: a 30 s ticker sums the session's worktree and scratch directories
  (`du`-like walk, `st_blocks`), and on passing `storage_mib` freezes the group (`cgroup.freeze=1`)
  and reports `LimitHit { kind: storage }`; resume unfreezes after a re-check. `memory.events`
  (`oom_kill`) and `pids.events` (`max`) are watched via inotify for the other hits. Usage
  (`memory.current`, `pids.current`, `cpu.stat`, storage) is sent as `DaemonMsg::SessionUsage` every
  30 s and on a hit; the orchestrator stores the latest row and the hits, the client shows them on the
  session and raises an attention item for a hit.

## Milestones

Taken from spec.md *Milestone sizing*, each with its design anchor and its first failing test.

| M | Anchor | First red test |
|---|---|---|
| M1 | token store, `ListGithubTokens`/`Add`/`Replace`/`Remove`/`MapProject` (server side), web section, compatible-version range (D13, no bump) | `no_value_in_any_reply`, `viewer_is_forbidden`, `claim` with injectable bounds `(PV-1, PV)` accepts `PV-1`; with the production bounds (MIN = PV) `PV-1` gets `NeedsUpdate` |
| M2 | `github_api.rs` replaces the five reads in orchestrator mode | issue list with no `gh` on PATH |
| M3 | fake GitHub (REST and git) and its chart wiring, `gh` in the daemon image, e2e A, smoke test, list test | smoke test fails when `gh` removed |
| M4 | `projects` registry tables, identity key, mapping moves in, client mapping control (SC-001) | mapping survives restart |
| M5a | work order, capability, `PROTOCOL_VERSION` bump, session from a work order | after the bump with MIN unchanged, `PROTOCOL_VERSION - 1` is accepted and gets no work orders; worktree from an order |
| M5b | `task_tokens.rs`, credential helper, shim, lease, sweep | P2's helper never answers P1's token |
| M6 | migration step 1 (projects, token; deletes only the token file), retire per-daemon requests on capable daemons, `HeldTokens` view | retry after cut yields no duplicate |
| M7 | e2e B, version-pair tests | old daemon + new orchestrator starts a session |
| M8 | Jira and review settings in registry and order; migration step 2 (`migration/2`); project page | edit reaches next order |
| M9 | stateless daemon outside local mode (deletes `projects.json` and settings after step 2); restart behaviour D10 | no `projects.json` after migration |
| M10 | full e2e, `local-stack-kind-live.sh` issue-list probe, release-image smoke | done when green |

| M11 | `pairing.rs`, `install-daemon.sh`, `micold-daemon pair`, Daemons-section pairing UI | a used link is refused (`pairing_used`) |
| M12 | daemon picker, `session_limits.rs`, registry defaults, work-order `limits`, `session-limits/1`, refusals, limits form | `resolve` takes session over project over daemon; unenforceable limit refused before dispatch |
| M13 | `session_cgroup.rs`, storage ticker and freeze, `SessionUsage`/`LimitHit`, session view and attention item | a child of the session is in `s-<task_id>` and `memory.max` matches |
| M14 | kind plus remote daemon container e2e | done when green |
| M15 | `session_env.rs` (pure builder, reserved names), explicit environment at every session and setup spawn, `env_allowlist` in registry, work order and daemon config, client control, upgrade notice (needs #2126 M4 registry, M5a work order) | a session started with `SECRET_PROBE` in the daemon's environment does not see it; allowlisted, it does |
| M16 | `upstream_credentials.rs`, store and mapping, work-order `upstreams`, `mcp_relay.rs`, relay entries in the binding, `mcp-relay/1`, update and revoke, audit (needs M5a, M5b `task_tokens.rs` holdings and lease) | a token of session S1 presented for S2's upstream gets `403` and the fake upstream sees 0 requests |
| M17 | kind e2e with a fake upstream MCP server and a probe variable (SC-018 to SC-020) | done when green |

## Test strategy

| Requirement | Layer |
|---|---|
| FR-006 choice, FR-024 merge and dedupe, identity key, `pick_daemon`, token validation | `micold-core` unit |
| FR-001 to 005, 016, 018 | daemon integration (`tests/orchestrator/`), loopback fake GitHub, audit rows, log scan |
| FR-007 to 011, 017 | daemon unit (`task_tokens.rs`: lease, sweep, socket, isolation) plus integration two-project test (SC-002) |
| FR-012, 024, SC-010 | integration with interrupted link (kill at each step), idempotence property test |
| FR-013, 015, 025, SC-012 | version-pair integration tests, both directions, capability set varied |
| FR-014, SC-006 | core test: every new i18n key in `en` and `pl`; client jest |
| FR-004, UI | `packages/protocol` jest, `apps/client` jest; Playwright for password field, clear after save, three browsers |
| FR-020, 021, SC-008, 009 | kind e2e, image smoke test |
| SC-003 | log, argv and `/proc/*/environ` scan (D14): the daemon, the session and the shim hold no value; only a live `gh` child may |
| FR-019 | daemon integration (worktree from a work order's issue and branch) and kind e2e B |
| FR-023, SC-011 | integration (stateless daemon dir empty) and local-mode regression test |
| FR-026 | `apps/client` jest (view and edit per project) and Playwright; integration that the next order carries the edit |
| Visual and geometry gates | the tokens section and project page pass the client's geometry gates and quickstart §B visual pass |

## Complexity Tracking

| Deviation | Why | Rejected simpler option |
|---|---|---|
| Token values in files, not in the SQL store | the store may be PostgreSQL, a backup or `pg_dump` would carry secrets (FR-003); parity with M5d2 | encrypt in DB: needs a new crypto dependency and a key file anyway |
| Daemon holds token in memory plus a per-task socket | no token on disk (SC-004) and a lease for FR-010 | per-task file: leaves a copy on a crash, needs sweep as the only defence |
| `gh` gets the token as `GH_TOKEN` in its own process environment, for one call (D14) | `gh` has no credential-helper mode; the only other carriers are a config file holding the token or `gh auth login`, both leave a copy on disk (SC-004) | per-task `hosts.yml`: a readable copy until removed |
| 60 s lease (D6) | with the link down, a revoked token may be served for at most the lease; online revocation is immediate | no lease: stale value served indefinitely |
| Ten milestones in three sub-epics | Q5 (user) | none, user's decision |
| Amended by #2309 (specs/2309-state-survives-pod-loss, Constitution VII): the stateless daemon of FR-023 writes one session record file per session under `sessions/` of its volume | sessions with no conversation record, and per-session model, effort and mode, exist nowhere else | staying fully stateless loses them with the pod |

## Sub-epic E: credential relay for MCP tools and environment allowlist (US12, US13, D19 to D24)

Builds on #2126 M4 (registry), M5a (work order, capability, `PROTOCOL_VERSION` bump) and M5b
(`task_tokens.rs` holdings, lease, sweep). It is designed against their spec and contracts, not against
unmerged code. Independent of sub-epic D. The clarify answers below were confirmed by jaro on 2026-12-05: FR-038 static header or API key first,
OAuth refresh later; FR-040 HTTP and streamable-HTTP upstreams only; FR-045 per-project allowlist in the
registry plus a daemon-wide default. Each is a seam: the auth kind is an enum, the relay is one module,
the allowlist scope is a field of the work order, so a different answer changes one place.

- **No new crate (D19)**: the relay is a second loopback listener in `micold-daemon/src/mcp_relay.rs`
  (new) that reuses `http.rs` for the bounded head read (`MAX_HEAD`, `find_head_end`, `read_head`), so a
  hostile request is bounded the same way. `http.rs` is not enough as it stands, and the gaps are new
  work, each named here (round 1 F1, F2):
  - *Header-aware parsing (new, `mcp_relay.rs`)*: `http::parse_head` keeps only the request line,
    `Content-Length` and `Authorization: Bearer` (`http.rs:204`). The relay adds its own
    `parse_relay_head` over the same bounded head bytes that keeps the full header list (count and
    size bounded by `MAX_HEAD`). Request headers forwarded are an allowlist: `Content-Type`, `Accept`,
    `Mcp-Session-Id`, `MCP-Protocol-Version`, `Last-Event-ID`, `Content-Length`-derived framing only.
    Dropped always: `Authorization` (replaced by the credential's header), `Cookie`, `Host` (set from the
    credential's URL), and hop-by-hop headers (`Connection`, `Keep-Alive`, `Proxy-*`, `TE`, `Trailer`,
    `Transfer-Encoding`, `Upgrade`). Response headers pass back the same way minus hop-by-hop,
    `Content-Length` and `Transfer-Encoding`, which the daemon rewrites (below); `Mcp-Session-Id` and
    `Content-Type` pass back. Without this a stateful streamable-HTTP upstream fails every call after
    `initialize`.
  - *Request body cap (new)*: `http::read_body` takes a limit and the over-bound drain is `MAX_DRAIN`
    (8 MiB); the relay uses `read_body` with its own cap (`RELAY_MAX_BODY`, 4 MiB, a constant beside the
    relay) and answers `413` over it. A request with `Transfer-Encoding: chunked` is refused `411`
    (the relay does not decode chunked request bodies); a missing `Content-Length` on a `POST` is `411`.
  - *Streaming response writer (new, `mcp_relay.rs`)*: `http::respond` and `respond_json` only write a
    complete response with `Content-Length` and `Connection: close`, so they cannot carry an event stream.
    The relay writes the status line and filtered headers itself and then the body close-delimited
    (`Connection: close`, no `Content-Length`, no `Transfer-Encoding`; `ureq` has already decoded any
    upstream chunking, so passing the upstream framing headers would corrupt the reply). A reply whose
    upstream `Content-Length` is known keeps it.
  - *Bridge from blocking reader to async socket (new)*: the `ureq` call and its body reader run inside
    one `spawn_blocking`; it reads fixed-size chunks and sends them on a bounded `tokio::sync::mpsc`
    channel (capacity 8 chunks of 16 KiB), and the connection task writes them to the socket. A slow
    client therefore blocks the reader (back-pressure), not memory. When the client closes, the send
    fails and the blocking task drops the upstream reader and ends.
  - *Timeouts*: a connect timeout (10 s, `ureq` `timeout_connect`) and a 60 s idle limit; no overall
    timeout, so a long event-stream `GET` is not cut while events flow. `ureq` 3.4 has no per-read idle
    timeout, so the idle limit is not a `ureq` setting: the async connection task wraps each receive on the
    bounded channel in `tokio::time::timeout(60 s)`. On expiry it ends the reply (`504` if no header has
    been sent, else it closes the stream) and drops the receiver; the blocking reader's next `send` then
    fails and it drops the upstream reader and returns. A reader blocked inside a silent upstream read
    ends when that read fails or the upstream closes, so the thread is released at most one upstream
    read later (a test pins it with the stalled fake). The agent is built with `http_status_as_error(false)`
    so an upstream `4xx` or `5xx` is returned as a response and passes through unchanged (status, headers,
    body) rather than becoming a `ureq` error; only connect failure and transport errors map to `502`.
    The registry copy of `ureq` is not in this worktree: the implementer checks both option names against
    the `ureq` 3 API when writing the test.
  - *Concurrency cap*: each open stream holds one `spawn_blocking` thread, so the relay caps concurrent
    upstream streams per task (`RELAY_MAX_STREAMS`, 8, a constant) with a semaphore; the ninth gets
    `429` naming the credential. The cap releases when the stream ends.

  The upstream call uses `ureq` 3 (already a dependency, rustls; the same crate `credential_config.rs`
  and `github_reads.rs` use). Redirects are off (`max_redirects(0)`): a `3xx` is returned as an error naming the
  credential, never followed (FR-041). The upstream host is pinned to the credential's URL. `hyper` and
  `reqwest` are not in the tree and are not added. A separate listener from the tool server keeps a tool
  server token from being valid on the relay.
- **Credential model (D20)**: `micold-core/src/upstream_credentials.rs` (new): `UpstreamName` (validated
  like `TokenName`), `UpstreamAuth::Header { name, scheme }` (FR-038 confirmed: a static header or API
  key; `Bearer` is the scheme `Authorization: Bearer`; the enum is `non_exhaustive` so an OAuth kind
  with refresh by the orchestrator is a later addition), `UpstreamCredential { name, url, auth }`, the
  value a `SecretToken` (reused). Storage copies the GitHub token pattern: metadata and the project
  mapping in SQL (next numbered migration file at M16), values as owner-only files
  `<data_dir>/upstream-credentials/<id>` through `micold_core::owner_only` (FR-003 parity; D1). The URL
  must be `https` (or `http` only for loopback and the cluster-local fake in tests); a value never
  appears in a reply, log, error or argument. Client requests mirror the token ones
  (contracts/client-api.md); writes need `may_write_settings` (D11).
- **Hand-over and lifetime (D21)**: `WorkOrder.upstreams: Vec<UpstreamGrant>` (`serde(default)`; name,
  url, auth, `SecretToken` value), sent only to a daemon that announced `mcp-relay/1`, only for the
  work's project (FR-039). The daemon keeps each grant in the task's `task_tokens.rs` holding (memory
  only, same lease D6, same sweep on start and on `EndTask`). `UpstreamUpdate` and `UpstreamRevoke`
  reuse the `TokenUpdate`/`TokenRevoke` path with an `upstream_name`; a call after revoke fails naming
  the credential (FR-042). Audit rows `upstream.handed`, `upstream.used` (count, not each call),
  `upstream.revoked` name credential and project, never the value (FR-016, FR-043).
- **Relay and binding (D19, FR-040, FR-041)**: per task and per upstream the daemon mints a 256-bit
  random relay token (memory only, held beside the grant) and the URL `http://127.0.0.1:<port>/u/<name>`.
  `binding::plan` is called as today for the daemon's own server; a sibling `plan_relay` (core, pure) adds
  one `mcpServers` entry per upstream with that URL and `Authorization: Bearer <relay token>`, in the
  same per-session binding file (owner-only, removed with the session by `revoke`). On a call the relay
  looks the token up (unknown, wrong session or ended: bare `403`, nothing forwarded, SC-019), drops the
  agent's `Authorization`, adds the real header, forwards method, path suffix and body to the
  credential's URL only, and returns status, headers and body unchanged except hop-by-hop headers. An
  upstream `401` returns with the credential's name in an added `X-Micold-Credential` header and a log
  line naming it (never the value). One relay listener per daemon binds `127.0.0.1:0` (the OS picks a free
  port), so a taken port cannot clash; the port is listener state, not per grant. If the listener cannot
  bind, the daemon does not refuse the order: `plan_relay` skips the upstream entries with a new
  `SkipReason::RelayUnavailable` variant of its own (in `micold_core::mcp::binding::SkipReason`, beside
  `ServerUnavailable`, with its `Display` text and a visible session notice naming the credential),
  never silently, and the session starts without the relay entries. `upstream_unsupported` is kept only
  for the capability gap (an older daemon that never announced `mcp-relay/1`), in the client and on the
  orchestrator, never as a `WorkOrderAck` code (round 1 F3). Unreachable
  or timed-out upstream: `502` with a body naming the credential. The call in flight at replace time
  finishes with the value it started with (one `Arc` read per call). stdio upstreams are out of scope
  (FR-040 confirmed); the policy of not policing a person's own CLI settings stands.
- **Capability (FR-043)**: `mcp-relay/1` announced by the daemon; an older daemon gets no `upstreams`
  and the client shows `upstream_unsupported` (per-project upstream credentials need a newer daemon); an upgraded daemon with
  an older orchestrator has an empty `upstreams` and adds no relay entry. `session-env/1` is announced
  too (D22) so the client can say an older daemon does not apply the allowlist.
- **Explicit environment (D22)**: `micold-core/src/session_env.rs` (new, pure): `build(inherited,
  basics, daemon_set, allowlist) -> Vec<(String, String)>`. Basics per platform: Unix `PATH`, `HOME`,
  `LANG`, `LC_*`, `USER`, `LOGNAME`, `SHELL`, `TERM`, `TMPDIR`, `TZ`; Windows adds the variables a
  process cannot start without (`SystemRoot`, `ComSpec`, `PATHEXT`, `USERPROFILE`, `TEMP`, `TMP`).
  `daemon_set` is what the daemon computes for the session today (task socket, hook URL and token,
  terminal settings, gh shim and git credential wiring, the `session.env` include script's output of
  #1533, `PATH` with the shim and sandbox directories). The spawns in `supervisor.rs` (lines of
  `apply_env_hygiene` at the three session spawns), `structured.rs` and `setup.rs` (`setup_env_for`,
  `run_blocking`) call `env_clear()` then apply this list; `apply_env_hygiene` keeps its job for what the
  daemon sets, and its terminal-identity strip becomes a safety net. One function serves the terminal,
  structured and setup paths so they cannot drift; a unit test per spawn site asserts the probe is
  absent. Local mode uses the same builder from the daemon's own configuration (FR-046).
- **Allowlist scope and reserved names (D23)**: per-project (confirmed): `projects.env_allowlist` (JSON
  names) in the registry, edited on the project page, sent as `WorkOrder.env_allowlist: Vec<String>`
  (`serde(default)`, names only); plus a daemon-wide default `session.env_allowlist` in the daemon
  configuration. The effective list is the union. `micold_core::session_env::is_reserved_env_name` is the
  one list: it calls `daemon_config::validate::is_reserved`, which is private today in the private
  `mod validate;` (`daemon_config/mod.rs:22`, `validate.rs:449`); the change is `pub(crate)` on the
  function plus a re-export from `daemon_config`, not a copy. `RESERVED_NAMES` already holds `GH_TOKEN`
  and `GITHUB_TOKEN` (plus `GIT_CONFIG_*`, `MICOLD_*`), so only `GIT_ASKPASS` and `GIT_TERMINAL_PROMPT`
  are added by `is_reserved_env_name`. The orchestrator refuses on save (`env_reserved
  {name}`), the daemon refuses again when applying a work order (`WorkOrderAck {code: env_reserved}`);
  names are trimmed and validated against `[A-Za-z_][A-Za-z0-9_]*` the same on every browser (the check
  is in core and the client calls the generated type, not its own regex). A name absent from the
  daemon's environment is left unset (FR-047); the session view lists names received (`SessionSummary`
  gains `env_received: Vec<String>`, `serde(default)`).
- **Upgrade notice (D24)**: the first start of a daemon with the new rule computes the names it
  inherited that the builder no longer passes (names only), writes a marker `<data_dir>/env-notice`
  (owner-only) and raises one attention item (`attention.rs`) with how to allowlist them; the marker
  makes it once. In orchestrator mode the daemon sends the names in `DaemonMsg::EnvNotice` and the
  orchestrator shows the same item to the owner once per daemon. No marker is written before the
  notice is raised, so a crash repeats it rather than loses it. If the link is down at that first
  start, the daemon keeps the pending names in the marker's sibling `env-notice.pending` (names only)
  and resends `EnvNotice` on every link connect until the orchestrator acknowledges with
  `EnvNoticeAck` (a new `ClientMsg`, round 1 F8); the orchestrator dedupes per daemon. The names are
  best-effort with respect to project allowlists: they are the daemon's inherited names minus the
  daemon-wide default, because a project's allowlist is only known per work order, so a name a project
  already allowlists may still be listed.

Test strategy additions (rows by requirement and layer below; the Rust layers first):
`session_env` unit (basics, allowlist, reserved list parity with
`is_reserved`, absent name unset); daemon unit per spawn site; `mcp_relay` unit and integration (header
added, other host and redirect refused, `403` cases, replace and revoke, in-flight call, stream passes);
integration with a loopback fake upstream; log, argv, environ and transcript scan helper of SC-003
extended to upstream values (SC-018); kind e2e (M17). Relay-specific tests (round 1 F1, F2), in
`mcp_relay` unit and integration with the loopback fake upstream: (a) `initialize`, then a second call
carrying the `Mcp-Session-Id` the upstream returned, both ways (the fake is stateful and rejects a call
without it); (b) the allowlist forwards `Content-Type`, `Accept`, `MCP-Protocol-Version`,
`Last-Event-ID` and drops `Authorization`, `Cookie`, `Host`, hop-by-hop headers (the fake echoes what it
saw); (c) an event stream longer than the idle timeout, with events flowing, is not cut, and a silent
upstream ends at the idle timeout; (d) a chunked upstream reply reaches the client with valid framing
(no `Transfer-Encoding` passed); (e) a body over `RELAY_MAX_BODY` gets `413`, a chunked request `411`;
(f) the ninth concurrent stream of a task gets `429` and a slot frees when a stream ends; (g) a client
that closes mid-stream ends the blocking task (no leaked thread, fake sees the upstream closed); (h)
a slow client does not grow memory beyond the channel (bounded-channel unit).

| Requirement (sub-epic E) | Layer |
|---|---|
| FR-037, 038 (credential list, add form, replace, remove; value never shown) | `packages/protocol` jest (generated request types); `apps/client` jest `tests/settings/upstreamCredentials.test.tsx` (new, beside `orchestratorTokens.test.tsx`): list, form, value cleared after save, remove confirm |
| FR-037 secret value field | Playwright `apps/client/e2e/settings-upstreams.spec.ts` (new, beside `settings-tokens.spec.ts`) on chromium, firefox, webkit: password type, cleared after save, `autocomplete="off"`/no autofill; reuses `SecretInput.tsx` |
| FR-039 (map a credential to a project) | `apps/client` jest `tests/settings/orchestratorProjects.test.tsx` (extended): mapping control; integration that the next order carries only that project's upstreams |
| FR-044, 045 (allowlist control, daemon-wide default, reserved-name refusal) | `micold-core` unit (`session_env`, parity with `is_reserved`); `apps/client` jest (allowlist control: add, trim, invalid name, `env_reserved` message); the client uses the generated validator, not its own regex |
| FR-047 (received-names view) | `apps/client` jest for the session view listing `env_received` names, never values; daemon unit that `env_received` holds names only |
| FR-046 (upgrade notice) | daemon unit (marker, once, resend until ack, crash repeats); `apps/client` jest for the attention item |
| FR-043 (capability) | version-pair integration (old daemon, old orchestrator, both directions); client jest for the `upstream_unsupported` notice |
| FR-048 (i18n) | `apps/client/tests/i18n/catalog.test.ts` extended (every new key in `en` and `pl`, plus the pseudo-locale test); core test that error-code texts exist in both |
| Visual and geometry gates | the upstream credentials section, the allowlist control, the received-names view and the upgrade-notice item pass the client's geometry gates (`apps/client/playwright.config.ts`, `docs/development/client.md`) and quickstart §E visual pass |

## Constitution Check (sub-epic E re-check)

Re-run over all eight principles for the E design (round 1 F5). PASS.

- [x] **I. Test-First**: M15 to M17 start with failing tests; every requirement has a layer in the
  sub-epic E test rows above, including the relay header, streaming, size, timeout and cap tests.
- [x] **II. Multi-Session Support**: the relay token is per (task, upstream); two sessions of one project
  on one daemon get separate tokens and cannot use each other's (SC-019); the relay cap is per task.
- [x] **III. Worktree Integration**: unchanged; the setup script gets the same explicit environment as the
  session, so a worktree created from a work order has no daemon-only variables.
- [x] **IV. Local-First (NON-NEGOTIABLE)**: local mode keeps working with no orchestrator and no relay
  (the relay needs an orchestrator, spec Out of Scope); the explicit environment applies in local mode too
  from the daemon's own configuration (FR-046), and the daemon-wide default list needs no network. Upstream
  credentials leave the orchestrator only to its own authenticated daemons and to the credential's own URL.
- [x] **V. TypeScript + React Native client, Rust core**: new request and reply types are generated
  (`scripts/api-types.sh`); `UpstreamName`, `SecretToken` and `AuthKind` are core types; env-name
  validation is in core and the client calls it, not its own regex.
- [x] **VI. Linux daemons, web reach**: the value field and the allowlist control run on chromium,
  firefox and webkit (Playwright rows above); the relay is plain loopback HTTP on a Linux daemon.
- [x] **VII. Documentation**: `docs/user-guide/orchestrator-mode.md` (upstream credentials: add, map to a
  project, how a session reaches an upstream, what the agent holds; per-project allowlist) and
  `docs/user-guide/daemon-configuration.md` (`session.env_allowlist`, the basics list, the reserved names,
  the upgrade notice) both exist and are changed in M15 and M16 with the behaviour; a migration note under
  `contracts/migration.md` ("Sub-epic E: sessions no longer inherit the daemon's environment; the
  one-time notice lists the names; add the ones you need to the allowlist") is written in M15, and
  `CHANGELOG.md` is left to release-please.
- [x] **VIII. Reusable UI components**: the upstream credentials section reuses the shared list,
  field and confirm-dialog primitives of `apps/client/src/features/settings/OrchestratorGithubTokens.tsx`, and `apps/client/src/components/SecretInput.tsx`
  (exists) for the value; the allowlist control reuses the shared list and field primitives (a name list
  editor; if none exists it is promoted to `apps/client/src/components`, not feature-local); the
  received-names view and the notice reuse the existing attention-item primitive. Tasks unit confirms
  the exact set.

## Complexity Tracking (sub-epic E)

| Deviation | Why | Rejected simpler option |
|---|---|---|
| Second loopback listener for the relay | a tool-server token must never open an upstream, and the relay streams | one listener with path routing: shares a credential namespace |
| `ureq` in `spawn_blocking` for streaming | no new dependency; `ureq` already handles rustls and proxies | add `hyper`/`reqwest`: new crate, TLS stack duplicate |
| Per-(task, upstream) relay token | a stolen token reaches one upstream of one session only (SC-019) | one token per session: reaches every mapped upstream |
| Relay-owned request parser, streaming writer, channel bridge | `http::parse_head` drops the headers MCP needs and `respond` cannot stream | extend `parse_head` for everyone: widens the hook receiver's surface |
| Upstream values in files, not SQL | FR-003 parity: a dump must not carry secrets | encrypt in DB: needs a crypto dependency and a key file |

