---
description: "Task list for #2816: GitHub access and git identity for workers and coordinators"
---

# Tasks: GitHub access and git identity for workers and coordinators

**Input**: `specs/2816-session-github-access/` (spec.md, plan.md, research.md, data-model.md, contracts/, quickstart.md)

**Prerequisites**: plan.md, spec.md

**Tests**: Constitution I: every behaviour has a failing test written before its implementation. Each test task says what it fails on. Each milestone has its own kind test that fails without the milestone's change (FR-020); the failing run is recorded in the ledger before the change is built.

**Documentation**: Constitution VII: each milestone updates the user guide in its own PR.

**Platform**: Linux pods and the web client on Chromium, Firefox and Safari. New text is plain text and links.

**i18n**: Every new text a user reads goes into `apps/client/src/i18n/en.json` and `pl.json` under dotted keys (`coordinator.board.refusal.token`), never inline.

**Credentials**: No task may write a token value into a transcript, ledger, audit log, log, refusal or answer. Tests use the fake GitHub's `fake-good*` tokens, and compare by name.

**Organization**: by phase. A phase holds the tasks of one milestone (see *Milestones*). `[US<n>]` is the user story of spec.md.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an unfinished task)
- Paths are from the repository root. "Seen red" means the test was run before the code it covers and failed for the reason the task names; the output goes into the ledger's `gates`.

---

## Phase 1: Setup, the observed bug on unchanged code (M1)

**Purpose**: Record what the code does today, before any change. Its result decides whether the hand-over needs a fix (research R12).

- [x] T001 [US1] The fake GitHub's support for the User Story 1 test, in `crates/micold-e2e/src/fake_github.rs` and `deploy/helm/micold/ci/tokens.yaml`: `GET /repos/{owner}/{name}` answering `permissions` per token (no daemon or orchestrator change), and `gh` reaching the fake (research R11: a TLS listener with a test CA, `api.github.com` pointed at it in the daemon pods, the CA trusted there; fallback `gh`'s `http_unix_socket` with a forwarder). Proved by a unit test of the endpoint in `fake_github.rs` and, on kind, by `gh api repos/<owner>/<name>` in a daemon pod answering from the fake
- [x] T002 [US1] The `access` suite and its wiring, no test of substance yet: `crates/micold-e2e/tests/access/main.rs` laid out like `crates/micold-e2e/tests/tokens/main.rs`, the `[[test]] access` entry in `crates/micold-e2e/Cargo.toml` (`autotests` is off), `access` in `KNOWN_SUITES` and in the `case` that sets `want_tokens` in `scripts/e2e-kind.sh`, and an `access` shard in `.github/workflows/ci.yml` (the `tokens` shard is near its time limit, research R11). Check: `scripts/tests/*.test.sh` of the changed script, `MICOLD_E2E_SUITES=access scripts/e2e-kind.sh` runs an empty suite, and the shard exists in the workflow
- [x] T003 [US1] Write the User Story 1 kind test in `crates/micold-e2e/tests/access/worker.rs` and run it on unchanged daemon and orchestrator code, recording the result. The test: a project with a token and an author; `start_task`; in the worker's own session shell `gh auth status`, a commit with `git log -1 --format='%an %cn'` equal to the project's author, `git merge origin/main` after the base moved, and `git push` of the task's branch recorded by `pushes()`; the audit log has `token.handed` with actor `coordinator:<id>`. Run it with `MICOLD_E2E_SUITES=access scripts/e2e-kind.sh`; with no kind in the sandbox, push this commit alone with the `run-e2e` label so the PR's `access` shard runs it. Record in the ledger which assertions failed and why (the actor assertion is expected to fail; a failure of `gh`, the commit, the merge or the push means the hand-over is broken) **Result:** the two red kind runs were spoiled by the suite's own setup (ledger, `red-run-kind-2`); the broken hand-over is shown red by the daemon test `access_start` only.
- [x] T004 [US1] Only if T003's `gh auth status`, commit, merge or push assertion failed: fix the defect it found, in `crates/micold-daemon/src/task_tokens.rs`, `crates/micold-daemon/src/gh_shim.rs`, `crates/micold-daemon/src/credential_config.rs` or `crates/micold-daemon/src/git_credential.rs`, with a unit test that fails first; then T003 passes except for the actor. Otherwise tick it with the note "not needed: the gap is G1 (spec Background), the refusal is the fix" and write that in the ledger **Done as:** the start flow's directory gets the token store (ledger D19), not a change in the files named here.

---

## Phase 2: Foundational, the decision and its inputs (M1)

**Purpose**: The pure decision, the daemon's author fact and the wire types every later task uses. Nothing here is observable alone; it ships with Phase 3.

### Tests first

- [x] T005 [P] [US2] Core unit tests, seen red: every row of the decision in `crates/micold-core/src/orchestrator/access.rs` (`#[cfg(test)] mod`; this task also adds the `pub mod access;` line in `crates/micold-core/src/orchestrator/mod.rs` and, in `access.rs`, the types and the `decide` signature of `data-model.md` with deliberately wrong stub bodies (`decide` returns no refusal, `AccessRefusal::missing` is empty), so the tests compile and fail by assertion; an empty file would not compile against them): `decide` refuses on any `Missing` and never on `NotVerified`; one refusal holds every gap; `AccessRefusal.missing` is never empty; "An author needs a non-empty name and email" (name only and email only are missing); a repository not on github.com is `Present` with no gap; `TokenGap` carries names and never a value. The `mcp/errors.rs` assertion is T011's
- [x] T006 [P] [US2] Core unit tests, seen red (this task first adds the stubs the tests need so they compile: `DaemonFacts.git_author` and `StructuralKey` ignoring it, `Candidate.git_author`, and `placement::author` with the signature of T009 and a deliberately wrong body that always answers `NoneEligible`; the serde-default case may pass by construction, the placement and `StructuralKey` cases are the red ones): in `crates/micold-core/src/orchestrator/placement.rs` `placement::author` over candidates that pass every check but room, answering `Present`, `Missing` or `NoneEligible` for full, ineligible and mixed daemons; with no project author only candidates with `git_author` are offered; in `crates/micold-core/src/orchestrator/facts.rs` a `DaemonFacts` without the field reads `git_author` false, and a change of it changes `StructuralKey`
- [x] T007 [US2] Daemon test, seen red: `crates/micold-daemon/tests/orchestrator/git_author_fact.rs` (a new module of that suite): the fact is true only when `[git] config_file` has non-empty `user.name` and `user.email`, false for a machine user's own git configuration, and a config change is reported at once (`config_watch.rs`); only the boolean is sent. It compiles against the `git_author` field T006 adds and fails by assertion because nothing reads the configuration yet

### Implementation

- [x] T008 [US2] Implement in `crates/micold-core/src/orchestrator/access.rs` the types and `decide` of `data-model.md` (`ItemState`, `TokenGap`, `RepositoryAccess`, `AuthorAccess`, `ProjectAccess`, `AccessRefusal`, `MissingItem`), replacing the stub bodies T005 created. T005's decision tests pass
- [x] T009 [US2] Add `git_author: bool` (`#[serde(default)]`, default false) to `DaemonFacts` and `StructuralKey` in `crates/micold-core/src/orchestrator/facts.rs`, `Candidate.git_author` and `placement::author` in `crates/micold-core/src/orchestrator/placement.rs`, turning T006's stubs into the real field and function; raise `PROTOCOL_VERSION` in `crates/micold-core/src/protocol/version.rs`. T006 passes
- [x] T010 [US2] Compute and report the fact from `[git] config_file` alone (`git config --file`, both keys non-empty; false for any runtime kind other than container and Kubernetes) in `crates/micold-daemon/src/facts_readings.rs` and `crates/micold-daemon/src/git_identity.rs`; keep `git_identity::missing_for` as it is. T007 passes
- [x] T011 [US2] Core unit test, seen red, in `crates/micold-core/src/mcp/errors.rs` tests: the `access_missing` example of `contracts/mcp-tools.md` round-trips through the table of errors, and its message names no daemon. It fails because the row does not exist yet
- [x] T012 [US2] Wire types: rows `access_missing` and `several_repositories` in `crates/micold-core/src/mcp/errors.rs`; optional `access: AccessRefusal` on `CoordinatorCallError`; optional `start_refusal: AccessRefusal` on `TaskRow` in `crates/micold-core/src/client_api/messages.rs`; regenerate the client API types with `scripts/api-types.sh` and commit the result. T011 passes

**Checkpoint**: the decision, the fact and the types exist and are unit tested.

---

## Phase 3: User Stories 2, 1 and 3 for one repository (Priority: P1) 🎯 MVP (M1)

**Goal**: A worker over one repository can commit, push and use `gh`; a start that cannot work is refused before anything is created, with the reason, on the board and in `start_capacity`; access survives a lost daemon.

**Independent test**: `MICOLD_E2E_SUITES=access scripts/e2e-kind.sh`: the User Story 1, 2 and 3 tests pass; before this phase's code the refusal tests fail.

### Tests first

- [x] T013 [US2] Kind tests in `crates/micold-e2e/tests/access/refusal.rs`, run on the code of T008 to T012 only; (a) to (d) are recorded red, (e) is a control that passes by design: (a) token missing, author missing and both: refused `access_missing` naming every item, no worktree, branch or session, the task still queued; the setting saved, the next `start_task` starts with no restart; (b) a project with no author and two daemons, one with an author: every worker lands on that daemon and commits as that daemon's author, repeatedly and also when the other daemon has more room, and with it full the refusal is `no_capacity`; (c) a token GitHub rejects, and GitHub not answering (the start is not refused for it); (d) a project with several repositories is refused `several_repositories` and nothing is created (M2 replaces this test); (e) negative control: a user's session on a project with no token and no author on a daemon with no author starts, and the same checks fail in it **Red in kind:** (a) and (c) only; (b) and (d) are seen red in the local daemon tests only (ledger, `red-run-kind-2`).
- [x] T014 [US3] Kind tests in `crates/micold-e2e/tests/access/restart.rs`, recorded red where they can fail: T003's checks again in a resumed worker after the daemon's pod is deleted, and in a new worker after the pod and its volume are deleted (the orchestrator's records alone); the audit log has `token.handed` with the coordinator as actor **Red in kind:** not obtained, the run failed in a workspace root (ledger, `red-run-kind-2`).
- [x] T015 [US2] Daemon and orchestrator tests in `crates/micold-daemon/tests/orchestrator/access_gate.rs`, seen red: the gate and the stored refusal. The refusal comes before any `StartOps` call and before `queue::claim`; the refusal order is selection and queue rules, `access_missing`, then `no_capacity`; the stored refusal is kept for a refused start and cleared on start, cancel or a refusal for another reason, on both SQL stores; a coordinator's `create_worktree` on a project with the token or author missing is refused `access_missing` and creates nothing; `ChosenToken::Unsaved` and `Ambiguous` (two tokens match the owner, none mapped) are missing and the reason says to choose one; `several_repositories` is refused before the access check; a contract test pins that `create_worktree` takes `project` and `branch` and no daemon
- [x] T016 [US2] Daemon tests in `crates/micold-daemon/tests/orchestrator/access_github.rs`, seen red: GitHub's answers map to states (push true is present; 401 rejected; push false, 404, 410 and a 403 without a rate-limit message cannot push; no answer in 30 s, 429, a rate-limited 403 and 5xx are not verified); repositories are asked in parallel under one 30 s limit; no cache
- [x] T017 [US2] Daemon and orchestrator tests in `crates/micold-daemon/tests/orchestrator/start_capacity_access.rs`, seen red: `start_capacity` with a project answers the shape of `contracts/mcp-tools.md` (a project outside the selection is `project_not_assigned`, a worker is refused, `admit` is the verdict `start_task` takes) and without a project answers as today
- [x] T018 [US2] Daemon and orchestrator tests in `crates/micold-daemon/tests/orchestrator/access_placement.rs`, seen red: an older daemon that cannot take a per-task token is not eligible for placement, gets no order and no token, and the refusal is placement's own; with no project author only daemons with `git_author` are offered, and the order, room and `no_capacity` meaning are unchanged; the `token.handed` actor is `coordinator:<id>` for a start
- [x] T019 [US2] Client tests, seen red: Jest tests (`.test.ts` files run in the web project and `.test.tsx` files in the components project of `apps/client/jest.config.js`): a case added to `apps/client/tests/coordinators/board.test.tsx` of the refusal reason for each missing item with its links (the project's settings; for the author also the daemon configuration's user-guide page); a catalog test, a new `apps/client/tests/i18n/access-refusals.test.ts` beside `github-token-refusals.test.ts`, that every new dotted key exists in both `en.json` and `pl.json`; a Playwright spec `apps/client/e2e/coordinator-board.spec.ts` of the refused board item (the stack specs were removed by #2827)

### Implementation

- [x] T020 [US2] Migration `0029_start_refusal.sql` in `crates/micold-daemon/migrations/sqlite` and `crates/micold-daemon/migrations/postgres`: `queue_tasks.start_refusal`, nullable JSON of `AccessRefusal`; set, read and clear it in `crates/micold-daemon/src/orchestrator/db/queue.rs` as `data-model.md` says (a record of the last attempt: a saved setting does not clear it, the next `start_task` does)
- [x] T021 [US2] `crates/micold-daemon/src/orchestrator/project_access.rs`: the token check per repository on github.com (`TokenService::resolve_for_repository`, then `GET /repos/{owner}/{name}` through `GhRest`, one 30 s limit with `github_writes::TIMEOUT`, no cache) producing a `ProjectAccess`; `ChosenToken::None`, `Unsaved` and `Ambiguous` are missing
- [x] T022 [US2] The gate: in `crates/micold-daemon/src/orchestrator/coordinator_calls.rs` (`start_worktree`, the one path of `start_task`, `serve_queue` and `create_worktree`) and `crates/micold-daemon/src/orchestrator/queue.rs`, refuse with `access_missing` before anything is created and before `queue::claim`, store the refusal on the task, and refuse every project with several repositories with `several_repositories` first (`contracts/mcp-tools.md`). T015's gate and stored-refusal tests pass
- [x] T023 [US2] Placement by author (FR-022): when the project has no author, `crates/micold-daemon/src/orchestrator/start_flow.rs` and `crates/micold-daemon/src/orchestrator/link_start.rs` hand `start_unit` only candidates with `git_author`, so its order, room and next-candidate loop stay unchanged and `no_capacity` keeps its meaning; an older daemon counts as having none. T018's placement cases pass
- [x] T024 [US2] `start_capacity` with an optional `project` argument: the tool definition in `crates/micold-core/src/mcp/tools.rs`, the call routed to the orchestrator in `crates/micold-daemon/src/mcp/tools.rs`; `admit` is the verdict of the same decision `start_task` takes; with no eligible daemon the author is `not_verified` and `reason` is the placement's. T017 passes
- [x] T025 [US5] The hand-over's audit actor (FR-016): `token.handed` names the token, the project and the actor `coordinator:<id>` for a start (`orchestrator` for a re-hold), in `crates/micold-daemon/src/orchestrator/directory.rs`, `crates/micold-daemon/src/orchestrator/projects.rs` and `crates/micold-daemon/src/orchestrator/link_start.rs`; no value in the entry. T003 and T014's actor assertions and T018's actor case pass
- [x] T026 [US2] Configure a token and an author in the existing tests that start workers (plan risk 5), so the refusal does not break them: `crates/micold-e2e/tests/coordinator/harness.rs` and the `crates/micold-e2e/tests/coordinator` suite (`ready_on_both` in `rig.rs`). The Playwright stack specs that also started workers were removed by #2827
- [x] T027 [US2] The board's reason (FR-018): `apps/client/src/features/coordinators/BoardItem.tsx` shows `TaskRow.start_refusal` in the user's language with a link to the project's settings, and for a missing author also the daemon configuration's user-guide page (`apps/client/src/platform/docs.ts`); new dotted keys in `apps/client/src/i18n/en.json` and `apps/client/src/i18n/pl.json`; no inline text. T019 passes
- [x] T028 [US2] User guide for M1 (FR-019, Constitution VII): `docs/user-guide/coordinators.md` (which sessions get GitHub access and an author, what an `access_missing` refusal means, `start_capacity` with a project, and that until M2 merges a project with several repositories is refused `several_repositories`, which takes away starts that work today without access), `docs/user-guide/daemon-configuration.md` (the daemon's author and that placement prefers daemons that have one) and `docs/user-guide/projects.md` (token and author settings, and that a fine-grained token's `permissions` can describe the user's role and not the token's scope, so a read-only one may pass the check). No new page, so `docs/SUMMARY.md` is unchanged
- [x] T029 [US1] Close the milestone: run the cheap checks (`scripts/autopilot/scoped-gate.sh`, the targeted Jest tests of T019 with `npm test` in `apps/client`, and `npm run typecheck` there; CI on the PR is the full gate), confirm the `access` kind suite is green with T003, T013 and T014, label the PR `run-e2e`, and confirm the `access` shard and the `tokens` shard (the `coordinator` suite is affected by T026) are green in CI; record the red runs of T003, T013 and T014 and the green run in the ledger. Quickstart §B steps 1 to 4 and the visual pass of the refused board item (light and dark, English and Polish, three browsers) are the close unit's, with the Playwright spec of T019 standing in on each PR

**Checkpoint**: M1 is on `main`: one-repository workers have access or are refused with the reason.

---

## Phase 4: User Stories 1, 3 and 5, several repositories, separation and secrecy (Priority: P1) (M2)

**Precondition**: before T030, the owner confirms D10, D11 and D14 and the wording of FR-003, FR-017, FR-020 and SC-005 in `spec.md` is amended to match the deviations of plan risks 2, 3 and 6 (FR-003 against a hostile agent of the same user, FR-017 "before it is stored", FR-020 "including after a worker printed it"). If the owner declines, M2 is re-planned and not started. M1 does not depend on it.

**Goal**: A worker over several repositories gets each repository's own token; no session can use another project's token; no record shows a token's value.

**Independent test**: `MICOLD_E2E_SUITES=access scripts/e2e-kind.sh`: the several-repository, separation and secrecy tests pass; they fail on the code of M1.

### Tests first

- [x] T030 [P] [US5] Core unit tests, seen red, in `crates/micold-core/src/secret_mask.rs` (a `#[cfg(test)] mod`; this task also adds `pub mod secret_mask;` in `crates/micold-core/src/lib.rs` and an empty file, so the tests compile and fail by assertion): overlapping values, values of the same length, a replaced value kept while the session is listed, matches overwritten with the same number of `*` so offsets stay valid
- [x] T031 [US1] Kind tests in `crates/micold-e2e/tests/access/repos.rs`, recorded red on M1's code: a project with two repositories, each push with its own token and `gh` with that repository's; again after a restart of the daemon; the M1 test that refuses several repositories (T013 d) is replaced by this one. Before its red run, `crates/micold-e2e/src/fake_github.rs` gains a per-repository token binding for git and REST: a `fake-good*` token can be bound to named repositories (an admin call like the existing seeding ones), and a bound token is refused on any other repository (git 401, REST 404); unbound tokens keep working everywhere, so existing suites are unchanged (research R11: isolation tests need it; today `git_authorised` checks only the `fake-good` prefix). A unit test of the binding in `fake_github.rs` comes first
- [x] T032 [US5] Kind tests in `crates/micold-e2e/tests/access/secrecy.rs`, recorded red: two projects on one daemon, each using its own token and the other's socket denied; a search of transcript, ledger, audit log and logs for the token after it was put in a prompt, in a worker's `report_done`, and after the worker's shell printed it with `gh auth token`; recorded tool-output lines holding the token written to the session's transcript and to a subagent's file beside it, the daemon restarted, both masked. Plan risk 6 says what this does not prove for a tool the model runs
- [x] T033 [US1] Daemon tests in `crates/micold-daemon/tests/orchestrator/workspace_access.rs`, seen red: the access project and the holds. The access project of an order (R5) during a start and derived from the stored unit afterwards, `rehold_locations` and `rehold_project` using it; `WorkspaceProvision.access` and `WorkspaceHold` (a hold for a unit the daemon does not have is `NotFound` and holds nothing; the restart order is location orders, workspace holds, then the project list); a project with several repositories where one has no usable token is refused `access_missing` naming that repository; a token replaced or removed while a worker runs reaches the workspace's grants by token name; the hooks' deny plan is rebuilt from `WorkspaceHold`'s worktrees; a re-hold writes `token.handed` with actor `orchestrator`
- [x] T034 [US1] Daemon tests in `crates/micold-daemon/tests/orchestrator/workspace_socket.rs`, seen red: the task socket's requests. `get` with one grant, `get host/owner/name` with several, a bare `get` with several refused naming the repository, the host compared without case, a trailing `.git` ignored
- [x] T035 [US5] Daemon tests in `crates/micold-daemon/tests/orchestrator/workspace_peers.rs`, seen red: peers and `session-exec`. A descendant of a bound session, a registered git child, any other peer gets `error this session has no access to that task`; a double-forked `git` and `gh` get their own session's token, once in a terminal session and once in a structured one; a missing CLI still gives today's spawn error
- [x] T036 [US5] Daemon tests in `crates/micold-daemon/tests/secret_mask.rs`, seen red: the in-place scrub of the transcript under a concurrent append; of a subagent's file on `SubagentStop`; at turn end and before a resume; never of a path outside the CLI's configuration directory (a reported path is used only when it resolves to a regular file inside it); structured events masked before they enter the stream and so before they are saved; the saved terminal history snapshot masked; the arguments of every `CoordinatorCall` and every audit detail masked against all stored token values; the audit entry `token.handed` names token and project and holds no value

### Implementation

- [x] T037 [US5] Trial of the `PostToolUse` hook that replaces a tool's output (R10, first task of that work): a throwaway probe against the installed CLI, not committed as code. Write the result into `specs/2816-session-github-access/research.md` R10 and its Unverified list. If the CLI supports it for every tool and writes the replaced text, add a failing case for it to `crates/micold-daemon/tests/secret_mask.rs` first, then implement the hook in `crates/micold-daemon/src/hooks.rs` as part of T044; if not, no code and no test
- [x] T038 [US1] Link types: `WorkspaceAccess` (`task_id`, `git_identity`, `grants`) and `RepositoryGrant` (`repository` as `host/owner/name`, `token: Option<HandedToken>`, `Debug` redacted through `SecretToken`) in `crates/micold-core/src/work_order.rs`; optional `access` on `ClientMsg::WorkspaceProvision` and the new `ClientMsg::WorkspaceHold` (`req`, `unit`, `session`, `worktrees`, `harness`, `access`) in `crates/micold-core/src/protocol/messages.rs` and `crates/micold-core/src/protocol/routing.rs`; the capability `workspace-access/1`; raise `PROTOCOL_VERSION` in `crates/micold-core/src/protocol/version.rs`
- [x] T039 [US1] The access project of an order (R5): derive it from the stored unit (`UnitRecord`'s project, `UnitWorkspace.sources`, the unit's daemon and session) in `crates/micold-daemon/src/orchestrator/directory.rs`, `crates/micold-daemon/src/orchestrator/projects.rs` and `crates/micold-daemon/src/orchestrator/link.rs`; `provision_workspace_of` sends the order; `rehold_locations` and `rehold_project` use the derivation; send `WorkspaceHold` after a restart. Remove the `several_repositories` refusal, its row and the assertions on it in T013 (d) and T015 (T031 replaces them). Remove it from `crates/micold-daemon/src/orchestrator/coordinator_calls.rs`, `crates/micold-daemon/src/orchestrator/queue.rs`, `crates/micold-core/src/mcp/errors.rs` and `start_capacity`; `access_missing` now names the repository without access
- [x] T040 [US1] Daemon side of the grants: hold them before the session is created or resumed, handle `WorkspaceHold` (rebuild the directory arguments and the hooks' workspace deny plan from its worktrees) in `crates/micold-daemon/src/state.rs` and `crates/micold-daemon/src/server.rs`; a token change or removal reaches a workspace's grants by token name, as it reaches a location's today (`crates/micold-daemon/src/task_tokens.rs`). If T031's restart case shows that a session at a workspace root does not resume by itself after a daemon restart (research, Unverified), make it resume here
- [x] T041 [US1] The task socket's repository request: `get <host>/<owner>/<name>` in `crates/micold-daemon/src/task_tokens.rs`; the credential helper sends git's `path` (`crates/micold-daemon/src/credential_config.rs`, `crates/micold-daemon/src/git_credential.rs`, `credential.<base>.useHttpPath=true`); the `gh` shim sends the origin of `$PWD` (`crates/micold-daemon/src/gh_shim.rs`); a task with several grants refuses a bare `get` and says to run in a repository's directory; the author variables are the project's
- [x] T042 [US5] The peer check (FR-003, R7): `SO_PEERCRED` pid, walk `/proc/<pid>/stat` parents to a registered session root, answer only when that session is bound to the task; register the daemon's own git children by pid; deny anything else naming no token; in `crates/micold-daemon/src/task_tokens.rs` (`serve`) and `crates/micold-daemon/src/state.rs`
- [x] T043 [US5] The `session-exec` wrapper (R7): `crates/micold-daemon/src/session_exec.rs` sets `PR_SET_CHILD_SUBREAPER` and execs the command; dispatched in `crates/micold-daemon/src/main.rs` like `git-credential`; both spawn sites start the session through it (`PtySession::spawn_answering` in `crates/micold-daemon/src/supervisor.rs`, `StructuredSession::spawn` in `crates/micold-daemon/src/structured.rs`), resolving the command in the session's `PATH` before the spawn so a missing CLI still gives today's error; the wrapper's path is a setting of the state, as `relay_exe` is. Check with Claude Code that the adopted children are collected; if zombies pile up the wrapper stays as the parent and collects them. T035 passes
- [x] T044 [US5] `SecretMask` in `crates/micold-core/src/secret_mask.rs` (T030 passes) and its use at the daemon's three places: structured events before the stream (`crates/micold-daemon/src/state.rs`, `crates/micold-daemon/src/structured.rs`), the terminal history snapshot before it is written (`crates/micold-daemon/src/history.rs`), and every file Claude Code stores for the session scrubbed in place (`crates/micold-daemon/src/hooks.rs`: on `SubagentStop`, after each turn, at session end and before a resume); the daemon keeps each handed value, replaced ones included, in memory while the session is listed
- [x] T045 [US5] The orchestrator's place of the mask: the arguments of every `CoordinatorCall` (messages, plans, task briefs, issue drafts) and every audit detail masked against all stored token values, in `crates/micold-daemon/src/orchestrator/coordinator_calls.rs` and the audit writer. T036 passes
- [x] T046 [US5] User guide for secrecy and separation (FR-019, FR-017, Constitution VII): `docs/user-guide/coordinators.md` and `docs/user-guide/daemon-configuration.md` list the sessions with access and drop the `several_repositories` note; the remaining risks stated in the guide: a hostile process of the same user can read another's memory or environment and `gh`'s `GH_TOKEN` while it runs (R7); the CLI's own transcript holds the plain value until the turn ends and after it when the daemon stops mid-turn, for good if the session never resumes or the token was replaced; Codex, Copilot, Pi and OpenCode stores are not scrubbed; a value the agent encodes, splits or writes to a file is not caught

---

## Phase 5: User Story 4, coordinators read and file issues (Priority: P2) (M2)

**Goal**: A coordinator reads an issue by number and files one after the user allowed its session to write there, with no token in its session; its own commits have the runtime's fixed author.

**Independent test**: the `issues` tests of the `access` suite; they fail on the code before this phase.

### Tests first

- [x] T047 [US4] Kind tests in `crates/micold-e2e/tests/access/issues.rs`, recorded red: read an issue; the first write asks: file with decline, no answer and allow; the session's second write needs no prompt; another repository and another coordinator session still ask (D29); an unselected project; the commit author in the state area is the runtime's fixed author whatever the projects' authors; the audit log has `issue.created` with the coordinator as actor; the coordinator's daemon restarts, its next commit has the fixed author and it reads and files an issue again
- [x] T048 [US4] Daemon tests in `crates/micold-daemon/tests/orchestrator/issues.rs`, seen red: `get_issue` and `create_issue` for each outcome of `contracts/mcp-tools.md`; the refusals (`project_not_assigned`, `invalid_argument` and `unknown_repository` listing the project's repositories, `access_missing`) come before any request to GitHub and before any prompt; `github_unavailable` for a read with no answer; no request reaches GitHub before an allow; a changed draft asks again; after an allow the session's next write to the repository asks nothing, also with the orchestrator's store opened anew, while another repository, another coordinator and a new session of the same one ask; a decline approves nothing; a pull request's number is `not_found`; GitHub with no answer gives `issue_unknown` and is not repeated, and the same draft then asks although the session is approved; the audit entries `issue.created` and `issue.unknown` name token, project, repository and number and hold no value; sessions in a state area get `GIT_AUTHOR_*` and `GIT_COMMITTER_*` from `state_area::AUTHOR` on every spawn
- [x] T057 [US4] Kind tests in `crates/micold-e2e/tests/access/issues.rs`, recorded red with T047: list the project's issues and search them; read an issue with its comments; comment as a session's first write with decline, no answer and allow, nothing on GitHub before the allow; comment under the approval of an earlier filing with no prompt; an unselected project; the audit log has `issue.commented` with the coordinator as actor; after the coordinator's daemon restarted, list and comment again. The fake GitHub answers scripted and filed issues on REST and in its issue list and search; unit tests of that in `crates/micold-e2e/src/fake_github.rs` come first
- [x] T058 [US4] Daemon tests in `crates/micold-daemon/tests/orchestrator/issues.rs`, seen red with T048: `list_issues` with and without `search`, cut short (`complete` false), and with no answer; `get_issue` with no comment, some, and more than 100 (the last 100, `comments_total`); `comment_on_issue` for each outcome of `contracts/mcp-tools.md`; the shared refusals for both, before any request and any prompt; a number that is no issue is `not_found` before any prompt; a changed comment asks again; an approval given for a filing covers a comment and the other way round; no answer is `issue_unknown` and the same comment then asks; the audit entry `issue.commented` names token, project, repository and number and holds no value; a worker is refused both
- [x] T049 [US4] Client tests, seen red: Jest tests: a new `apps/client/tests/coordinators/issueConfirmation.test.tsx` of the issue confirmation showing repository, title and body, of the comment confirmation showing repository, number, title and comment, that both say an allow also covers this session's later writes to that repository, and that a viewer cannot answer it; a new `apps/client/tests/i18n/issue-confirmation.test.ts` that every new dotted key exists in `apps/client/src/i18n/en.json` and `apps/client/src/i18n/pl.json`

### Implementation

- [x] T050 [US4] The fixed author for a session in a state area (R8, FR-005): set `GIT_AUTHOR_*` and `GIT_COMMITTER_*` from `state_area::AUTHOR` on every spawn in `crates/micold-daemon/src/state_area.rs` and the spawn path it uses; no order is involved, no project's author reaches it, and a missing project author never stops a coordinator from starting
- [x] T051 [US4] The tools in the core: `get_issue` and `create_issue` in `crates/micold-core/src/mcp/tools.rs` (`create_issue` joins `CONFIRMING_TOOLS`, which adds `confirmation_id`); rows `github_unavailable` and `issue_unknown` in `crates/micold-core/src/mcp/errors.rs`; the messages of `repository_of` in `crates/micold-daemon/src/orchestrator/pr_watch.rs` gain the list of the project's repositories
- [x] T052 [US4] `crates/micold-daemon/src/orchestrator/issues.rs`: authorize a coordinator for its selected projects only, resolve the repository, read an issue, check a draft, decide whether it asks (contract, *When a write asks the user*), file it with the project's token, and write the audit entries; the approvals and unknown drafts in migration `0030_issue_writes.sql` and a store beside `crates/micold-daemon/src/orchestrator/db/coordinator_runtime.rs`, with fixtures `v0030`; a worker is refused both tools
- [x] T059 [US4] `list_issues` and `comment_on_issue`: the tools and the row `github_refused` in `crates/micold-core/src/mcp/tools.rs` and `crates/micold-core/src/mcp/errors.rs`; in `crates/micold-daemon/src/orchestrator/issues.rs` the list through the read behind the web client's `list_issues` (shared, not copied), the comments of `get_issue`, and the comment with the project's token and its audit entry. T058 passes
- [x] T053 [US4] The confirmation: `ConfirmTarget::Issue { repository, title, body }` and `ConfirmTarget::IssueComment { repository, number, title, body }` in `crates/micold-daemon/src/mcp/confirm.rs` and `crates/micold-daemon/src/mcp/tools.rs` (the daemon asks the orchestrator to check the draft, opens the existing confirmation, and on an allow sends the confirmed draft), its client message in `crates/micold-core/src/client_api/messages.rs`, the 60 s and 10 minute rules and the viewer rule of #2349 unchanged; raise `PROTOCOL_VERSION` if the link changes; regenerate the client API types with `scripts/api-types.sh`
- [x] T054 [US4] The issue confirmation in the web client: the existing confirmation dialog shows an `Issue` target (repository, title, body) and an `IssueComment` target (repository, number, title, comment) and one line that an allow covers this session's later issues and comments on the repository, with new dotted keys in `apps/client/src/i18n/en.json` and `apps/client/src/i18n/pl.json`; no new widget. T049 passes
- [x] T060 [US4] User guide for the added tools (FR-019, Constitution VII), with T055: `docs/user-guide/coordinators.md` says how a coordinator lists, searches and comments, that one allow covers the coordinator session's later filings and comments on that repository and when it asks again, that comments are read as data, and the limits (open issues only, the last 100 comments)
- [x] T055 [US4] User guide for issues (FR-019, Constitution VII): `docs/user-guide/coordinators.md` documents `get_issue`, `create_issue`, the confirmation and its outcomes, that a coordinator has no token and commits in its state area as the runtime's fixed author; `docs/user-guide/projects.md` says which setting each tool needs
- [x] T056 [US4] Close the milestone: run the cheap checks (`scripts/autopilot/scoped-gate.sh`, the targeted Jest tests of T049 with `npm test` in `apps/client`, and `npm run typecheck` there; CI on the PR is the full gate), confirm the `access` suite is green, label the PR `run-e2e`, confirm the `access` suite is green in CI (main moved it from a shard of its own into `core`, #2852), and record the red runs of T031, T032, T047 and T057 and the green run in the ledger. Quickstart §B steps 5 to 8 are the close unit's

**Checkpoint**: M2 is on `main`: all five user stories hold.

---

## Phase 6: Polish and close (no milestone)

Changes no code, so the close unit does it in the close PR ([milestones rule 4](../../.claude/skills/speckit-autopilot/tasks/milestones.md)):

- Quickstart §A and §B results: §B steps 1 to 4 and the visual pass for M1, steps 5 to 8 for M2, and step 6 for SC-006 (a coordinator turns "add issue N to the queue" into a task with a matching title; it needs a model, so CI cannot show it).
- FR-021 (the close unit owns it): say plainly whether the observed bug (a worker with no `gh` login, push or git identity) is covered by an end-to-end test, naming the test (T003 and T013).
- Tick the tasks; record the owner's confirmation of D1 to D5 and D10 to D14 if given.

Done on 2026-12-24: the audit ([verification](tdd/verification.md)) and the quickstart results. FR-021: **the observed bug is covered end to end.** `access::worker::a_worker_commits_merges_pushes_and_uses_gh_with_no_setup` starts a worker with `start_task` and checks `gh`, a commit, a merge and a push; `access::refusal::a_users_session_starts_with_no_access_and_the_checks_fail_in_it` shows that the same checks fail without a token and an author; `access::refusal::a_start_with_no_token_or_no_author_is_refused_until_both_are_saved` shows the refusal. The close after M3, on 2026-12-24: the audit's findings 1 to 5 are closed by M3 ([After M3](tdd/verification.md#after-m3)) and the spec's status is Closed. The owner approved D10, D11, D14 (2026-12-23) and chose D29; D1 to D5, D12, D13 and D15 were never confirmed. SC-006 was not shown (quickstart Results).

---

## Phase 7: The confirmation on every page, and three test gaps (Priority: P2) (M3)

**Why**: the close audit found that the dialog of FR-007 shows on the overview only. On the coordinator's own page, where the user asks for the issue, and in Settings nothing shows, and the request ends after 11 minutes.

### Tests first

- [x] T061 [US4] Browser tests, seen red, in `apps/client/e2e/issue-confirmation.spec.ts`: a request that comes while the coordinator's page is open, and one while Settings is open, shows the dialog there and its answer counts; a request that is open while the user moves between the pages stays on screen, once; on the overview it shows once, as today; a viewer sees none on either page
- [x] T063 [US5] The gaps of the audit, each seen red with its mutant (F, H, I, N of `tdd/verification.md`): a value cut between two passes over a file, in `crates/micold-daemon/tests/secret_mask.rs`; comments beyond 1 MiB, the newest kept and `comments_total` right, and an unused draft in the last assertion of `an_allow_covers_…`, in `crates/micold-daemon/tests/orchestrator/issues.rs`; a limit on the wait of `a_terminal_that_hangs_up_tells_the_cli` in `crates/micold-daemon/tests/orchestrator/workspace_peers.rs`

### Implementation

- [x] T062 [US4] Show `ConfirmationHost` on every signed-in page: move it from `apps/client/src/features/shell/AppShell.tsx` to `apps/client/app/(app)/_layout.tsx`, inside the `AuthGate`. Check that the drawer, the shortcuts and an open dialog of another kind behave as before (a request shows over it, and what was typed there stays). This also covers the other agent requests (#2284). T061 passes
- [x] T064 [US4] User guide: `docs/user-guide/agent-tools.md` and `docs/user-guide/coordinators.md` say that the dialog shows on whichever page is open

**Checkpoint**: a user who asks a coordinator to file an issue confirms it without leaving its page.

---

## Dependencies and order

- Phase 1 first. T002 and T003 need T001's fake; T004 depends on T003's result.
- Phase 2 before Phase 3. Within it, T005 to T007 (tests; T007 after T006) first, then T008 to T012 (T011, a test, before T012).
- Phase 3: tests T013 to T019 first, then T020 to T028; T021 needs T008, T020 needs T012, T022 needs T020 and T021, T023 needs T009 and T010, T024 needs T021, T027 needs T012 and T020, T029 last.
- M2 depends on M1: T039 removes M1's `several_repositories`, T031 replaces T013 (d).
- Phase 4: tests T030 to T036 first; T038 before T039 to T041, which need T033 and T034; T041 needs T034, T042 and T043 need T035; T044 needs T030 and T037; T045 needs T036; T046 last of the phase.
- Phase 5 depends on Phase 4 only for the shared `PROTOCOL_VERSION` and mask (T044, T045): T050 to T055 touch none of Phase 4's behaviour, so if the owner prefers three PRs, T047 to T055 form a third milestone and T056 is split into two close tasks.
- Parallel: T005, T006 (disjoint files; T007 after T006); T030 beside the other Phase 4 tests that name other files.

## Implementation strategy

M1 first: T003 shows the failing run, the decision and the refusal give the board, `start_capacity` and placement, and the one-repository worker is proven by the kind suite. M2 then widens it to several repositories, separates sessions, masks, and adds the issue tools. Tasks inside a milestone are committed one by one with state in the ledger.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot). Two milestones were planned, not three (M3 was added by the close audit on 2026-12-24): the owner asked for fewer, larger milestones (milestones.md rules 9 and 11), and one milestone is one PR and one CI run. M1 has 29 tasks and M2 has 31, both over the feature flow's cap of about 15 tasks or 800 changed lines on purpose, and no task is larger than a day (tasks 1, 12 and 27 of the first cut were split for it); the plan's Complexity Tracking records the deviation. Each PR carries the `run-e2e` label.

### M1 — One-repository workers have access, or are refused with the reason 🎯 MVP

- **Tasks**: T001–T029
- **Owner decisions**: D1, D5 and D13 shape M1 and can be confirmed by the owner before it starts; M1 proceeds on the recommended answers (ledger decisions) unless the owner says otherwise
- **Deliverable**: a worker started by `start_task` over one repository passes `gh auth status`, commits as the project's author, merges and pushes; a start on a project with no usable token or author is refused `access_missing` before anything is created, naming every missing item, shown on the board in English and Polish and answered by `start_capacity` with a project; a project with no author is placed only on a daemon that has one; access survives a lost daemon; a project with several repositories is refused `several_repositories` until M2
- **Satisfies**: US1 acceptance scenarios 1, 2, 4; US2 acceptance scenarios 1–10; US3 acceptance scenarios 1, 2; US5 acceptance scenario 1 (audit actor); FR-001, FR-004, FR-008–FR-016, FR-018, FR-019, FR-020, FR-022; SC-001–SC-004
- **Verify**: `MICOLD_E2E_SUITES=access scripts/e2e-kind.sh` (or the PR's `access` shard) passes; T003, T013 and T014 were recorded red in the ledger before the code; `scripts/build-lock.sh cargo test -p micold-core` (the new access, placement and facts tests); quickstart §B steps 1–4 in the close PR
- **Depends on**: —
- **Tier**: full

### M2 — Several repositories, separation, secrecy and coordinator issues

- **Precondition**: the owner confirms D10, D11 and D14, and FR-003, FR-017, FR-020 and SC-005 are amended to match the deviations of plan risks 2, 3 and 6; else M2 is re-planned before T030
- **Tasks**: T030–T060 (T057 to T060 added on 2026-12-23, ledger D27)
- **Deliverable**: a worker over several repositories pushes to each with that repository's own token, also after a restart; a session cannot obtain another project's token; no transcript, ledger, audit log or log holds a token's value, also after a worker printed it (with the documented residual risks); a coordinator lists and searches issues, reads one with its comments, and files or comments once the user allowed its session to write to the repository, with no token in its session, and commits in its state area as the runtime's fixed author
- **Satisfies**: US1 acceptance scenario 3; US3 acceptance scenario 3; US4 acceptance scenarios 1–9; US5 acceptance scenarios 2–4; FR-002, FR-003, FR-005, FR-006, FR-007, FR-014, FR-015, FR-016, FR-017, FR-019, FR-020, FR-023, with the deviations of plan risks 2, 3 and 6 (FR-003, FR-017, FR-020); SC-005, SC-007
- **Verify**: `MICOLD_E2E_SUITES=access scripts/e2e-kind.sh` (or the PR's `core` shard, which runs that suite) passes; T031, T032, T047 and T057 were recorded red in the ledger before the code; `scripts/build-lock.sh cargo test -p micold-daemon secret_mask`; quickstart §B steps 5–8 in the close PR
- **Depends on**: M1
- **Tier**: full

### M3 — The confirmation on every page

- **Tasks**: T061–T064
- **Deliverable**: a user on the coordinator's page or in Settings sees and answers an agent's request there
- **Satisfies**: US4 acceptance scenarios 3, 4 and 8 on every page; FR-007
- **Verify**: `issue-confirmation.spec.ts` in the PR's three *web client e2e* jobs; `scripts/build-lock.sh cargo test -p micold-daemon --test secret_mask`
- **Depends on**: M2
- **Tier**: light
