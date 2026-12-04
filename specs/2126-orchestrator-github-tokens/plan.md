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
├── orchestrator/db/{tokens,projects}.rs      # new SQL modules over migrations 0002/0003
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
