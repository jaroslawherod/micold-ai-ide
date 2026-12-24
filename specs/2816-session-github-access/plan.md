# Implementation Plan: GitHub access and git identity for workers and coordinators

**Branch**: `claude/project-thread-v4dqo7` | **Date**: 2026-12-22 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/2816-session-github-access/spec.md`

## Summary

A start that cannot commit or push is refused before anything is created, with every missing item named. One decision in the orchestrator serves `start_task`, a coordinator's `create_worktree` and `start_capacity`. The existing per-task hand-over (#2126, #2248, #2614) is extended to workers over several repositories, checked against other sessions, and masked where text is stored. Coordinators get four orchestrator-served issue tools (list and search, read with comments, file, comment) and no token. Decisions and rejected alternatives: [research.md](research.md).

## Technical Context

**Language/Version**: Rust stable (workspace toolchain); TypeScript with React Native for the client

**Primary Dependencies**: existing crates only; no new one is planned

**Storage**: the orchestrator's SQL store (SQLite or PostgreSQL), one nullable column in migration `0029`; daemon state in memory only

**Testing**: `cargo test`, Jest, Playwright, and the kind suites of `crates/micold-e2e`

**Target Platform**: Linux pods; Chromium, Firefox and Safari

**Project Type**: daemon and orchestrator (`micold-daemon`), shared core (`micold-core`), web client (`apps/client`)

**Performance Goals**: the token check adds at most 30 s to a start and holds no board place while it waits

**Constraints**: orchestrator state must survive, daemon state may be lost; no credential in a transcript, ledger, audit log, log or answer

**Scale/Scope**: 2 milestones, each one PR with its own kind test

## Constitution Check

| Principle | Before research | After design |
|---|---|---|
| I. Test-First | PASS: each milestone starts with a kind test seen failing | PASS: no stub stands in for `gh`, git or the daemon. The fake replaces GitHub only |
| II. Multi-Session | PASS | PASS: grants, masks and socket checks are per session. Remaining same-user risk in research R7 |
| III. Worktrees | PASS | PASS: a refusal creates no worktree; no new location kind |
| IV. Kubernetes, user-owned data | PASS | PASS: pods only; an issue or a comment leaves the cluster only after a user allowed the coordinator session to write to that repository |
| V. TypeScript client, Rust core | PASS | PASS: `TaskRow` and the confirmation use generated types; the refusal is a type that cannot be empty |
| VI. Linux, web reach | PASS | PASS: text and links only |
| VII. Documentation | PASS | PASS: each milestone updates the user guide |
| VIII. Shared components | PASS | PASS: extends `BoardItem` and the existing confirmation dialog; no new widget |

One deviation, the size of milestones, is in Complexity Tracking.

## Design

### Milestones

The tasks unit cuts the tasks. The order is fixed: M2 uses M1's decision.

**M1. One-repository workers work, or are refused with the reason** (US1.1, 1.2, 1.4; US2; US3.1, 3.2)

1. Kind support: fake GitHub `GET /repos/{owner}/{name}` with `permissions`, `gh` reaching the fake, and the `access` suite: `tests/access/main.rs` laid out like `tests/tokens/main.rs`, its `[[test]]` entry in `crates/micold-e2e/Cargo.toml` (`autotests` is off), and its CI shard. In `scripts/e2e-kind.sh`, add `access` to `KNOWN_SUITES` and to the `case` that sets `want_tokens`, so the suite gets the daemons and the fake GitHub.
2. The User Story 1 test on unchanged code. Its result decided that the hand-over needs a fix (research R12).
3. `access.rs` and `project_access.rs`: the decision and its token check.
4. `DaemonFacts.git_author`, `placement::author`, and placement on daemons with an author.
5. The gate in `coordinator_calls.rs`; `access_missing`; `start_capacity` with a project; migration `0029`.
6. The board item's reason and links, English and Polish; the user guide.

*Until M2 merges*, a worker over several repositories would pass this check and still get no token: `provision_workspace_of` sends no order. M1 therefore refuses every start on a project with several repositories, with the code `several_repositories` ([contract](contracts/mcp-tools.md)). Such starts work today, without GitHub access, so this takes them away between the two merges. The guide says so, and M2 removes the refusal.

**M2. Several repositories, separation, secrecy and coordinator issues** (US1.3, US3.3, US4, US5.1 to 5.4)

1. The access project of an order (R5); `WorkspaceAccess`, `WorkspaceHold`; the socket request with a repository; `several_repositories` removed.
2. The socket's peer check, and the new `session-exec` wrapper at both session spawn sites (R7).
3. `SecretMask` at the four places of R10, subagent transcripts included.
4. The guide's list of sessions with access, and the remaining risks.
5. The fixed author for a session in a state area (R8).
6. `list_issues`, `get_issue`, `create_issue`, `comment_on_issue`, the `Issue` and `IssueComment` confirmations in daemon and client, one per coordinator session and repository with the approval in the orchestrator's store (migration `0030`, ledger D29), the audit entries. The list reuses the read behind the web client's `list_issues` (`Directory::issues` in `directory.rs`, `github_reads.rs`, `github_api.rs`), keyed by the repository instead of a daemon's project. Added on 2026-12-23 at the owner's request (ledger D27).
7. The guide for the issue tools. The closing statement of FR-021 is the close unit's.

*Cut by the tasks unit*: the owner asked for two milestones where possible, so the coordinator issue tools that the plan first cut as an M3 are part of M2. They need nothing from the rest of M2, and its tasks are the last block of M2 (T047 to T056), so a split into three PRs stays cheap if the owner prefers it.

### Requirements to design

| Requirement | Where | Milestone |
|---|---|---|
| FR-001, FR-004 | existing hand-over, proven by the M1 test; [data-model](data-model.md) `AuthorAccess` | M1 |
| FR-002 | R5, R6; [link contract](contracts/link-and-socket.md) | M2 |
| FR-003 | R7; socket peer rule | M2 |
| FR-005 | R8 | M2 |
| FR-006, FR-007, FR-023 | R9; [tools contract](contracts/mcp-tools.md) | M2 |
| FR-008, FR-009, FR-010 | R1; `access_missing`; stored refusal | M1; several repositories refused as such until M2 |
| FR-011 | R1; `start_capacity` | M1 |
| FR-012 | R2 | M1 |
| FR-022 | R3, R4 | M1 |
| FR-013, FR-014 | units-derived access project; hold before resume | M1 one repository, M2 several and coordinators |
| FR-015 | names only in every new type | all |
| FR-016 | audit table in data-model | M1 hand-over actor, M2 filing |
| FR-017 | R10 | M2 |
| FR-018 | `TaskRow.start_refusal`, `BoardItem.tsx`, `en.json`, `pl.json`, `platform/docs.ts` | M1 |
| FR-019 | `docs/user-guide/coordinators.md`, `daemon-configuration.md`, `projects.md` | all |
| FR-020 | *Test strategy* | all |
| FR-021 | closing statement naming the M1 test | close unit |

### Test strategy

| Layer | Covers |
|---|---|
| Core unit (`micold-core`) | every row of the access decision; author placement with full, ineligible and mixed daemons; mask of overlapping and same-length values; facts default for an older daemon |
| Daemon and orchestrator (`crates/micold-daemon/tests`) | refusal before any `StartOps` call; the refusal kept and cleared on both SQL stores; GitHub answers to states; access project of an order; socket requests and peers; a double-forked `git` and `gh` get their own session's token, once in a terminal session and once in a structured one, and a missing CLI still gives today's spawn error; in-place scrub under a concurrent append, of the transcript, of a subagent's file on `SubagentStop`, at turn end and before a resume, and never of a path outside the CLI's directory; `list_issues` with and without a search and cut short; `get_issue` with more than 100 comments; `create_issue` and `comment_on_issue` for each outcome, no write before an allow, no prompt after one for that session and repository (kept over a restart of the orchestrator), a prompt for another repository, another session and a draft with an unknown outcome; the audit entries `token.handed` (actor `coordinator:<id>` for a start, `orchestrator` for a re-hold), `issue.created`, `issue.commented` and `issue.unknown`, each with its names and no value |
| Client (Jest, Playwright) | the board reason for each item with its links; the issue and the comment confirmation; both catalogs; a viewer cannot answer |
| Kind (`crates/micold-e2e/tests/access/`) | the table below |
| Quickstart §B | visual pass |

Kind tests:

| Milestone | Test | Without the change |
|---|---|---|
| M1 | `start_task` worker: `gh auth status`, commit, merge and push; again after a pod restart and in a new worker on an empty volume; the audit log has `token.handed` with the coordinator as actor | decides R12: it fails, because no token and no author is handed over |
| M1 | a project with several repositories is refused `several_repositories`, nothing created; M2 replaces this test | fails: the start succeeds |
| M1 | token missing, author missing, both; no worktree, branch or session; saved, then starts without a restart | fails: the start succeeds |
| M1 | no project author, one of two daemons with one; that daemon full gives `no_capacity` | fails: starts anywhere |
| M1 | rejected token; GitHub not answering | fails: no check |
| M1 | negative control: a user's session with neither, on a daemon with no author; the same checks fail in it | control |
| M2 | two repositories, each push with its own token; again after a restart | fails: no token at the root |
| M2 | two projects on one daemon: each uses its own token, and the other's socket is denied | fails: the socket answers |
| M2 | search of transcript, ledger, audit log and logs after the token was put in a prompt and in a worker's `report_done`, and after the worker's shell printed it with `gh auth token` | fails: found in the first two |
| M2 | recorded tool-output lines holding the token, written to the session's transcript and to a subagent's file beside it; the daemon restarts and both are masked | fails: found in both |
| M2 | list and search issues; read one with its comments; file with decline, no answer and allow, then file and comment with no prompt; another repository and another coordinator session ask; an unselected project; the commit author in the state area; the audit log has `issue.created` and `issue.commented` with the coordinator as actor | fails: no such tool |
| M2 | the coordinator's daemon restarts: its next commit in the state area has the fixed author, and it lists, reads, files and comments again | fails: no such tool |

The secrecy test puts the token in a prompt because CI cannot sign Claude in: the real CLI records a prompt in its transcript without a model call. A model running a tool that prints the token cannot be shown on kind for the same reason. The shell row meets FR-020's words but proves no masking, because a shell's output is not stored (R10). The recorded lines prove the scrub before a resume, and daemon tests with recorded CLI events and hooks prove the rest. This is a deviation from FR-020, risk 6.

## Project Structure

### Documentation (this feature)

```text
specs/2816-session-github-access/
├── spec.md
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── mcp-tools.md
│   └── link-and-socket.md
└── tasks.md            # by the tasks unit
```

### Source Code (repository root)

```text
crates/micold-core/src/
├── orchestrator/access.rs            # new: the decision
├── orchestrator/{facts,placement}.rs
├── secret_mask.rs                    # new
├── work_order.rs
├── mcp/{tools,errors}.rs
├── client_api/messages.rs
└── protocol/{messages,version,routing}.rs
crates/micold-daemon/
├── migrations/{sqlite,postgres}/0029_start_refusal.sql   # new
├── src/orchestrator/project_access.rs                    # new: the token check
├── src/orchestrator/issues.rs                            # new: read and file
├── src/orchestrator/{coordinator_calls,queue,start_flow,link_start,directory,projects,link,pr_watch}.rs
├── src/orchestrator/db/queue.rs
├── src/{task_tokens,credential_config,git_credential,gh_shim,git_identity}.rs
├── src/session_exec.rs                                   # new: subreaper, then exec (R7)
├── src/main.rs                                           # dispatches session-exec
├── src/{state,server,supervisor,structured,hooks,history,state_area,facts_readings}.rs
├── src/mcp/{tools,confirm}.rs
└── tests/orchestrator/
crates/micold-e2e/
├── Cargo.toml                        # [[test]] access
├── src/fake_github.rs
└── tests/access/main.rs, ...         # new suite
apps/client/src/
├── features/coordinators/BoardItem.tsx
├── i18n/{en,pl}.json
└── platform/docs.ts
deploy/helm/micold/ci/tokens.yaml, .github/workflows/ci.yml, scripts/e2e-kind.sh
docs/user-guide/{coordinators,daemon-configuration,projects}.md
```

**Structure Decision**: the existing three crates and the client. New files only where a rule stands alone and is tested alone.

## Risks and open points

1. **Owner decisions pending**: D1 to D5, D12 and D13 in the ledger. D1, D5 and D13 shape M1, and D2, D3 and D4 M2. D10, D11 and D14 were accepted on 2026-12-23.
2. **FR-003 against a hostile agent on the same daemon** is not fully met (R7). Accepted by the owner on 2026-12-23 and stated in FR-003; a user or pod per session is separate work.
3. **FR-017 "before it is stored"** is not met for the CLI's own transcript file: the plain value is there until the turn ends. It stays after the turn when the daemon stops in the middle of one: until the resume, or for good if the session never resumes or the token was replaced meanwhile. Only Claude Code's files are scrubbed; those of Codex, Copilot, Pi and OpenCode are not (R10). The guide states each case. Accepted by the owner on 2026-12-23 and stated in FR-017.
4. **`gh` against the fake GitHub** was unproven (R11). Settled in M1: the fallback, a forwarder on `gh`'s unix socket (ledger D17).
5. **Existing kind tests start workers on projects without a token or author.** M1 must configure them, or they will be refused. The `coordinator` suite and `apps/client/e2e/stack/coordinator-*.spec.ts` are affected.
6. **FR-020 "including after a worker printed it"** is not shown on kind for a tool the model runs, because CI has no Claude sign-in. *Test strategy* says what stands in for it. Accepted by the owner on 2026-12-23 and stated in FR-020.

## Complexity Tracking

| Violation | Why Needed | Simpler Alternative Rejected Because |
|---|---|---|
| Task-size gate and the feature flow's cap of 15 tasks or 800 changed lines per milestone: M1 has 29 tasks, M2 31, and each is more than one working day | The owner asked for fewer, larger milestones: one milestone is one PR and one CI run | Day-sized milestones would be about eight PRs. The tasks inside each stay day-sized and are committed one by one, with state in the ledger |
