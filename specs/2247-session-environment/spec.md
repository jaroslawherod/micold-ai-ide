# Feature Specification: Sessions in the daemon image get the autopilot toolchain

**Feature Branch**: `claude/project-thread-sdbhwh`

**Created**: 2026-12-07

**Status**: Closed 2026-12-07 — shipped in PRs #2252 (design, merged b9095932), #2254 (M1, merged d8361354, kind e2e green) and #2257 (M2, merged 8c1e8411, kind e2e green)

**Input**: Issue #2247, "Sessions started in worktrees have no gh credentials, git identity, or autopilot tools". Sessions made with `create_worktree` and `create_session` on the project orchestrator host cannot work: `gh` is not authenticated, the daemon is not signed in to GitHub (`create_worktree` with `github_issue` fails "Couldn't read issues: you're not signed in to GitHub"), `git user.name` and `user.email` are unset (commit fails "Author identity unknown"), and `mise`, `cargo`, `python3`, `jq` and `uptime` are missing, so the `/speckit-autopilot` preflight stops and `scripts/tests/supervisor*.test.sh` fail. Expected: `gh` authenticated in sessions and for the daemon's issue reads; a git identity in session worktrees; the toolchain the autopilot preflight checks for present in the session environment, or one clear actionable message.

Scope decisions: D1 (jaro): the GitHub token part is owned by epic #2126 (see *Out of Scope* and User Story 4). D3 (jaro, 2026-12-07): the git identity part moved to issue #2248, which another thread owns, including `preflight.sh`'s identity check. This feature covers only the session image toolchain and the preflight's missing-tool message. Moved items keep their numbers (US1, FR-001..FR-004, FR-009, SC-001, SC-004) and are marked *moved to #2248*.

## Clarifications

### Session 2026-12-07

- _(moved to #2248, D3)_ Q: Where does the "no git identity" message appear, given FR-003 says "report once" and US1 scenario 2 says "logs and returns"? -> A: Both: one daemon log line and the same line in the session-start response, once per start; the exact surface is a plan decision. _(agent-resolved: specs/2247-session-environment/spec.md#FR-003, User Story 1)_
- Q: Is `cargo` in the image or via `mise`? -> A: Left to planning, as FR-005 states; the plan records the reason. _(agent-resolved: specs/2247-session-environment/spec.md#FR-005)_
- _(moved to #2248, D3)_ Q: Does the preflight's identity check apply to host (non-daemon) sessions? -> A: Yes; FR-009 changes the script itself, so it applies wherever it runs. _(agent-resolved: specs/2247-session-environment/spec.md#FR-009)_
- _(moved to #2248, D3)_ Q: Is FR-009 covered by a milestone? -> A: it was; now owned by #2248. _(agent-resolved: specs/2247-session-environment/spec.md#Milestones)_

## Background

The git identity half of #2247 ("Author identity unknown") moved to #2248 (D3) and is not described here.

The daemon image (`Dockerfile.orchestrator`, `daemon` stage) installs only `git`, `ca-certificates` and `gh` plus Claude Code. `packaging/basic/Containerfile` has `gh`, `jq`, `python3` and `mise`; `packaging/sandbox/Containerfile` has no `gh`. `scripts/autopilot/preflight.sh` requires `git gh mise cargo python3` and a git identity, and `scripts/autopilot/supervisor.sh` calls `uptime`. In a daemon-image session the preflight therefore reports several unrelated problems and the autopilot cannot start.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A session can commit (moved to #2248, D3)

Moved whole, with its acceptance scenarios, to #2248. Not implemented, tested or reviewed here.

---

### User Story 2 - The autopilot toolchain is in the session image (Priority: P1)

A session in the daemon image can run the autopilot's own scripts: the tools the preflight and `scripts/autopilot/*.sh` call are on `PATH`.

**Why this priority**: The preflight stops the whole run when one tool is missing, so a session with `git` alone is useless for the product's main flow.

**Independent Test**: `scripts/image-smoke.sh` on the daemon image runs `--version` (or the tool's equivalent) for every tool the preflight and supervisor scripts use, and fails naming the first one that is absent.

**Acceptance Scenarios**:

1. **Given** the daemon image, **When** the smoke test runs, **Then** `jq`, `python3`, `mise`, `uptime` (procps) and `gh` all run, and a missing one fails the test naming it.
2. **Given** a session in the daemon image, **When** it runs `scripts/autopilot/preflight.sh`, **Then** no problem is about a missing tool, `cargo` being provided through `mise` (FR-005).
3. _(identity scenario moved to #2248, D3; number kept.)_
4. **Given** a script under `scripts/autopilot/` calls a tool that is neither a `session` row of the list nor on the drift test's reviewed allow-list, **When** the drift test runs, **Then** it fails naming the tool and script (the list and the scripts cannot drift).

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

- Identity edge cases (empty values, quotes, repository config, resume, concurrency, remote hosts): moved to #2248.
- Image on a non-amd64 architecture: the added tools install for it or the image build fails, never a silent gap (FR-006).
- Blank or comment-only row in `scripts/image-binaries.list`: skipped by every reader (smoke test, `image_binaries.rs`, preflight, drift test); a malformed `session` field fails the drift test.
- Tool on `PATH` but not executable: the preflight reports it missing like an absent tool (it uses `command -v` only); the smoke test also fails the image build on a failing `--version`.
- Concurrent sessions in one image: the installed tools are read-only image content shared by all of them, no per-session state (Principle II).
- Browser differences (Principle VI): none; this feature has no web client surface.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: _moved to #2248 (D3)._
- **FR-002**: _moved to #2248 (D3)._
- **FR-003**: _moved to #2248 (D3)._
- **FR-004**: _moved to #2248 (D3)._
- **FR-009**: _moved to #2248 (D3)._
- **FR-005**: The daemon image MUST contain every tool that `scripts/autopilot/preflight.sh` and `scripts/autopilot/*.sh` call by name and that a session can reasonably have: `git`, `gh`, `jq`, `python3`, `uptime` and `mise`. The preflight's required tool set is the list's `session` rows. `cargo` MUST be available through `mise` (a Rust toolchain the first `mise run` installs) or in the image; which is decided in planning, with the reason recorded.
- **FR-006**: The list of tools the image must carry MUST be the existing `scripts/image-binaries.list`, extended, not a second file. Its rows today are "executables the daemon starts by name"; its header is reworded to "executables the daemon or a session starts by name", and a row gets an optional third field `session` for tools the preflight and `scripts/autopilot/*.sh` need (`jq`, `python3`, `mise`, `uptime`, `cargo` as decided under FR-005). The preflight selects its required tools from the rows tagged `session` (the `git` and `gh` rows gain `session`), the image smoke test (`scripts/image-smoke.sh`) runs every `daemon` row, and `crates/micold-daemon/tests/image_binaries.rs` keeps working with the extra field. A new shell drift test fails when a script under `scripts/autopilot/` mentions a tool as a whole word on a non-comment line (from a fixed set of non-coreutils tools: `git gh jq python3 mise cargo uptime`; also the names in the preflight's own tool list) that is neither a `session` row nor on the test's reviewed allow-list (`rust-analyzer`, optional: the preflight requires it only with `PREFLIGHT_NEED_LSP=1`, so it is no `session` row; with its reason). Coreutils/POSIX tools of the base image (`awk sed grep tr paste wc sort nproc`), host-only `sysctl vm_stat`, `timeout` and `shellcheck` are outside the checked set, stated in the test header. The plan fixes the extraction.
- **FR-007**: When a tool is missing, the preflight MUST print one line per missing tool (not today's single joined "missing tools: a b c" line) naming the tool, what needs it and how to get it, in a single `PREFLIGHT-FAILED` block, and MUST NOT report problems that only follow from the missing tool.
- **FR-008**: The `gh` token and issue-read behaviour is NOT changed by this feature; see *Out of Scope* and User Story 4.

### Key Entities

- **Session environment**: the environment variables and `PATH` a session's process is started with.
- **Tool list**: the file naming each tool the image carries and the preflight requires.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: _moved to #2248 (D3)._
- **SC-002**: The image smoke test of the daemon image passes with every listed tool and fails, naming the tool, when one is removed.
- **SC-003**: The preflight in the daemon image reports no missing-tool problem; with three tools removed it reports exactly those three missing-tool lines, once each, with an install hint (other, unrelated problems, such as `gh auth status`, may remain).
- **SC-004**: _moved to #2248 (D3)._

### End-to-end acceptance (every milestone ships one)

| Requirement | Acceptance that would have caught #2247 |
|---|---|
| FR-001..FR-004 | moved to #2248 |
| FR-005, FR-006 | `scripts/image-smoke.sh` on the `daemon` target runs every tool of the shared list; a drift test compares the list to the preflight |
| FR-007 | A shell test under `scripts/tests/` runs the real `preflight.sh` with a restricted `PATH` and asserts one line per missing tool |
| FR-009 | moved to #2248 |

## Out of Scope

- The git identity: US1, FR-001..FR-004, FR-009 (including `preflight.sh`'s identity check and a `MICOLD_GIT_IDENTITY_MISSING` hint), SC-001, SC-004, and the identity edge cases: issue #2248, owned by another thread (D3). This feature leaves `preflight.sh`'s identity-check lines untouched.
- Per-project GitHub tokens, the `gh` shim, `gh` authentication in sessions, and moving GitHub issue reads to the orchestrator: epic #2126 (`specs/2126-orchestrator-github-tokens`). This feature depends on it for the token half of #2247 and ships none of it. Until it lands a project with no mapped token has no `gh` credentials, by design.
- The stateless daemon and retiring `projects.json` (#2126 M9).
- Editing the identity in the web client (existing project settings, #2126 M4).
- Sandboxed sessions' author identity and the `io.micold.git-identity` label semantics (#1002); changing `packaging/sandbox/Containerfile` unless planning finds sessions run there for this flow.

## Assumptions

- Sessions on the orchestrator host run in the daemon image; its `daemon` stage is the one to extend.
- A Rust toolchain installed lazily by `mise` is acceptable for `cargo` (the basic image does this); the first `mise run` needs network access.
- Dependencies: #2126 for the token part, #2248 for the identity part.

## Milestones (outline)

Planning refines these; each milestone ships its end-to-end test.

- **M1**: the daemon image carries the toolchain, one shared tool list with `session` rows, and the smoke and drift tests (US2; FR-005, FR-006).
- **M2**: the preflight's single actionable missing-tool message and its shell test against the real script (US3; FR-007).
