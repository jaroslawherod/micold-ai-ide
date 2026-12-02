# Implementation Plan: Add a project by GitHub URL

**Branch**: `claude/project-thread-v3xuxa` | **Date**: 2026-12-02 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/2081-add-project-by-url/spec.md` (issue #2081)

## Summary

`add_project` on `/api/ws` gains a second form, `{"url": ...}`. The orchestrator relays a new daemon
message `ClientMsg::ProjectAddUrl`; the daemon normalises the URL to `owner/repo`, registers the
project in its catalog at `<clone_root>/<owner>/<repo>` with a **clone state**, answers `project_added` at
once, and clones in a background task through the existing `repo_clone` routine (atomic
`.partial-*` then rename) with a per-command `gh auth git-credential` helper. Clone state rides on
the project row of the existing feed; Retry is a re-add; Remove cancels, deletes, and forgets. Two
milestones: M1 daemon, wire and API (Rust); M2 web client, translations and user guide.

## Technical Context

**Language/Version**: Rust (workspace toolchain); TypeScript ~5.9, React 19 / RN Web in `apps/client`.

**Primary Dependencies**: existing only (tokio, serde, schemars, `micold_core::github::locate_gh`).
No new crates or npm packages.

**Storage**: a new daemon sidecar `clones.json` in the daemon's state directory beside
`projects.json` (research R1). Local-first: nothing leaves the host except `git clone` of the
user-supplied URL, an explicit user action.

**Testing**: `cargo test` (core unit: URL normaliser, reason classifier, wire round-trip; daemon:
clone job against a local bare repo via a `file://`-style test seam, ledger, restart sweep;
orchestrator `tests/orchestrator/ws_projects.rs`); `packages/protocol/tests/real/projects.test.ts`;
client component tests for `AddProjectDialog`; i18n key parity test.

**Target Platform**: Linux daemon; web client on Chromium, Firefox, Safari (Principle VI).

**Project Type**: Rust workspace + web client.

**Constraints**: add request answers < 2 s (SC-002); no token on any wire or log (SC-005); git never
prompts (`GIT_TERMINAL_PROMPT=0`, already set in `repo_clone::git`).

**Scale/Scope**: a handful of concurrent clones per daemon; no progress percentages.

## Constitution Check

| Principle | Result |
|---|---|
| I. Test-First | PASS: each requirement has a failing test first (Test strategy below); tasks order tests before code. |
| II. Multi-Session | PASS: per-identity job registry makes concurrent adds one clone (FR-010); state is in the shared feed, every socket sees it. |
| III. Worktree Integration | PASS: worktree and session creation refused `not_ready` until cloned; afterwards unchanged. No manual git for the user. |
| IV. Local-First | PASS: nothing runs unless the user submits a URL; credentials stay on the daemon host; no new remote service. |
| V. TS client, Rust core | PASS: client talks only through generated `client-api.ts`; clone state is a closed enum (`CloneState`), so cloning/failed/ready cannot carry stray data. |
| VI. Linux daemons, web reach | PASS: dialog uses shared inputs; no browser-specific code; existing browser matrix covers it. |
| VII. Documentation | PASS: `docs/user-guide/web-client.md` section and daemon note in `docs/user-guide/daemon-configuration.md` (clone root, `gh` login): daemon note in M1, web-client section in M2. |
| VIII. Reusable UI | PASS: reuses the existing dialog, input and badge primitives of `AddProjectDialog`/`Sidebar`; no feature-local fork. |

No violations; Complexity Tracking empty.

## Requirement map

| FR | Where |
|---|---|
| FR-001 | M2: `apps/client/src/features/projects/AddProjectDialog.tsx` URL field default, path form kept. |
| FR-002 | M1: `micold_core::github_url` (new): `parse_github_url` -> `RepoIdentity` or `InvalidUrl`. Used by the daemon, and by the client API for early `invalid_url`. |
| FR-003, FR-010 | M1: `clone_job` registry in daemon (`crates/micold-daemon/src/project_clone.rs`, new); reply `project_added` before cloning; one job per identity. |
| FR-004 | M1: `repo_clone::ensure_clone_github` runs `git -c credential.helper= -c credential.helper=!<gh> auth git-credential clone -- https://github.com/o/r.git`; `gh` from `locate_gh_on_host`; absent -> anonymous. |
| FR-005 | M1: `CloneState` on `ProjectSnapshot` (daemon wire) and `Project` (client API); persisted in `clones.json`. |
| FR-006 | M1: `DaemonDirectory::worktree` and the session-create path in `orchestrator/directory.rs` refuse `not_ready` from the project's `clone` field; daemon re-checks in `ClientMsg::WorktreeCreate`/session start. Test: `tests/orchestrator/ws_projects.rs::not_ready_while_cloning`. |
| FR-007, FR-014 | M1: `CloneReason` (`not_found_or_no_access`, `unreachable`, `disk_full`, `interrupted`, `other`) closed enum with no free text; daemon maps `CloneFailureWire` to it; stderr only reaches the daemon log, scrubbed (R5). A missing clone root is the request refusal `no_clone_root`. M2: one translated message per reason. |
| FR-008, FR-013 | M1: `ProjectRemove` cancels the job (R4: `CancelToken`, shared `run_git`, registry never blocks on the dest lock), deletes `<root>/<owner>/<repo>` and `.partial-*` of the identity, drops the ledger entry. |
| FR-009 | M1: `RepoIdentity::from_project_identity(&ProjectIdentity) -> Option<RepoIdentity>` (core, reuses `parse_github_url`): `Some` only for `remote:github.com/o/r` identities; compared with every catalog project's `identity` and with ledger entries. |
| FR-011 | M2: keys in `en.json` and `pl.json`, parity test. |
| FR-012 | M1: reuse `repo_clone` and `locate_gh_on_host`. M4c check: main has no GitHub credential code (only `gh` issue reads in `github.rs` and the sandbox `git_credential.rs` helper for sessions); nothing to share beyond `locate_gh_on_host`. |

## Project Structure

```text
specs/2081-add-project-by-url/{plan,research,data-model,quickstart}.md, contracts/add-project-url-ws.md
crates/micold-core/src/github_url.rs            # new: parse_github_url, RepoIdentity
crates/micold-core/src/protocol/messages.rs     # ProjectAddUrl, CloneStateWire, CloneReasonWire
crates/micold-core/src/protocol/version.rs      # PROTOCOL_VERSION 88
crates/micold-core/src/client_api/messages.rs   # add_project `url`; Project.clone; invalid_url, not_ready
crates/micold-daemon/src/project_clone.rs       # new: job registry, clones.json ledger, restart sweep
crates/micold-daemon/src/repo_clone.rs          # ensure_clone_github + cancel
crates/micold-daemon/src/{server,state,catalog}.rs, orchestrator/{ws,directory}.rs
packages/protocol/src/{generated/client-api.ts,real/RealOrchestratorApi.ts}
apps/client/src/features/{projects/AddProjectDialog.tsx,sidebar/Sidebar.tsx}, src/i18n/{en,pl}.json
docs/user-guide/web-client.md, docs/user-guide/daemon-configuration.md
```

## Milestones

- **M1 (daemon, wire, API)**: `repo_clone` refactor first (`git` becomes shared cancellable `run_git`, old tests stay green), then normaliser, protocol and API messages, ledger, clone job, cancel,
  retry, dedupe, `not_ready` refusals, restart sweep, `schema` regeneration (`scripts/api-types.sh`).
  Startup order in `project_clone::recover`, run after the catalog loads and before the socket accepts: (1) sweep every `.partial-*` under the root, (2) turn each `cloning` ledger entry into `failed(interrupted)`, (3) drop entries whose project is gone. Deliverable: a daemon and orchestrator that accept a URL and clone it, driven by tests and the
  protocol test client.
- **M2 (web client, docs)**: dialog URL field, cloning/failed rows with Retry/Remove, translations,
  user guide, quickstart visual pass.

## Test strategy

| Layer | Covers |
|---|---|
| core unit | `from_project_identity` (remote github match; override, local, other host give None), FR-002 (forms, case, `.git`, extra path, credentials, non-GitHub), `CloneReason` mapping (FR-007, FR-014: no text), wire and `client-api` round-trips |
| daemon unit/integration (local bare repo as remote via test seam for the URL base) | FR-003, FR-009, FR-010, FR-013 (cancel; `kill_mid_clone_leaves_no_partial`; sweep order; restart -> interrupted), FR-006, anonymous path of FR-004; helper arguments asserted on the built command, not by running `gh` |
| orchestrator ws test | `add_project` `url` form (`project_added` for new and existing), `invalid_url`, `no_clone_root`, `not_ready`, SC-002 (reply before clone ends) |
| protocol package test | `RealOrchestratorApi.addProjectByUrl` request shape |
| client component | dialog validation, states, Retry/Remove, FR-011 parity |
| quickstart §B visual pass | cloning and failed rows in the three browsers |

## Complexity Tracking

None.
