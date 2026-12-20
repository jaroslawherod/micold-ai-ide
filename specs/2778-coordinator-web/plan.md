# Implementation Plan: Coordinator in the web client, end to end

**Branch**: `claude/project-thread-j4m55k` | **Date**: 2026-12-20 | **Spec**: [spec.md](spec.md)

**Input**: `specs/2778-coordinator-web/spec.md`, issue #2778 (epic #2286). Design only: no build
until jaro reviews this plan. Research: [research.md](research.md). Data:
[data-model.md](data-model.md). Contracts: [contracts/client-api.md](contracts/client-api.md),
[contracts/mcp-tools.md](contracts/mcp-tools.md). Run and verify: [quickstart.md](quickstart.md).

## Summary

The backlog (`specs/2286-coordinator/plan.md`) already built the coordinator's roles, creation,
runtime and pods. A user still cannot use one from the web client, and a coordinator cannot do real
work. The plan delivers M21 (registry and question inbox) with the minimal slices of M12b, M18, M24
and M6 it depends on, the task queue (FR-060..069), the PR monitors (FR-070..079), projects of
several repositories (FR-080..087) and the harness repository (FR-090..097) in **six milestones**,
each ending in an end-to-end test (FR-050):

1. Coordinators in the web client, and a project's repositories in the project settings.
2. The coordinator works in selected projects: project-less tools, placement, the workspace of one
   worktree per repository, tokens per repository, the harness precedence layer.
3. Durable questions, answers, done reports and events, with the user's answer path.
4. Children and the "Needs you" inbox in the web client, and the shell that tells the user.
5. The task queue: durable, ordered as a priority hint, started by the coordinator with `start_task`,
   told of free capacity by a `capacity_free` event; its page tab.
6. PR monitors: one per PR (project, repository, number), events, ready to close; the full journey.

Technical approach: reuse what exists (the snapshot and live feed, the session view, the link, the
unit store, the peer transport, the per-session `--settings` file of `crates/micold-daemon/src/hooks.rs`,
the orchestrator's GitHub reads and `TokenService` of #2126) and add pure, table-tested functions
(`choose_daemon`, `repository_label`, `workspace_layers`, `anchor_deny`, `child_state`,
`needsYouQuestions`, `coordinatorCauseKey`, `start_check`, `capacity_free_for`, `edge_check`,
`task_final_state`, `pr_transitions`, `ready_to_close`), five migrations (`0021` to `0025`), four client
request families, five feed row entities, **no runtime scheduler** (D13: the coordinator starts tasks,
research R18), one shared PR poller (R15), and a scripted-tool trigger in the e2e fake CLI. No new
dependency (research R11).

### Deviations from the backlog plan (recorded, spec Clarifications 13:22 and 14:41)

- **Plan decision 1** ("a worker does one task in one worktree") and **plan decision 3** of
  `specs/2286-coordinator/plan.md`, and M1b's one-session-per-worktree rule: a worker does one task in
  one **workspace**, a directory of one worktree per repository of its one project, with one session
  whose working directory is the workspace root (FR-016, FR-090). A project of one repository has a
  workspace that is that single worktree, so the built case is unchanged. Recorded here and in
  research R19; `docs/user-guide/coordinators.md` states it in M2.
- **Research R14's scheduler** (this feature's own earlier plan, D7) is withdrawn by D13: no runtime
  loop starts tasks (R18).
- **The settings merge** (D11, earlier FR-092/FR-093) is withdrawn by D15: no merge function, no
  `mcp_server_conflict` or `invalid_repository_settings` refusal (R17).

## Technical Context

**Language/Version**: Rust (stable, via mise; core crate `micold-core`, `micold-daemon` hosting the
orchestrator and the daemon); TypeScript 5 with React Native Web (Expo Router) for
`apps/client`; generated types in `packages/protocol`.

**Primary Dependencies**: existing only: serde, schemars, sqlx (any driver: SQLite, PostgreSQL),
tokio, tracing; client: React Native, zustand, Playwright, jest. Latest-version check: none added
(Constitution, Technology constraints); a unit that needs one records the checked version.

**Storage**: orchestrator SQL store (SQLite default on the volume, PostgreSQL optional); migrations in
`crates/micold-daemon/migrations/{sqlite,postgres}/`: `0021_project_repositories.sql` (M1),
`0022_units_workspace_reservations.sql` (M2), `0023_coordinator_messages.sql` (M3),
`0024_queue_tasks.sql` (M5), `0025_pr_monitors.sql` (M6); never edit a shipped migration.

**Testing**: `cargo test -p micold-core` for pure functions; `crates/micold-daemon/tests/orchestrator/`
for store, migration and ws; `crates/micold-e2e` on kind for runtime; jest under `apps/client/tests`;
Playwright stack e2e under `apps/client/e2e/stack` in Chromium, Firefox and WebKit; the existing axe,
pseudo-locale, RTL, screenshot specs under `apps/client/e2e`.

**Target Platform**: orchestrator and daemons: Linux pods; client: Chromium, Firefox, Safari.

**Project Type**: web application plus Rust services (existing workspace).

**Performance Goals**: a child state change shows in under 5 s on the local stack (SC-002, by the
feed, no timer); a first child within 60 s of the user's own time (SC-001); reservation bound 120 s
(SC-006); a repository change in a second window within 5 s (SC-014).

**Constraints**: no daemon, pod or node named in any rendered string or new answer (FR-007, FR-013,
SC-004); no polling timer for coordinator data in the client (FR-041); no coordinator polls the queue
(FR-062); question, answer and brief bodies at most 16 KiB; at most 200 children per page, 200
unfinished tasks per queue.

**Scale/Scope**: tens of coordinators per tenant, a few hundred units each, a handful of repositories
per project.

## Constitution Check

*Re-checked after Phase 1 design (repositories, harness and `start_task` amendment).*

- [x] **I. Test-First**: each milestone's task list starts with its failing e2e (the Gate column) and
  its failing pure-function table tests; code follows. A fake stands in for the model only (research
  R2); the tool server, orchestrator, store, link and the real CLI's permission, hook and skill
  machinery (SC-015) are real.
- [x] **II. Multi-Session**: messages, tasks and monitors are keyed by coordinator; two coordinators
  share nothing but capacity (first `start_task` wins, FR-062); sessions stay addressable by id; all
  state is in the orchestrator store and survives restarts.
- [x] **III. Worktree**: a worker's workspace is a directory of worktrees created through
  `create_worktree`'s flow, all or nothing (FR-012); the runtime-owned files at a multi-repository
  workspace root sit outside every worktree, are never committed and never read back (FR-092, R17).
  The one-session-per-workspace rule is a recorded deviation (above), not a violation of III: every
  repository is still edited only in its own worktree.
- [x] **IV. Kubernetes, user-owned data**: nothing new runs; placement chooses among the cluster's
  daemon pods; tables are in the orchestrator's SQLite or PostgreSQL; no outside service.
- [x] **V. TypeScript + RN, Rust core**: every new answer is a Rust type generated to TypeScript;
  every string is an i18n key; states and refusals are enums.
- [x] **VI. Browsers**: Playwright specs run on all three engines of `playwright.stack.config.ts`.
- [x] **VII. Documentation**: each milestone updates `docs/user-guide/coordinators.md`,
  `docs/user-guide/web-client.md`, `docs/user-guide/agent-tools.md` and, from M1,
  `docs/user-guide/projects.md` (repositories, harness, warnings; added to `docs/SUMMARY.md` if new).
- [x] **VIII. Reusable UI**: composed from the shared components of research R9; the repository row
  and warning list are feature-local compositions in `apps/client/src/features/settings/`.

## Project Structure

### Documentation (this feature)

```text
specs/2778-coordinator-web/
├── spec.md
├── plan.md  research.md  data-model.md  quickstart.md
├── contracts/{client-api.md,mcp-tools.md}
├── checklists/
└── tasks.md            # the tasks unit
```

### Source code (new files marked NEW)

```text
crates/micold-core/src/
├── client_api/{messages.rs,classify.rs}     # new requests, rows, refusals, classes
├── orchestrator/
│   ├── repository.rs     NEW  # Repository, repository_label (suffix on clash), url check (M1)
│   ├── placement.rs      NEW  # choose_daemon over per-repository reachability (M1, flow in M2)
│   ├── workspace.rs      NEW  # WorkspacePlan, workspace_layers, anchor_deny, skill clash, warnings (M2)
│   ├── child_state.rs    NEW  # the six-state derivation (M3)
│   ├── message.rs        NEW  # message kinds incl. `event`, ids, store trait, in-memory impl (M3)
│   ├── queue.rs          NEW  # TaskState, start_check, capacity_free_for, edge_check, task_final_state (M5)
│   ├── pr_monitor.rs     NEW  # PrRecord, pr_transitions, ready_to_close (M6)
│   └── unit.rs                # session_id, workspace (repositories, harness) on the record
└── mcp/{errors.rs,policy.rs,peer.rs}        # rows, RoleRows, redaction of daemon names

crates/micold-daemon/
├── migrations/{sqlite,postgres}/0021_project_repositories.sql          NEW (M1)
├── migrations/{sqlite,postgres}/0022_units_workspace_reservations.sql  NEW (M2)
├── migrations/{sqlite,postgres}/0023_coordinator_messages.sql          NEW (M3)
├── migrations/{sqlite,postgres}/0024_queue_tasks.sql                   NEW (M5)
├── migrations/{sqlite,postgres}/0025_pr_monitors.sql                   NEW (M6)
├── src/orchestrator/
│   ├── db/projects.rs           # repositories, harness, per-repository placements (M1)
│   ├── tokens.rs                # TokenService: resolve per repository (M2, FR-082)
│   ├── coordinator_runtime.rs   # optional daemon: choose (M1)
│   ├── start_flow.rs     NEW    # reserve, workspace (all or nothing), start, confirm, retry (M2)
│   ├── workspace_warnings.rs NEW # record and list FR-095 warnings (M2)
│   ├── coordinator_calls.rs NEW # CoordinatorCall: authorize, resolve unit, forward (M2)
│   ├── messages.rs       NEW    # question/answer/done/event service, pointers (M3)
│   ├── queue.rs          NEW    # queue service, start_task, capacity_free emitter (M5)
│   ├── pr_watch.rs       NEW    # monitor service and the shared poller (M6)
│   ├── db/{messages,queue,pr_monitors}.rs NEW
│   ├── github_api.rs            # HttpGh::explain maps token refusals (built, reused)
│   └── ws.rs, feed.rs, directory.rs   # requests, feed rows, record_unit
├── src/hooks.rs                 # per-session --settings file gains anchored denies (M2)
├── src/workspace_root.rs NEW    # daemon side: lay out root, copy harness files (M2)
└── src/mcp/{tools.rs,server.rs} # coordinator role routing, messaging, queue and PR tools

apps/client/
├── src/features/coordinators/   NEW   # store, list, CoordinatorPage, NewCoordinatorDialog,
│                                      # ChatPane, ChildrenPane, InboxPane, QueuePane (M5), PrChip (M6)
├── src/features/settings/ProjectRepositories.tsx NEW  # list, add, remove, make harness, warnings (M1)
├── src/features/{sidebar,attention,overview,navigation,shell}/
├── src/i18n/{en.json,pl.json}
└── e2e/stack/{coordinators,project-repositories,coordinator-worker,coordinator-harness,
               coordinator-children,coordinator-queue,coordinator-prs,coordinator-journey}.spec.ts  NEW
    + fake-cli/claude (@tool trigger)

packages/protocol/src/{api.ts,types.ts,mock/,real/,generated/}
crates/micold-e2e/
├── Cargo.toml                    # M2: `[[test]] name = "coordinator" path = "tests/coordinator/main.rs"`
│                                 # (the crate has `autotests = false`: a suite needs this entry)
├── tests/coordinator/main.rs NEW # M2 `mod tools;`; M3 `mod messages;`; M5 `mod queue;`; M6 `mod prs;`
├── tests/coordinator/{tools,messages,queue,prs}.rs NEW
└── src/fake_github.rs            # M6: scripted PR state endpoint (R15)
scripts/e2e-kind.sh               # M2: `coordinator` added to `KNOWN_SUITES`
docs/user-guide/{coordinators.md,web-client.md,agent-tools.md,projects.md}
.claude/skills/coordinator/SKILL.md   # M6: names the new tools (start_task, capacity_free, PR tools)
```

**Structure Decision**: existing web-application-plus-services layout; the new client code is one
feature directory plus one settings page, the new Rust is split along the core (pure) and daemon (I/O)
line.

## Design decisions (amendment)

**Repositories (R16, FR-080..087).** Migration `0021_project_repositories.sql` adds
`project_repositories (tenant_id, project, id, label, url NULL, default_branch NULL, added_seq,
harness BOOLEAN)` and a `repository` column on `project_placements`. It copies each registry row's
`repository_url` and `default_branch` into one repository with `harness = true` and sets every
placement's `repository` to it (FR-081, FR-097); `project_registry.repository_url` and
`default_branch` stay as written and are no longer read. A registry row with no URL (built: a project
known by its placement path only) gets one repository with `url NULL` and the label of the identity, so
no project has zero. **Recorded deviation (R16):** such a repository is reachable only through an
existing placement that holds it (it cannot be cloned) and resolves no token, so a daemon without that
placement is not eligible for it; `choose_daemon`'s table test has this case. Two projects that share one URL each get their own row (no uniqueness across
projects on migration; `repository_in_use` is checked only by `AddProjectRepository`). The migration is
`INSERT ... SELECT ... WHERE NOT EXISTS`, so a second run changes nothing; a store test runs it twice on
both dialects. Requests `AddProjectRepository`, `RemoveProjectRepository`, `SetProjectHarness` are
class `Write` with the permission of the built project-settings change (viewer `forbidden`); refusals
`invalid_repository_url`, `duplicate_repository`, `repository_in_use`, `unknown_repository`,
`last_repository`, `harness_repository`, `unknown_project`. Each change answers the whole registry
(`project_registry`) and is an `Upsert` of a `ProjectRepositories { id: <identity>, repositories }`
feed row (snapshot list `project_repositories`), so every window sees it (FR-041). Recorded deviation
(M1, contracts/client-api.md): not the built project row, which is one per daemon placement while a
registry project may have none. Adding clones nothing.

**Placement and tokens per repository (FR-012, FR-082, FR-087).** `choose_daemon(candidates,
project_repositories, reach)` is pure: a daemon is eligible when healthy, at current version, with
start-gate headroom, and for **every** repository of the project it holds a placement or can clone it
with a token `TokenService::resolve(project, repository)` returns. `TokenService`
(`crates/micold-daemon/src/orchestrator/tokens.rs`) gains `resolve_for_repository`: the project's
explicit mapping wins for every repository; else the owner rule per repository owner; two tokens of one
owner and no mapping resolve none (#2126 FR-006). A repository with no usable token is unreachable,
and the `no_capacity` cause names the repository (never a daemon). The start flow
(`start_flow.rs`) creates the worktrees of every repository in label order; on the first failure it
deletes those made and retries the next candidate (all or nothing, SC-013). The worker's session gets
only the tokens of its stored repository set (FR-016).

**The workspace root and the harness (R17, FR-090..097).** No merge function exists. A pure
`workspace_layers(harness, others, managed) -> WorkspacePlan` computes, from the repositories' parsed
`.claude/settings.json` and `.mcp.json`, and their skill names:

| Layer | Source | What applies | How it is provided |
|---|---|---|---|
| 1 managed | project's Micold settings (FR-096) and role/project policy | everything it sets; nothing below loosens it | the daemon's per-session `--settings` file (`hooks.rs`, built) and policy |
| 1 (added) | each non-harness repository's path-anchored deny rules (FR-093) | deny only, rewritten under `./<label>/` | appended to the same `--settings` file's `permissions.deny`, so no harness allow can loosen them |
| 2 harness | harness `.claude/settings.json`, hooks, `.mcp.json`, root `CLAUDE.md`, `.claude/skills` | all of it, as inside the repository | copied by the daemon into the runtime-owned workspace root (`<root>/.claude/`, `<root>/.mcp.json`, `<root>/CLAUDE.md`) at creation; hook commands run with the harness worktree as working directory: each hook wrapped `cd <harness worktree> && CLAUDE_PROJECT_DIR=<harness worktree> <cmd>`, so relative paths and `$CLAUDE_PROJECT_DIR` resolve against the harness worktree, never a root copy; the hook's input still carries the workspace root as `cwd` (the session's working directory) |
| 3 others | `CLAUDE.md`, `.claude/skills` (on demand, nested discovery) | load when the worker works there | nothing to provide: they stay in their worktree |
| ignored | non-harness hooks, `.mcp.json`, allow, ask, env keys, deny without a path; files that do not parse | nothing | listed as warnings (FR-095) |

`anchor_deny(label, rule) -> Option<Rule>` rewrites a path rule (`Read(./secrets/**)` of `web` to
`Read(./web/secrets/**)`) and returns `None` for a rule with no path (a bare tool or `Bash(...)`), which
becomes an ignored item. A **skill name clash** hides the other repository's skill: the harness's copy
at the root is the one listed (the root is the session's own project, which the CLI ranks above nested
discovery, to be checked, below), and a warning names the skill and both repositories. For a
one-repository project the workspace is the worktree and the plan is empty (FR-090): the runtime adds
nothing. Table test cases: one repository; harness only; deny with path anchored; deny without path
ignored; harness allow vs anchored deny (deny holds); managed rule vs harness allow and harness hook;
skill clash; unparseable file; harness switched; harness hook wrapped with `cd` and
`CLAUDE_PROJECT_DIR` set to the harness worktree.

**Stored on the unit (FR-097).** The start flow reads the repository set, the harness and the
`WorkspacePlan`'s source map (which repository supplied what) once and stores them on the unit
(`units.workspace` JSON, migration 0022); a later harness change or repository edit does not change a
running worker. **Warnings (FR-095)** are recorded by `workspace_warnings.rs` at workspace creation into
`project_settings_warnings (tenant_id, project, key, text_key, args, last_seen)` keyed by the distinct
warning, newest first, and listed on the project settings page by `ListProjectWarnings`.

**Checks against the pinned CLI (Assumptions; first task of M2).** The CLI version is pinned by
`CLAUDE_CODE_VERSION` in `Dockerfile.orchestrator` and the daemon image. M2's first task writes three
failing harness probes in `coordinator-harness.spec.ts` with the real CLI permission and skill machinery
(no model): (a) nested `CLAUDE.md` and `.claude/skills` of a subdirectory load on demand, (b) a
subdirectory's `.claude/settings.json` and `.mcp.json` are not read, (c) a root skill and a nested skill
of the same name list the root one, and a `--settings` deny with a `./<label>/` path blocks only there.
If (c) fails, the fallback is to deny the clashing nested skill by its path through layer 1; if no
fallback holds, the unit escalates (the spec's FR-095 promise would change).

**Queue without a scheduler (R18, FR-060..069).** `start_task {task}` runs: pure `start_check(task,
tasks, selection)` (refusals `unknown_task`, `task_running`, `task_finished`, `task_blocked`,
`task_waiting`, `project_not_assigned` which also stores `blocked(project_unselected)`), then the claim
(conditional `queued` to `running`), then the same `start_flow.rs` a direct start uses; `no_capacity`
reverts the claim to `queued` with the cause naming the repository. **`capacity_free`** is one durable
`event` message per coordinator (FR-030, FR-037): woken by a unit ending, a start-gate change, a daemon
status change, a reservation released, and a coordinator turning `running`; pure
`capacity_free_for(coordinators, tasks)` returns the `running` coordinators with a startable queued task
(not waiting) and, for each, those tasks in queue order (id, title, project). It is stored with key
`capacity_free:<coordinator>:v<capacity version>` where `capacity version` is a per-tenant counter
(+1 per capacity transition, same transaction), and not stored while an earlier `capacity_free` of the
coordinator is undelivered (not acked): once per transition, coalesced. No daemon is named. A
coordinator not `running` gets none (FR-068). No timer, no sweep.

## Milestones

Each is one PR, merged before the next starts. "Gate" is the end-to-end test that would have caught
the milestone's regression; it is in the same PR, written and observed failing first.

| M | Name | Delivers | FR / US / SC | Gate (e2e) |
|---|---|---|---|---|
| M1 | Coordinators in the web client; a project's repositories | `ListCoordinators`, `Entity::Coordinator`; `CoordinatorView` daemon-free; `choose_daemon` (pure, per-repository reach) and `StartCoordinatorSession` with the daemon optional; sidebar section; New dialog (projects with repository count); page shell, header actions, chat; `coordinatorCauseKey`; migration 0021 (repositories, harness, placements per repository; both dialects; second run no-op); `AddProjectRepository`, `RemoveProjectRepository`, `SetProjectHarness`, `ListProjectWarnings` (empty until M2); `ProjectRepositories` settings page; en+pl; light and dark; pages in the axe, pseudo, RTL, screenshot specs | FR-001..007, 041..044, 080, 081, 083, 097 (requests, migration), 086; US1, US2, US7 (UI s2, s3), US12 s1..s7; SC-014 | Playwright `coordinators.spec.ts` (create, reload, `running`, chat echo, edit selection, remove, viewer read-only, refusal per code, composer disabled per state, start again from `failed`, recovered note, empty section, daemon scan) and `project-repositories.spec.ts` (add a second repository and remove it, reload, second window within 5 s, each typed refusal changes nothing, first added is harness, `SetProjectHarness` shows in two windows, removing the harness refused `harness_repository`, viewer sees no control); migration test on SQLite and PostgreSQL (one-repository projects, shared-URL pair kept, harness set, second run no-op) |
| M2 | The coordinator works in selected projects, in a workspace | project-less parent and `neighbourhood`; `project_not_assigned`; `CoordinatorCall` serving the seven tools, one project per worker; migration 0022 (`units.session_id`, `units.workspace`, `placement_reservations`, `project_settings_warnings`); start flow with workspace all or nothing, reservation, retry, `no_capacity` naming a repository; `TokenService` per repository; `workspace_layers`, `anchor_deny`, root provision (`workspace_root.rs`), anchored denies in the `--settings` file, warnings; daemon-name redaction; fake CLI `@tool`; `RoleRow`s; kind suite `coordinator` registered | FR-010..016, 082, 084, 085, 087, 090..097; US5 (s1..s9), US7 s1, US12 s8..s11; SC-006, SC-013 (workspace part), SC-015 | kind `coordinator` mod `tools`: two daemons, workers placed on both, retry, `no_capacity`, reservation timeout and restart clears rows, unselected project refused, selection change obeyed by the next call (US5 s3, US7 s1), other coordinator's unit and a worker caller refused, a three-repository project gives one workspace of three worktrees and tokens for those three and 0 others, one unreachable repository leaves 0 worktrees and a cause naming it; Playwright `coordinator-worker.spec.ts` (scripted `create_worktree` and `create_session`, no daemon in results) and `coordinator-harness.spec.ts` (SC-015 with the real CLI machinery: `web` deny blocks in `web` not `api`, `api` hook runs and `web`'s not, `api` MCP server only, skills per directory, clash lists the harness's and the settings page shows the warning, harness switched to `web` for a new worker reverses the hook, the `api` hook records its working directory and `$CLAUDE_PROJECT_DIR` (both the harness worktree) and the `cwd` of its input (the workspace root), managed rule not loosened, the three CLI probes) |
| M3 | Durable messages | migration 0023 `messages`, `message_state`; tools `ask_coordinator`, `report_done` (PR list `{project, repository, number}`), `read_inbox`, `answer_question`, `escalate_question`, `close_unit`; pointers; first answer wins; `ListQuestions`, `AnswerQuestion`, `DismissQuestion`, `Entity::Question`; `child_state`; cross-daemon delivery | FR-015, 025, 026, 030..039; US8; G5 | kind `coordinator` mod `messages`: ask, escalate, user answers over the client API, asker gets it once across resume and `/clear`, restart keeps and does not redeliver, `already_answered`, replay and `request_mismatch`, two-daemon ask and done, asker gone and removal, one pointer per batch, answer after done |
| M4 | Children, "Needs you" and the shell | `ListChildren`, `Entity::Child`; children pane (states, order, project chip with repository count, PR chips with repository label, transcript, breadcrumb, greyed rows); inbox; tabs on a phone; badge, status bar, Overview group, one notification per question | FR-020..024, 032, 040, 044, 086; US3, US4, US6, US9; G2 | Playwright `coordinator-children.spec.ts`: two children, states within 5 s with no timer, escalate and answer lands in the worker's transcript, coordinator-first answer refuses the user, coordinator `failed` sends a question to the user, asker gone and dismiss, `close_unit` greys a row, badge clears in two windows of one user |
| M5 | The task queue, started by the coordinator | migration 0024 `queue_tasks` (with `version`) and the tenant capacity counter; `queue.rs` (`start_check`, `capacity_free_for`, `edge_check`, `task_final_state`); tools `enqueue_task`, `list_queue`, `start_task`, `reorder_task`, `set_task_after`, `cancel_task`; `capacity_free` and `task_blocked` events; `ListQueue`, `ReorderQueueTask`, `CancelQueueTask`; `Entity::Task`; queue pane and tab | FR-060..069, 087; US10 s1..s13; SC-009, SC-010 | kind `coordinator` mod `queue`: gate N with more than N tasks, the coordinator's `start_task` starts at most N, the next refused `no_capacity` and left `queued`; a unit ends and one `capacity_free` arrives (tasks in queue order, no daemon), not a second while undelivered; stop the coordinator, enqueue, no `capacity_free` and nothing starts, start it again: `capacity_free` within 5 s; each refusal of `start_task`; two calls at once: one `task_running`; `after` and `task_waiting`; blocked twice gives two `task_blocked`; unreachable repository cause; restart keeps the queue, starts nothing; Playwright `coordinator-queue.spec.ts` (scripted enqueue and `start_task`, user reorders and cancels, reorder starts nothing, second window) |
| M6 | PR monitors and the journey | migration 0025 `pr_monitors` (key project, repository, number; `version`), `pr_monitor_units`; `pr_transitions`, `ready_to_close` per repository's latest linked PR; shared poller over the #2126 reads; tools `report_pr {repository?, number}`, `watch_pr {project, repository?, number}`, `list_prs`, `get_pr`; events; `ChildRow.ready_to_close`, `Entity::Pr`, `ListPrs`; PR chip and read-only view; fake GitHub; coordinator skill; journey | FR-070..079, 050, 051; US11; SC-001..008, SC-011, SC-012, SC-013 (PR part) | kind `coordinator` mod `prs` (fake GitHub counting reads): one monitor for two units, one message each, none over 10 minutes, head change with a second failure sends one new message each, ended worker session gives `asker gone` and the coordinator copy, restart does one reconcile read per PR and sends nothing, merge shows ready to close within 30 s, a three-repository unit is ready only when the latest PR of each is merged (a closed and replaced PR does not block), `not_in_unit` and `unknown_repository`, `unknown`, `no_token`/`rate_limited`/`no_token` gives three notices, `pr_watched_elsewhere`; Playwright `coordinator-prs.spec.ts` (process mode, no GitHub: scripted `report_pr`, chip with number, repository and `unknown`, no write control for owner and viewer, GitHub link when the record has a url) and `coordinator-journey.spec.ts`: create, goal, task, `start_task`, child, report PR, question, answer, done in under 60 s of user time |

Order and why: M1 is user-visible and needs no runtime change beyond list, an optional daemon and the
registry migration, which everything after it reads; M2 needs M1's repositories to build workspaces;
M3 before M4 so the UI is built on a stable wire; M5 needs the start flow (M2), `close_unit`, the
latest `done` and events (M3) and the page tabs (M4); M6 needs events (M3) and the child row (M4) and
not M5's code; M6 is last because the journey joins everything. Each milestone leaves main green: no
half-wired request, table or tool. Six is the cap (research R13): the repositories went into M1 (a
migration and a settings page, same reviewer as the web work) and the harness into M2 (it is part of
starting a worker), so no seventh milestone is needed.

### Per-milestone notes

- **M1.** First failing test opens the coordinator chat (R1 fallback if the area session is missing).
  `CoordinatorView.needs_you` is 0 until M3. The settings page lists warnings from M1 (empty until M2
  records any). `choose_daemon` is pure in M1 and first called by M2's start flow.
- **M2.** `CoordinatorCall` is the orchestrator's counterpart of `PeerServe` (R3, R4). `start_flow.rs`
  is the single start path for workers, coordinators and (M5) `start_task`. The 120 s reservation is a
  row; a restart deletes every row. The first task is the three CLI probes above; the second the
  `workspace_layers` table test. M2 is the largest milestone; it stays one PR because a workspace
  without its settings layer would start workers that a repository's deny rule does not protect
  (FR-093), so they cannot ship apart; the tasks unit records this under milestones.md rule 3.
- **M3.** A session end after a stored `done` leaves the unit `running` (FR-026); removal closes
  questions `asker gone` and units `done` (FR-036). A `done` carries a list of PRs `{project,
  repository, number}` (FR-030); M3 stores it, M6 links it.
- **M4.** The inbox lists every pending question, "needs you" first; a permission prompt shows only as
  `waiting_on_user`. Shell parts are pure selectors over the snapshot's `questions` plus one mount
  point each.
- **M5.** No scheduler (R18). The claim is a conditional update, so two `start_task` calls at once
  start one task (the later `task_running`). A boot step resets `running` tasks with no unit to
  `queued` or links the unit found by the task's worktree key; it starts nothing. Position is only a
  priority hint the coordinator reads (`list_queue`, `capacity_free`); no reorder starts a task. The
  first task confirms how the local stack's start gate is lowered for Playwright and records it in the
  ledger.
- **M6.** One poller (R15) reads each distinct open PR once per cycle with the token
  `TokenService` resolves for that repository; it runs only while a monitor is open. Events are stored
  with the monitor's new record in one transaction, keyed `<type>:<project>/<repository>#<number>:v<version>:<recipient>`.
  The coordinator skill names the queue, `start_task`, `capacity_free` and PR tools; the skill shrink
  stays M20.

## Requirement coverage

| Requirement | Where |
|---|---|
| FR-001, 002 | M1: `ListCoordinators`, `Entity::Coordinator`, `NewCoordinatorDialog` over `CreateCoordinator` |
| FR-003 | M1 section and state; M4 badge |
| FR-004, 005, 006 | M1 `CoordinatorPage`, header actions, `ChatPane` |
| FR-007 | M1 `coordinatorCauseKey` and scan test; the scan grows each milestone |
| FR-010, 011, 013, 014 | M2 `coordinator_calls.rs`, redaction |
| FR-012 | M1 `choose_daemon` (pure); M2 `start_flow.rs` (workspace all or nothing, reservation, retry) |
| FR-015 | M3 delivery over the link, kind two-daemon test |
| FR-016 | M2 workspace, `units.workspace`, tokens of the stored set only |
| FR-020..024 | M4 `ListChildren`, `ChildrenPane`, breadcrumb |
| FR-025, 026, 037 | M3 `child_state.rs` and unit rule; shown in M4 (ready to close in M6) |
| FR-030..039 | M3 migration 0023, services, tools, `AnswerQuestion`, classes |
| FR-040 | M4 `questionsToNotify`, triage, status bar |
| FR-041 | M1 onward: feed only; a jest test fails on timer loops in `features/coordinators` and `ProjectRepositories` |
| FR-042, 043 | every milestone: keys in both files, token colours, its pages in the matrix specs |
| FR-044 | research R9 list |
| FR-050, 051 | the Gate column; M6 journey |
| FR-060, 061, 063, 067, 068, 069 | M5 `queue.rs` (core and service), migration 0024 |
| FR-062 | M5 `start_task`, `start_check`, claim, `capacity_free_for` and the event (R18) |
| FR-064 | M5 coordinator tools and `RoleRow`s |
| FR-065 | M5 `ReorderQueueTask`, `CancelQueueTask` (reorder starts nothing) |
| FR-066 | M5 `QueuePane`, `Entity::Task` |
| FR-070, 072, 075, 077 | M6 `pr_watch.rs`, migration 0025, `not_in_unit`, `unknown_repository`, `pr_watched_elsewhere` |
| FR-071, 076, 079 | M6 `PrRecord`, `ready_to_close` per repository's latest linked PR, `Entity::Pr`, read-only view (`coordinator-prs.spec.ts`) |
| FR-073, 074 | M6 `pr_transitions`, worker and coordinator copies |
| FR-078 | M6 `ci: unknown` with reason; one notice per change of reason |
| FR-080, 081 | M1 migration 0021 and `repository.rs` (labels), both dialects, second run no-op |
| FR-082 | M2 `TokenService::resolve_for_repository` |
| FR-083 | M1 `ProjectRepositories`, three requests, refusals; warnings listed (M2 records them) |
| FR-084 | M2: stored set on the unit; M5 judges a task's set at `start_task`; M6 keeps a removed repository's monitors |
| FR-085 | M2 project facts carry repositories; M5 `list_queue` rows |
| FR-086 | M1 project chip with count; M4 child rows; M6 PR row names the repository |
| FR-087 | M2 `no_capacity` cause names the repository; M5 `start_task` of another task succeeds |
| FR-090..094 | M2 `workspace_layers`, `anchor_deny`, `workspace_root.rs`, the `--settings` file; table test and `coordinator-harness.spec.ts` |
| FR-095 | M2 `workspace_warnings.rs`; listed on M1's page |
| FR-096 | M2 managed layer from the project's Micold settings, unchanged |
| FR-097 | M1 `SetProjectHarness`, `harness_repository`, migration harness; M2 harness read once and stored on the unit |
| SC-001..008 | M6 journey and matrix; SC-004 scan from M1; SC-006 M2 |
| SC-009, SC-010 | M5 kind and Playwright |
| SC-011, SC-012 | M6 kind |
| SC-013 | M2 (workspace, tokens, all or nothing) and M6 (three monitors, ready to close) |
| SC-014 | M1 `project-repositories.spec.ts` plus migration test |
| SC-015 | M2 `coordinator-harness.spec.ts` plus `workspace_layers` table test |

## Test strategy

| Layer | Covers | Where |
|---|---|---|
| Core unit (table tests) | `choose_daemon` (every repository reachable, health, headroom, tie order, a NULL-URL repository reachable only by its placement), `repository_label` (suffix on clash), `workspace_layers` and `anchor_deny` (the cases above), `child_state`, message id and first-answer rules, redaction, policy rows, `start_check` (each refusal), `capacity_free_for` (not `running`: none; waiting tasks excluded; queue order), `edge_check`, `task_final_state`, `pr_transitions`, `ready_to_close` (latest PR per repository) | `micold-core` |
| Store and ws | migrations 0021..0025 on both dialects, 0021 twice, conditional first-answer, conditional claim, replayed event key, `capacity_free` not doubled while undelivered, restart, classes and viewer `forbidden`, FR-039 enumeration (no user-only request in the link or tools), start flow refusals and reservation timeout, `CoordinatorCall` as worker and as another coordinator | `crates/micold-daemon/tests/orchestrator` |
| Kind e2e | placement on two daemons, workspaces, tokens per repository, durable messages, queue with `start_task` and `capacity_free`, PR monitors against the fake GitHub | `crates/micold-e2e` suite `coordinator` |
| Client unit | `coordinatorCauseKey`, `needsYouQuestions`, `questionsToNotify`, child ordering, queue order, store from feed, no timers, mock API | `apps/client/tests` |
| Stack e2e (3 engines) | each page, harness with the real CLI machinery, journey, viewer, phone width | `apps/client/e2e/stack` |
| Existing matrix | axe light and dark, pseudo-locale, RTL, screenshots | `apps/client/e2e/{pseudo,rtl,screenshots}.spec.ts` |
| Quickstart B | visual pass in a real browser | [quickstart.md](quickstart.md) |

## Risks

- **Snapshot lacks the coordinator's area session** (R1): M1's first test and fallback.
- **Orchestrator-served tools change the trust boundary** (R4): `CoordinatorCall` authorizes by the
  caller's session and role on the link, never by an argument; tested as a worker and as another
  coordinator.
- **CLI behaviour the harness design relies on** (Assumptions): M2's first task probes the pinned
  version; a CLI upgrade re-runs `coordinator-harness.spec.ts` in CI, so a change is caught.
- **kind e2e cost**: one suite with a module per runtime milestone; one cluster run per milestone.
- **The PR poller and GitHub limits** (R15): reads scale with distinct PRs; a limit shows `unknown`
  and backs off to the reset time.
- **Capacity shared by coordinators**: first `start_task` wins and the other is refused `no_capacity`
  (FR-062); no fairness is promised.
- **Local stack has one daemon**: two-daemon behaviour is gated on kind.

## Complexity Tracking

| Violation | Why Needed | Simpler Alternative Rejected Because |
|---|---|---|
| Coordinator tools are served by the orchestrator (`CoordinatorCall`); one background loop for the PR poller (interval, only while monitors are open) | A project-less caller must reach units on any daemon without naming one (FR-013, FR-014); PR reads must be shared (FR-072) | Extending the daemon's peer relay keeps daemon-qualified refs (R3); an agent-side poll multiplies reads by agents |
| One session per multi-repository workspace (deviation from backlog plan decisions 1 and 3) | jaro's decision 13:22 and 14:41: one worker per task across the repositories of one project | A worker per repository (rejected by jaro: hand-offs through the coordinator for one change) |
| Runtime-owned files at a multi-repository workspace root | The CLI reads settings, hooks and `.mcp.json` only from its working directory (Assumptions), so the harness's must be at the root | A merge of every repository's settings (D11, withdrawn by D15: conflicts and loosened rules); starting inside the harness worktree (other repositories outside the session's project) |
