# Feature Specification: Sessions started in worktrees get a git identity and the autopilot toolchain

**Feature Branch**: `claude/project-thread-sdbhwh`

**Created**: 2026-12-07

**Status**: Draft

**Input**: Issue #2247, "Sessions started in worktrees have no gh credentials, git identity, or autopilot tools". Sessions made with `create_worktree` and `create_session` on the project orchestrator host cannot work: `gh` is not authenticated, the daemon is not signed in to GitHub (`create_worktree` with `github_issue` fails "Couldn't read issues: you're not signed in to GitHub"), `git user.name` and `user.email` are unset (commit fails "Author identity unknown"), and `mise`, `cargo`, `python3`, `jq` and `uptime` are missing, so the `/speckit-autopilot` preflight stops and `scripts/tests/supervisor*.test.sh` fail. Expected: `gh` authenticated in sessions and for the daemon's issue reads; a git identity in session worktrees; the toolchain the autopilot preflight checks for present in the session environment, or one clear actionable message.

Scope decision (jaro, recommended option): this feature covers the git identity and the toolchain. The GitHub token part is owned by epic #2126 and is a dependency here (see *Out of Scope* and User Story 4).

## Clarifications

### Session 2026-12-07

- Q: Where does the "no git identity" message appear, given FR-003 says "report once" and US1 scenario 2 says "logs and returns"? -> A: Both: one daemon log line and the same line in the session-start response, once per start; the exact surface is a plan decision. _(agent-resolved: specs/2247-session-environment/spec.md#FR-003, User Story 1)_
- Q: Is `cargo` in the image or via `mise`? -> A: Left to planning, as FR-005 states; the plan records the reason. _(agent-resolved: specs/2247-session-environment/spec.md#FR-005)_
- Q: Does the preflight's identity check apply to host (non-daemon) sessions? -> A: Yes; FR-009 changes the script itself, so it applies wherever it runs. _(agent-resolved: specs/2247-session-environment/spec.md#FR-009)_
- Q: Is FR-009 covered by a milestone? -> A: Yes, M3 (it was missing from the outline; added). _(agent-resolved: specs/2247-session-environment/spec.md#Milestones)_

## Background

A project in the registry carries a `git_identity`. It reaches the daemon in the work order (`crates/micold-core/src/work_order.rs`), but nothing applies it to a session or its worktree: no `GIT_AUTHOR_*`, `GIT_COMMITTER_*` or `user.name` is set outside tests. A session whose process runs `git commit` therefore fails with "Author identity unknown" unless the host happens to have a global identity.

The daemon image (`Dockerfile.orchestrator`, `daemon` stage) installs only `git`, `ca-certificates` and `gh` plus Claude Code. `packaging/basic/Containerfile` has `gh`, `jq`, `python3` and `mise`; `packaging/sandbox/Containerfile` has no `gh`. `scripts/autopilot/preflight.sh` requires `git gh mise cargo python3` and a git identity, and `scripts/autopilot/supervisor.sh` calls `uptime`. In a daemon-image session the preflight therefore reports several unrelated problems and the autopilot cannot start.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A session can commit (Priority: P1)

A user starts a session in a project's worktree, from the app, from the MCP `create_session` tool, or because a work order started it (or resumes one after a daemon restart). The session's `git commit` works and the commit is authored and committed by the project's configured git identity.

**Why this priority**: Without it no session can save work; every other fix is moot.

**Independent Test**: In a stack with a project that has a git identity, create a worktree and a scripted session, run `git commit` in it, and read the commit's author and committer. Delivers the ability to commit.

**Acceptance Scenarios**:

1. **Given** a project with git identity "Ada <ada@example.org>", **When** a session is started in a new worktree by any route (app, MCP, work order, resume) and runs `git commit`, **Then** the commit's author and committer are both Ada.
2. **Given** a project with no git identity, **When** a session starts, **Then** no identity is invented: the session's `git commit` fails with git's own message, and the daemon logs and returns one line naming the project and how to set the identity (FR-003).
3. **Given** the host or image has its own global identity, **When** the project has an identity, **Then** the project's identity wins for the session; **When** the project has none, **Then** the global one is left alone. **Given** the worktree's repository has its own `user.name`/`user.email`, **When** the project has an identity, **Then** the project's identity still wins in the session (all four of author and committer name and email come from the project, never a mix), and the repository's config file is unchanged.
4. **Given** two sessions of two projects with different identities running at once on one daemon, **When** each commits, **Then** each commit carries its own project's identity.

---

### User Story 2 - The autopilot toolchain is in the session image (Priority: P1)

A session in the daemon image can run the autopilot's own scripts: the tools the preflight and `scripts/autopilot/*.sh` call are on `PATH`.

**Why this priority**: The preflight stops the whole run when one tool is missing, so a session with `git` alone is useless for the product's main flow.

**Independent Test**: `scripts/image-smoke.sh` on the daemon image runs `--version` (or the tool's equivalent) for every tool the preflight and supervisor scripts use, and fails naming the first one that is absent.

**Acceptance Scenarios**:

1. **Given** the daemon image, **When** the smoke test runs, **Then** `jq`, `python3`, `mise`, `uptime` (procps) and `gh` all run, and a missing one fails the test naming it.
2. **Given** a session in the daemon image, **When** it runs `scripts/autopilot/preflight.sh`, **Then** no problem is about a missing tool except those FR-007 allows.
3. **Given** a session started with a project identity in its environment and no `user.email` configured, **When** `preflight.sh` runs, **Then** it reports no identity problem (FR-009).
4. **Given** a tool is added to the preflight list, **When** it is not in the image list, **Then** a test fails (the two lists cannot drift).

---

### User Story 3 - A missing tool is one clear message (Priority: P2)

When a tool is still missing (an image that is not the daemon image, a host session), the preflight says so once, in one actionable message, instead of a cascade.

**Why this priority**: The image cannot cover every host (a user's own machine); a clear message turns a mystery stop into a one-step fix.

**Independent Test**: Run `preflight.sh` with a `PATH` that lacks several tools; the output has one `PREFLIGHT-FAILED` block with one line per missing tool and an install hint for each.

**Acceptance Scenarios**:

1. **Given** `jq` and `uptime` are missing, **When** the preflight runs, **Then** it prints each missing tool once with how to get it (the package name), and exits non-zero.
2. **Given** `mise` is missing but `cargo` is present, **When** the preflight runs, **Then** it says what `mise` is needed for (running the repository's `mise run` tasks) and does not also report the problem that follows from it, the untrusted or uninstalled `mise.toml` check, nor a missing `cargo` that `mise` would install.
3. **Given** nothing is missing, **When** the preflight runs, **Then** it prints `PREFLIGHT-OK`.

---

### User Story 4 - gh is signed in for sessions and issue reads (Priority: P3, deferred)

A session's `gh` is authenticated with its project's token, and `create_worktree` with `github_issue` reads the issue with the project's token instead of failing "you're not signed in to GitHub".

**Why this priority**: It is the third part of #2247, but epic #2126 (`specs/2126-orchestrator-github-tokens`: per-task tokens M8 to M14 and the stateless daemon, M9) already owns it. A project with no mapped token gets no `gh` credentials by design. This story is kept so it can be pulled in if the scope is widened; it is not implemented here.

**Independent Test**: In the kind stack with a project mapped to a token, a session's `gh auth status` succeeds and `create_worktree` with `github_issue` returns the issue's title.

**Acceptance Scenarios**:

1. **Given** a project mapped to a token, **When** a session starts, **Then** its `gh auth status` succeeds with that token and no other.
2. **Given** a project with no mapped token, **When** a session starts, **Then** `gh` is unauthenticated and the issue read fails with a message naming the project and saying to map a token.

---

### Edge Cases

- Identity with an empty name or email: treated as no identity (FR-003); never half applied.
- Identity containing quotes, newlines or a leading `-`: passed as environment values, never through a shell string, so it cannot inject a command or option.
- Worktree already has its own repository-level `user.name`/`user.email`: the project identity wins in the session (environment values override config), as a whole, never half applied; the repository's config is not written or changed (FR-002). Reason: one testable rule, and a registry identity is the project's explicit choice for sessions; a per-field fill-in would give mixed authors.
- A session resumed after a daemon restart: the identity is applied again from the registry, not lost with the old process.
- Concurrent sessions of different projects on one daemon (Principle II): identity is per session, not per daemon or per user HOME.
- Remote hosts: a session on an SSH host gets the same identity through the environment it is started with. Sandboxed sessions are out of scope here (see *Out of Scope*): the sandbox's `io.micold.git-identity=none` label (#1002) concerns credentials, not the commit author, and is untouched.
- Image on a non-amd64 architecture: the added tools install for it or the image build fails, never a silent gap (FR-006).
- Browser differences (Principle VI): none; this feature has no web client surface, and the registry's identity field is edited by the existing project settings of #2126.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Every session the daemon starts for a project (from the app, the MCP `create_session` tool, a work order, or a resume) MUST run with that project's git identity as author and committer, so a `git commit` in the session's worktree succeeds and records it.
- **FR-002**: The identity MUST be applied per session, without writing any git configuration (global, repository or worktree). When the project has an identity it always wins in the session over any configured `user.name`/`user.email`, as a whole: name and email for both author and committer. When the project has none, git's own configuration is left to apply.
- **FR-003**: A project with no usable identity (unset, or empty name or email) MUST get no invented one; starting the session MUST still succeed, and the session start MUST report once, by name, that the project has no git identity and where to set it.
- **FR-004**: Identity values MUST reach git as data (the four `GIT_AUTHOR_NAME`, `GIT_AUTHOR_EMAIL`, `GIT_COMMITTER_NAME`, `GIT_COMMITTER_EMAIL` environment values), never interpolated into a shell command.
- **FR-009**: `scripts/autopilot/preflight.sh` MUST decide whether a git identity exists the way git does, so an identity supplied through the environment counts: it uses `git var GIT_AUTHOR_IDENT` (or accepts `GIT_AUTHOR_EMAIL` with `GIT_COMMITTER_EMAIL`) instead of `git config user.email`, which ignores them. Because `git var` also succeeds on an auto-detected `user@host` identity, the preflight MUST still report the identity problem for a session with no project identity and no configured or environment-supplied one: it sets `user.useConfigOnly=true` for the probe (or checks the environment variables and `user.name`/`user.email` explicitly). A session with a project identity and no configured one MUST get no identity problem from the preflight.
- **FR-005**: The daemon image MUST contain every tool that `scripts/autopilot/preflight.sh` and `scripts/autopilot/*.sh` call by name and that a session can reasonably have: `git`, `gh`, `jq`, `python3`, `uptime` and `mise`. `cargo` MUST be available through `mise` (a Rust toolchain the first `mise run` installs) or in the image; which is decided in planning, with the reason recorded.
- **FR-006**: The list of tools the image must carry MUST be the existing `scripts/image-binaries.list`, extended, not a second file. Its rows today are "executables the daemon starts by name"; its header is reworded to "executables the daemon or a session starts by name", and a row gets an optional third field `session` for tools the preflight and `scripts/autopilot/*.sh` need (`jq`, `python3`, `mise`, `uptime`, `cargo` as decided under FR-005). The preflight selects its required tools from the rows tagged `session` (plus `git` and `gh`, already listed), the image smoke test (`scripts/image-smoke.sh`) runs every `daemon` row, and `crates/micold-daemon/tests/image_binaries.rs` plus a new shell drift test fail when the preflight names a tool the list lacks. Existing readers must keep working with the extra field.
- **FR-007**: When a tool is missing, the preflight MUST print one line per missing tool (not today's single joined "missing tools: a b c" line) naming the tool, what needs it and how to get it, in a single `PREFLIGHT-FAILED` block, and MUST NOT report problems that only follow from the missing tool.
- **FR-008**: The `gh` token and issue-read behaviour is NOT changed by this feature; see *Out of Scope* and User Story 4.

### Key Entities

- **Git identity**: a name and an email stored on the project in the registry; applied to sessions of that project.
- **Session environment**: the environment variables and `PATH` a session's process is started with.
- **Tool list**: the file naming each tool the image carries and the preflight requires.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In the kind end-to-end stack, a session started by each of four routes (app, MCP `create_session`, work order, and resume after a daemon restart) commits and the commit's author and committer equal the project's identity in 100% of runs.
- **SC-002**: The image smoke test of the daemon image passes with every listed tool and fails, naming the tool, when one is removed.
- **SC-003**: The preflight in the daemon image reports no missing-tool problem; with three tools removed it reports exactly those three missing-tool lines, once each, with an install hint (other, unrelated problems, such as `gh auth status`, may remain).
- **SC-004**: No change to the global git configuration of the daemon's HOME is observable after any number of sessions.

### End-to-end acceptance (every milestone ships one)

| Requirement | Acceptance that would have caught #2247 |
|---|---|
| FR-001..FR-004 | `scripts/local-stack-session-probe.sh` (kind): per route (app, MCP, work order, and resume: the probe restarts `daemon-0`, as for BUG-2216), a scripted session commits, including in a worktree whose repository config has a different identity; the probe reads `git log --format=%an,%ae,%cn,%ce` and compares to the project's identity; a no-identity project fails with the named message |
| FR-005, FR-006 | `scripts/image-smoke.sh` on the `daemon` target runs every tool of the shared list; a drift test compares the list to the preflight |
| FR-007, FR-009 | A shell test under `scripts/tests/` runs `preflight.sh` with a restricted `PATH` and asserts the output, and runs it with only `GIT_AUTHOR_EMAIL`/`GIT_COMMITTER_EMAIL` set to assert no identity problem (FR-009) |

## Out of Scope

- Per-project GitHub tokens, the `gh` shim, `gh` authentication in sessions, and moving GitHub issue reads to the orchestrator: epic #2126 (`specs/2126-orchestrator-github-tokens`). This feature depends on it for the token half of #2247 and ships none of it. Until it lands a project with no mapped token has no `gh` credentials, by design.
- The stateless daemon and retiring `projects.json` (#2126 M9).
- Editing the identity in the web client (existing project settings, #2126 M4).
- Sandboxed sessions' author identity and the `io.micold.git-identity` label semantics (#1002); changing `packaging/sandbox/Containerfile` unless planning finds sessions run there for this flow.

## Assumptions

- The project's git identity is already stored in the registry and reaches the work order; only its application to sessions is missing.
- Sessions on the orchestrator host run in the daemon image; its `daemon` stage is the one to extend.
- A Rust toolchain installed lazily by `mise` is acceptable for `cargo` (the basic image does this); the first `mise run` needs network access.
- Dependency: #2126 for the token part.

## Milestones (outline)

Planning refines these; each milestone ships its end-to-end test.

- **M1**: the daemon applies the project's git identity to every session (US1; FR-001 to FR-004), with the probe extension.
- **M2**: the daemon image carries the toolchain, one shared tool list, and the smoke and drift tests (US2; FR-005, FR-006).
- **M3**: the preflight's single actionable missing-tool message, its environment-aware identity check, and their shell test (US3, US2 scenario 3; FR-007, FR-009).
