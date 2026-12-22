# Tasks: Coordinator in the web client, end to end

**Input**: `specs/2778-coordinator-web/` (spec.md, plan.md, research.md, data-model.md, contracts/, quickstart.md)

**Tests**: mandatory (Constitution I). In every milestone the failing e2e gate and the failing table tests come first; code follows.

**Documentation**: each milestone updates the user guide in the same PR (Constitution VII).

**Format**: `[ID] [P?] [Story] Description with path`, then `Verify:`. `[P]` = different files, no dependency, and no use of a type another task of the same milestone generates.

Phases are the order of work; the `## Milestones` section at the end says what ships. Six milestones, matching plan.md Milestones row for row.

## Phase 1: M1, coordinators in the web client; a project's repositories (US1, US2, US7 UI, US12 s1..s7) 🎯 MVP

- [x] T001 [US1] Write failing Playwright `apps/client/e2e/stack/coordinators.spec.ts` (fake CLI, local stack): create with project selection (projects shown with repository count), reload, state to `running`, chat echo (first test opens the chat, research R1), edit selection, remove, viewer read-only, daemon-name scan (FR-007, SC-004); New dialog refusal per code (duplicate name, empty name, no project: US1 s3) changes nothing; composer disabled while `not started` (owner and viewer) with the state in words (FR-006); `starting`, `recovering`, `failed` (with its cause), "Start again" from `failed` (FR-005, US2 s2) and the recovered-session note (US2 s3) in `apps/client/tests/coordinators/coordinatorPage.test.tsx` over the feed (recorded deviation, review B: those states come only from a dedicated pod, which the local stack has none of, so a failing fake CLI start is a refusal, never `failed`); empty section still offers "New coordinator" (FR-003). Verify: fails before T008-T014, passes after.
- [x] T002 [US12] Write failing Playwright `apps/client/e2e/stack/project-repositories.spec.ts`: add a second repository and remove it, reload, second window sees each change within 5 s (SC-014), each typed refusal (`invalid_repository_url`, `duplicate_repository`, `repository_in_use`, `unknown_repository`, `last_repository`, `harness_repository`) changes nothing, the first added is harness, `SetProjectHarness` shows in two windows, removing the harness refused, viewer sees no control (`forbidden`), warning list empty. Verify: fails before T015-T017.
- [x] T003 [P] [US1] Failing table tests for `choose_daemon` in `crates/micold-core/src/orchestrator/placement.rs`: every repository reachable by placement or token, health, version, headroom, tie order, one repository unreachable (cause names it, no daemon), a NULL-URL migrated repository reachable only by a daemon holding its placement (R16 deviation). Verify: `cargo test -p micold-core placement` red.
- [x] T004 [P] [US12] Failing table tests for `repository_label` (last segment, `.git` stripped, lower case, `-2`/`-3` on clash, never renumbered) and the URL check in `crates/micold-core/src/orchestrator/repository.rs`. Verify: `cargo test -p micold-core repository` red.
- [x] T005 [P] [US1] Failing client unit tests in `apps/client/tests/coordinators/`: `coordinatorCauseKey` (every `coordinator.pod.*` cause, no daemon text), composer state per runtime state, and the no `setInterval`/`setTimeout` guard over `features/coordinators` and `features/settings/ProjectRepositories.tsx` (FR-041). Verify: `jest coordinators` red.
- [x] T006 [US1] Failing reducer tests for `Entity::Coordinator` and the project row's `repositories` (`order.ts` LIST, `value.id` key, `applyChanges`) in `packages/protocol/tests/`. Verify: jest red.
- [x] T007 [P] [US12] Failing store test in `crates/micold-daemon/tests/orchestrator/project_repositories.rs`: migration 0021 on SQLite and PostgreSQL gives one repository per project with `harness = true`, a NULL-URL project gets one `url NULL` repository labelled by its identity, two projects sharing a URL both kept, placements get `repository`, second run changes nothing; each request's refusal and viewer `forbidden`; exactly one harness after every change. Verify: red on both dialects.
- [x] T008 [US1] `choose_daemon` (pure) in `crates/micold-core/src/orchestrator/placement.rs`; `Repository`, `repository_label`, URL check in `crates/micold-core/src/orchestrator/repository.rs`. Verify: T003, T004 green.
- [x] T009 [US1] `ListCoordinators`, `CoordinatorView` (daemon-free), `Entity::Coordinator`, `EntityRef::Coordinator(String)`; `AddProjectRepository`, `RemoveProjectRepository`, `SetProjectHarness`, `ListProjectWarnings`, the `project_registry` reply's `repositories`, `Entity::ProjectRepositories` (feed row keyed by project identity, recorded deviation in contracts/client-api.md), refusal codes and classes (`Write`, viewer `forbidden`) in `crates/micold-core/src/client_api/{messages.rs,classify.rs}`; regenerate `packages/protocol/src/generated/`. Verify: `mise run check`; generated diff committed.
- [x] T010 [US12] Migration `0021_project_repositories.sql` (sqlite and postgres, `INSERT ... SELECT ... WHERE NOT EXISTS`) and repositories, harness and per-repository placements in `crates/micold-daemon/src/orchestrator/db/projects.rs`; `RowChange` of a URL edits the harness repository. Verify: T007 green.
- [x] T011 [US1] Serve `ListCoordinators`, the repository requests and `ListProjectWarnings` (empty until M2); snapshot `coordinators`, snapshot `project_repositories`, feed upserts/removes of coordinators and `ProjectRepositories` rows in `crates/micold-daemon/src/orchestrator/{ws.rs,feed.rs}`. Verify: ws test in `crates/micold-daemon/tests/orchestrator/` for each request.
- [x] T012 [US2] Daemon optional in `StartCoordinatorSession`, chosen with `choose_daemon`, in `crates/micold-daemon/src/orchestrator/coordinator_runtime.rs`; publish the area session row if missing (R1). Verify: existing coordinator runtime tests green.
- [x] T013 [US1] `packages/protocol/src/{api.ts,types.ts,order.ts,mock/,real/}`: `listCoordinators`, repository requests, `applyChanges` for `Coordinator` and `ProjectRepositories` rows, mock. Verify: T006 green.
- [x] T014 [US1] Client store, `coordinatorCauseKey.ts`, sidebar "Coordinators" section, `NewCoordinatorDialog` (projects with repository count, typed refusals), `CoordinatorPage` shell, header actions (edit projects, start again, remove), `ChatPane` over `TranscriptView` with the composer states, empty Children and "Needs you" regions in `apps/client/src/features/{coordinators,sidebar}/`. Verify: T005 green; T001 green.
- [x] T015 [US12] `ProjectRepositories.tsx` (list with label, URL, harness mark; Add repository; remove with confirm; make harness; warnings list; viewer read only) in `apps/client/src/features/settings/`. Verify: T002 green.
- [x] T016 [US1] en and pl keys (dotted, plural forms for counts) in `apps/client/src/i18n/{en.json,pl.json}`; light and dark tokens; the new pages added to `apps/client/e2e/pseudo.spec.ts`, `apps/client/e2e/rtl.spec.ts`, `apps/client/e2e/screenshots.spec.ts` and the axe pass in both themes. Verify: those specs green.
- [x] T017 [US12] User guide: `docs/user-guide/{coordinators.md,web-client.md}` and new `docs/user-guide/projects.md` (repositories, harness) with its `docs/SUMMARY.md` entry. Verify: links resolve.
- [ ] T018 [US1] Run T001 and T002 green on three engines; the migration test on both dialects; quickstart section B visual pass. Verify: `mise run client-e2e-stack`.

## Phase 2: M2, the coordinator works in selected projects, in a workspace (US5, US7 s1, US12 s8..s11)

- [x] T019 [US5] Probe the pinned CLI (`CLAUDE_CODE_VERSION` in `Dockerfile.orchestrator` and the daemon image): write the three failing harness probes in `apps/client/e2e/stack/coordinator-harness.spec.ts` with the real CLI permission and skill machinery, no model: (a) nested `CLAUDE.md` and `.claude/skills` load on demand, (b) a subdirectory's `.claude/settings.json` and `.mcp.json` are not read, (c) a root skill shadows a nested one of the same name and a `--settings` deny under `./<label>/` blocks only there. Record the result in the ledger; on (c) failing use the plan fallback, on no fallback escalate. Verify: probes run; result recorded.
- [x] T020 [US5] Extend `coordinator-harness.spec.ts` with the failing SC-015 cases (plan M2 gate): `web` deny blocks in `web` not `api`, `api` hook runs and `web`'s does not, the `api` hook records its working directory and `$CLAUDE_PROJECT_DIR` (both the harness worktree) and the `cwd` of its input (the workspace root), `api` MCP server only, skills per directory, a clash lists the harness's skill and the settings page shows the warning, harness switched to `web` for a new worker reverses the hook while the running worker keeps `api` (FR-097), managed rule not loosened by a harness allow or hook. Verify: red before T028-T031.
- [x] T021 [US5] Register the kind suite: `[[test]] name = "coordinator" path = "tests/coordinator/main.rs"` in `crates/micold-e2e/Cargo.toml` (crate has `autotests = false`), `crates/micold-e2e/tests/coordinator/main.rs` with `mod tools;`, and `coordinator` in `KNOWN_SUITES` of `scripts/e2e-kind.sh`. Verify: `scripts/e2e-kind.sh coordinator` is accepted; `scripts/tests/*.test.sh` for e2e-kind green.
- [x] T022 [US5] Write failing kind e2e `crates/micold-e2e/tests/coordinator/tools.rs`: two daemons, workers placed on both, retry on a failing start, `no_capacity` with no candidate, unselected project refused `project_not_assigned`, selection change obeyed by the next call (US5 s3: deselect `a` while a worker runs, it finishes, a new worker in `a` refused; US7 s1: add `b`, a worker in `b` accepted), other coordinator's unit unreachable, a three-repository project gives one workspace of three worktrees and tokens for those three and 0 others, one unreachable repository leaves 0 worktrees and a cause naming it, no daemon names in results. Verify: red.
- [x] T023 [US5] Write failing Playwright `apps/client/e2e/stack/coordinator-worker.spec.ts` (scripted `create_worktree` and `create_session` in a selected project succeed, unselected refused, no daemon in results) and add the fake CLI `@tool <name> <json>` trigger in `apps/client/e2e/stack/fake-cli/claude`. Verify: red.
- [x] T024 [P] [US5] Failing table tests: project-less parent and `neighbourhood`, redaction of daemon names, `RoleRow`s in `crates/micold-core/src/mcp/{peer.rs,policy.rs,errors.rs}`. Verify: `mise run test-core` red.
- [x] T025 [P] [US5] Failing table tests for `workspace_layers` and `anchor_deny` in `crates/micold-core/src/orchestrator/workspace.rs`: one repository (empty plan), harness only, deny with path anchored, deny without path ignored, harness allow vs anchored deny (deny holds), managed rule vs harness allow and hook, skill clash (warning names skill and both repositories), unparseable file, harness switched, harness hook wrapped `cd <harness worktree> && CLAUDE_PROJECT_DIR=<harness worktree> <cmd>`. Verify: red.
- [x] T026 [US5] Failing store and service tests in `crates/micold-daemon/tests/orchestrator/start_flow.rs`, before the start flow: migration 0022 both dialects; `no_capacity` with no candidate (FR-012); reservation released and retried after 120 s (SC-006, clock injected); a restart deletes reservation rows; workspace all or nothing (first failure deletes made worktrees); `CoordinatorCall` made as a worker and as another coordinator refused; `TokenService::resolve_for_repository` (mapping wins, owner rule, ambiguity none, NULL-URL none). Verify: red.
- [x] T027 [US5] `workspace.rs` (`WorkspacePlan`, `workspace_layers`, `anchor_deny`, clash and warnings) in `crates/micold-core/src/orchestrator/`; `workspace` (repositories, harness, source map) and `session_id` on `crates/micold-core/src/orchestrator/unit.rs`. Verify: T025 green.
- [x] T028 [US5] Migration `0022_units_workspace_reservations.sql` (sqlite and postgres): `units.session_id`, `units.workspace`, `placement_reservations`, `project_settings_warnings`. Verify: T026 migration case green.
- [x] T029 [US5] `TokenService::resolve_for_repository` in `crates/micold-daemon/src/orchestrator/tokens.rs`; `start_flow.rs` (reserve, workspace in label order all or nothing, start, confirm, retry, `no_capacity` naming a repository; harness and plan read once and stored on the unit, FR-097) and `workspace_warnings.rs` (record at creation, list newest first) in `crates/micold-daemon/src/orchestrator/`. Verify: T026 green.
- [x] T030 [US5] Daemon side `crates/micold-daemon/src/workspace_root.rs` (lay out the root, copy the harness `.claude/`, `.mcp.json`, `CLAUDE.md`, skills; wrap each hook as in T025) and anchored denies appended to the per-session `--settings` file in `crates/micold-daemon/src/hooks.rs`; project Micold settings applied unchanged (FR-096). Verify: T020 green.
- [x] T031 [US5] `coordinator_calls.rs` `CoordinatorCall` (authorize by caller session and role, resolve unit, forward the seven tools by project-qualified ref, one project per worker) in `crates/micold-daemon/src/orchestrator/`; project-less parent, `neighbourhood`, `project_not_assigned`, redaction, role routing in `crates/micold-daemon/src/mcp/{tools.rs,server.rs}`; route coordinator and worker starts through `start_flow.rs` in `crates/micold-daemon/src/orchestrator/{coordinator_runtime.rs,directory.rs}`. Verify: T022, T023, T024 green.
- [x] T032 [US5] User guide: `docs/user-guide/{coordinators.md,agent-tools.md,projects.md}` (workspace, one session per workspace deviation, harness precedence, hook working directory, warnings). Verify: links resolve.
- [x] T033 [US5] Run T020, T022, T023 green; every new MCP code has an errors row. Verify: `mise run e2e-kind` suite `coordinator`; `mise run client-e2e-stack`.

## Phase 3: M3, durable messages (US8)

- [x] T034 [US8] Write failing kind e2e `crates/micold-e2e/tests/coordinator/messages.rs` (add `mod messages;` to `main.rs`): ask, escalate, user answers over the client API, asker gets it once across resume and `/clear`, restart keeps and does not redeliver, `already_answered`, replay and `request_mismatch`; two-daemon ask and done (FR-015); `asker gone` on a stopped asker and questions closed on coordinator removal (FR-036, US7 s2). Verify: red.
- [x] T035 [P] [US8] Failing table tests for `child_state` precedence and the unit-transition rule in `crates/micold-core/src/orchestrator/child_state.rs`. Verify: red.
- [x] T036 [P] [US8] Failing table tests in `crates/micold-core/src/orchestrator/message.rs`: ids, replay, first answer wins, one pointer per batch and none while one is outstanding (FR-035), done delivered once and an answer after done reaching the coordinator as a notice (FR-037), `done` PR list `{project, repository, number}`. Verify: red.
- [x] T037 [P] [US8] Failing store and ws tests in `crates/micold-daemon/tests/orchestrator/messages.rs`: migration 0023 both dialects, conditional first-answer update, classes `Write` and viewer `forbidden`, link and tool enumerations carry no user-only request (FR-039). Verify: red.
- [x] T038 [US8] `crates/micold-core/src/orchestrator/{message.rs,child_state.rs}` pure rules and store trait. Verify: T035, T036 green.
- [x] T039 [US8] Migration `0023_coordinator_messages.sql` (sqlite and postgres) and Sql store `crates/micold-daemon/src/orchestrator/db/messages.rs`. Verify: T037 migration case green.
- [x] T040 [US8] Service and pointers in `crates/micold-daemon/src/orchestrator/messages.rs`; stored `done` leaves the unit `running`; removal closes questions `asker gone` and units `done`. Verify: T037 green.
- [x] T041 [US8] Tools `ask_coordinator`, `report_done`, `read_inbox`, `answer_question`, `escalate_question`, `close_unit` and cross-daemon delivery in `crates/micold-daemon/src/mcp/tools.rs`, `crates/micold-core/src/mcp/peer.rs`. Verify: T034 green.
- [x] T042 [US8] `ListQuestions`, `AnswerQuestion`, `DismissQuestion`, `Entity::Question`, `EntityRef::Question(String)`, refusal codes in `crates/micold-core/src/client_api/{messages.rs,classify.rs}` and `crates/micold-daemon/src/orchestrator/{ws.rs,feed.rs}`; regenerate protocol types. Verify: ws test green.
- [x] T043 [US8] User guide `docs/user-guide/agent-tools.md`. Verify: links resolve.
- [x] T044 [US8] Run T034 green on kind. Verify: `mise run e2e-kind` suite `coordinator`.

## Phase 4: M4, children, "Needs you" and the shell (US3, US4, US6, US9)

- [x] T045 [US3] Write failing Playwright `apps/client/e2e/stack/coordinator-children.spec.ts`: two children, states within 5 s with no timer, escalate and answer from the page lands in the worker's transcript with the same request id, coordinator-first answer refuses the user, coordinator `failed` or `removed` sends a question straight to the user (US4 s5, FR-032), asker gone and dismiss with no delivery (US4 s6), `close_unit` turns a `ready for review` row `done`, greyed and collapsible (US3 s9), project chip with repository count and PR chips with repository label (US3 s8), a permission prompt makes the child `waiting on you` (FR-025). Not reachable in the process stack, covered instead by jest (`apps/client/tests/coordinators/`) and the daemon's `messages::` and ws tests: the user's `already_answered` refusal (the page drops the answer controls once the feed shows the coordinator's answer, so the e2e checks that), a `failed` or `removed` coordinator's question (the fake CLI cannot fail a coordinator; removal leaves the page), asker gone and dismiss (ending the worker from the page did not reach the exit watch in the stack; recorded as a follow-up). Verify: red.
- [x] T046 [US9] Extend `apps/client/e2e/stack/coordinator-children.spec.ts` with the failing shell cases: badge, status bar, Overview group, one notification per question; two browser contexts of one user, opening the question in one clears the badge in both (US9 s2); two coordinators without cross-talk (US6). Verify: red.
- [x] T047 [P] [US3] Failing client unit tests in `apps/client/tests/coordinators/`: child ordering, scrolling and greyed rows (US3 s7, FR-024), `needsYouQuestions`, `questionsToNotify` (once per question), triage grouping, store from the feed, mock API. Verify: red.
- [x] T048 [US3] Failing reducer tests for `Child` and `Question` entities, and that a changed `last_activity` does not move a stored row, in `packages/protocol/tests/`. Verify: red.
- [x] T049 [US3] `ListChildren`, `ChildRow`, `Entity::Child`, `EntityRef::Child(String)` in `crates/micold-core/src/client_api/messages.rs`, served in `crates/micold-daemon/src/orchestrator/{ws.rs,feed.rs}`; regenerate protocol types. Verify: ws test green.
- [x] T050 [US3] Protocol client: `order.ts` per-entity keys (unit, request_id), api methods, mock in `packages/protocol/src/`. Verify: T048 green.
- [x] T051 [US3] `ChildrenPane` (states, order, chips, open transcript, breadcrumb), `child.ts`, `InboxPane` (answer, options, `already_answered`, asker gone, dismiss), tabs on a phone width in `apps/client/src/features/{coordinators,navigation}/`. Verify: T045, T047 green.
- [x] T052 [US9] Sidebar badge and state, status bar, Overview group, attention triage, one notification per question in `apps/client/src/features/{sidebar,attention,overview,shell}/`. Verify: T046 green.
- [x] T053 [US3] en and pl keys in `apps/client/src/i18n/{en.json,pl.json}`; the new panes in `apps/client/e2e/{pseudo,rtl,screenshots}.spec.ts` and axe in both themes. Verify: those specs green.
- [x] T054 [US3] User guide `docs/user-guide/{coordinators.md,web-client.md}`. Verify: links resolve.
- [ ] T055 [US3] Run T045, T046 green on three engines. Verify: `mise run client-e2e-stack`. (Chromium green locally; Firefox and WebKit not installable in the cloud container, CI runs them; ticked when CI is green.)

## Phase 5: M5, the task queue, started by the coordinator (US10)

- [x] T056 [US10] Confirm how the local stack's start gate is lowered for Playwright; record it in the ledger. Verify: note in ledger.
- [x] T057 [US10] Write failing kind e2e `crates/micold-e2e/tests/coordinator/queue.rs` (add `mod queue;`): the plan M5 gate cases (gate N, `start_task` starts at most N, next `no_capacity` and left `queued`; one `capacity_free` on unit end with tasks in queue order and no daemon, none while undelivered; stop, enqueue, none and nothing starts, start again gives `capacity_free` within 5 s; each `start_task` refusal; two calls at once give one `task_running`; `after` and `task_waiting`; blocked twice gives two `task_blocked`; restart keeps the queue and starts nothing; the unreachable repository cause is left to the daemon start-flow tests, see the M5 drift notes). Verify: red.
- [x] T058 [US10] Write failing Playwright `apps/client/e2e/stack/coordinator-queue.spec.ts`: scripted enqueue and `start_task`, user reorders and cancels, reorder starts nothing, second window. Verify: red.
- [x] T059 [P] [US10] Failing table tests in `crates/micold-core/src/orchestrator/queue.rs`: `start_check` (each refusal), `capacity_free_for` (not `running`: none; waiting excluded; queue order), `edge_check`, `task_final_state`, `version` +1 per transition. Verify: red.
- [x] T060 [P] [US10] Failing store tests in `crates/micold-daemon/tests/orchestrator/queue.rs`: migration 0024 both dialects, conditional claim, event key by version replayed once, `capacity_free` not doubled while undelivered, boot step starts nothing. Verify: red.
- [x] T061 [US10] `queue.rs` pure rules in `crates/micold-core/src/orchestrator/`. Verify: T059 green.
- [x] T062 [US10] Migration `0024_queue_tasks.sql` (with `version`, tenant capacity counter), `crates/micold-daemon/src/orchestrator/db/queue.rs`, service and `capacity_free` emitter in `crates/micold-daemon/src/orchestrator/queue.rs` (woken by unit end, start gate, daemon change, reservation release, coordinator `running`); `start_task` through `start_flow.rs`. Verify: T060 green.
- [x] T063 [US10] Tools `enqueue_task`, `list_queue`, `start_task`, `reorder_task`, `set_task_after`, `cancel_task` and `RoleRow`s in `crates/micold-daemon/src/mcp/tools.rs`, `crates/micold-core/src/mcp/policy.rs`. Verify: T057 green.
- [x] T064 [US10] `ListQueue`, `ReorderQueueTask`, `CancelQueueTask`, `Entity::Task`, `EntityRef::Task(String)` in `crates/micold-core/src/client_api/messages.rs`, `crates/micold-daemon/src/orchestrator/{ws.rs,feed.rs}`; protocol types and client in `packages/protocol/src/`. Verify: ws test green.
- [x] T065 [US10] `QueuePane` and tab (drag reorder, cancel, `after`, blocked cause), en and pl keys, matrix specs in `apps/client/src/features/coordinators/`, `apps/client/src/i18n/`, `apps/client/e2e/{pseudo,rtl,screenshots}.spec.ts`. Verify: T058 green.
- [x] T066 [US10] User guide `docs/user-guide/{coordinators.md,agent-tools.md}`. Verify: links resolve.
- [x] T067 [US10] Run T057, T058 green. Verify: `mise run e2e-kind`; `mise run client-e2e-stack`.

## Phase 6: M6, PR monitors and the journey (US11, all)

- [x] T068 [US11] Write failing kind e2e `crates/micold-e2e/tests/coordinator/prs.rs` (add `mod prs;`) against the fake GitHub: the plan M6 gate cases (one monitor for two units, head change, ended worker session, restart reconcile, ready to close within 30 s, three-repository readiness by latest PR per repository, `not_in_unit`, `unknown_repository`, `unknown`, token notices, `pr_watched_elsewhere`). Verify: red.
- [x] T069 [US11] Write failing Playwright `apps/client/e2e/stack/coordinator-prs.spec.ts` (process mode, no GitHub: scripted `report_pr`, chip with number, repository and `unknown`, no write control, link when the record has a url; FR-079) and `apps/client/e2e/stack/coordinator-journey.spec.ts` (create, goal, task, `start_task`, child, report PR, question, answer, done in under 60 s of user time; FR-051). Verify: red.
- [x] T070 [P] [US11] Failing table tests for `pr_transitions` and `ready_to_close` in `crates/micold-core/src/orchestrator/pr_monitor.rs`. Verify: red.
- [x] T071 [P] [US11] Failing store tests in `crates/micold-daemon/tests/orchestrator/pr_monitors.rs`: migration 0025 both dialects, event key `<type>:<project>/<repository>#<number>:v<version>:<recipient>`, record and events in one transaction. Verify: red.
- [x] T072 [US11] Scripted PR state endpoint counting reads in `crates/micold-e2e/src/fake_github.rs`. Verify: used by T068.
- [x] T073 [US11] `pr_monitor.rs` pure rules; migration `0025_pr_monitors.sql`, `crates/micold-daemon/src/orchestrator/db/pr_monitors.rs`, shared poller and service in `crates/micold-daemon/src/orchestrator/pr_watch.rs` (token per repository, reductions in `github_reads.rs`, refusals by `HttpGh::explain`). Verify: T070, T071 green.
- [x] T074 [US11] Tools `report_pr`, `watch_pr`, `list_prs`, `get_pr`; `report_done` PR links (`pr_link: not_linked` when watched elsewhere) in `crates/micold-daemon/src/mcp/tools.rs`. Verify: T068 green.
- [x] T075 [US11] `ChildRow.ready_to_close`, `Entity::Pr`, `EntityRef::Pr(String)`, `ListPrs` in `crates/micold-core/src/client_api/messages.rs` and `crates/micold-daemon/src/orchestrator/{ws.rs,feed.rs}`; PR chip and read-only view in `apps/client/src/features/coordinators/`; en and pl keys. Verify: T069 `coordinator-prs.spec.ts` green.
- [x] T076 [P] [US11] `.claude/skills/coordinator/SKILL.md` names `start_task`, `capacity_free` and the PR tools. Verify: grep each name.
- [x] T077 [US11] User guide `docs/user-guide/{coordinators.md,agent-tools.md,web-client.md}`. Verify: links resolve.
- [x] T078 [US11] Run T068, T069 and the matrix specs green; quickstart sections A and B. Verify: `mise run e2e-kind`; `mise run client-e2e-stack`.

## Dependencies and order

M1 → M2 → M3 → M4 → M5 → M6, each merged before the next. Inside a milestone: gate test and table tests, then core, daemon, protocol, client, docs. `[P]` tasks touch disjoint files and use no type generated in the same milestone.

## Implementation Strategy

MVP is M1: coordinators visible and usable in the web client, and a project's repositories managed in its settings, with no runtime change beyond list, an optional daemon and the registry migration. Each later milestone adds behaviour a user can observe and ends in its e2e gate (FR-050). The design PR stops before any build until jaro reviews it.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot). All belong to issue #2778. Every milestone exceeds 10 tasks only because its tasks include its failing gate, its table tests, docs and the green run; no split leaves each half observable and green (milestones.md rule 3, plan.md Milestones; M2 stays whole because a workspace without its precedence layer would start workers a repository's deny does not protect, FR-093). Recorded in autopilot.yml.

### M1 — Coordinators in the web client; a project's repositories 🎯 MVP

- **Tasks**: T001–T018
- **Deliverable**: a user creates a coordinator, sees it in the sidebar, chats with it, edits its projects, starts it again and removes it, and adds, removes and picks the harness of a project's repositories, with no daemon named anywhere.
- **Satisfies**: US1, US2, US7 s2 and s3 (UI), US12 s1..s7; FR-001..007, 041..044, 080, 081, 083, 086, 097 (requests, migration); SC-014
- **Verify**: `mise run client-e2e-stack` runs `coordinators.spec.ts` and `project-repositories.spec.ts`; migration test on both dialects; quickstart section B
- **Depends on**: —
- **Tier**: full

### M2 — The coordinator works in selected projects, in a workspace

- **Tasks**: T019–T033
- **Deliverable**: a coordinator starts workers only in its selected projects, each in one workspace of its project's repositories, placed across daemons with retry, with the harness precedence layer applied.
- **Satisfies**: US5 s1..s9, US7 s1, US12 s8..s11; FR-010..016, 082, 084, 085, 087, 090..097; SC-006, SC-013 (workspace part), SC-015
- **Verify**: `mise run e2e-kind` suite `coordinator` mod `tools`; `coordinator-worker.spec.ts`, `coordinator-harness.spec.ts`
- **Depends on**: M1
- **Tier**: full

### M3 — Durable messages

- **Tasks**: T034–T044
- **Deliverable**: workers ask questions and report done; questions and answers survive resume, `/clear` and orchestrator restart, across daemons; the first answer wins.
- **Satisfies**: US8; FR-015, 025, 026, 030..039; G5
- **Verify**: `mise run e2e-kind` suite `coordinator` mod `messages`; `mise run test-core`
- **Depends on**: M2
- **Tier**: full

### M4 — Children, "Needs you" and the shell

- **Tasks**: T045–T055
- **Deliverable**: the coordinator page lists children with live state and an inbox whose answers reach the worker; the badge, status bar, Overview group and one notification per question tell the user.
- **Satisfies**: US3, US4, US6, US9; FR-020..024, 032, 040, 044, 086; G2
- **Verify**: `mise run client-e2e-stack` runs `coordinator-children.spec.ts`
- **Depends on**: M3
- **Tier**: full

### M5 — The task queue, started by the coordinator

- **Tasks**: T056–T067
- **Deliverable**: a coordinator enqueues tasks and starts them with `start_task` when told of free capacity; the user reorders and cancels them in the queue tab.
- **Satisfies**: US10 s1..s13; FR-060..069, 087; SC-009, SC-010
- **Verify**: `mise run e2e-kind` suite `coordinator` mod `queue`; `coordinator-queue.spec.ts`
- **Depends on**: M4
- **Tier**: full

### M6 — PR monitors and the journey

- **Tasks**: T068–T078
- **Deliverable**: one monitor per PR tells workers and the coordinator of changes, marks units ready to close, and the full journey passes in under 60 s of user time.
- **Satisfies**: US11; FR-050, 051, 070..079; SC-001..008, SC-011, SC-012, SC-013 (PR part)
- **Verify**: `mise run e2e-kind` suite `coordinator` mod `prs`; `coordinator-prs.spec.ts`, `coordinator-journey.spec.ts`
- **Depends on**: M5
- **Tier**: full
