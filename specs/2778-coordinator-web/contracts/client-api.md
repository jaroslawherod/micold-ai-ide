# Contract: client API additions (`/api/ws`)

Requests extend `RequestBody`, answers `ServerBody`, in `crates/micold-core/src/client_api/messages.rs`;
classes in `classify.rs`. Generated TypeScript in `packages/protocol/src/generated/client-api.ts`
(`mise run` generator task; a generated-types drift check exists). Refusal codes are the typed
`ApiError` codes, each with an i18n key.

| Request | Answer | Class | Refusals |
|---|---|---|---|
| `ListCoordinators {}` | `coordinators { coordinators: [CoordinatorView] }` | Read | |
| `ListChildren { coordinator, cursor? }` | `children { children: [ChildRow], next? }` (page 200) | Read | `not_found` |
| `ListQuestions { coordinator?, status? }` | `questions { questions: [QuestionRow] }` | Read | `not_found` |
| `AnswerQuestion { request_id, text? , option? }` | `question { question: QuestionRow }` | Write | `not_found`, `already_answered`, `question_closed`, `too_large`, `invalid_answer` (blank, or neither/both of text and option) |
| `DismissQuestion { request_id }` | `question` | Write | `not_found`, `question_closed` |
| `ListQueue { coordinator }` (M5) | `queue { tasks: [TaskRow] }` | Read | `not_found` |
| `ReorderQueueTask { task, position }` (M5) | `task { task: TaskRow }` | Write (owner, operator) | `not_found`, `task_running`, `task_finished` (a position past the end means last) |
| `CancelQueueTask { task }` (M5) | `task` | Write (owner, operator) | `not_found`, `task_running`, `task_finished` |
| `AddProjectRepository { project, url, default_branch? }` (M1) | `project_registry { projects }` | Write (project-settings permission) | `invalid_repository_url`, `duplicate_repository`, `repository_in_use`, `unknown_project` |
| `RemoveProjectRepository { project, repository }` (M1) | `project_registry` | Write | `unknown_repository`, `last_repository`, `harness_repository`, `unknown_project` |
| `SetProjectHarness { project, repository }` (M1) | `project_registry` | Write | `unknown_repository`, `unknown_project` |
| `ListProjectWarnings { project }` (M1; filled from M2) | `project_warnings { warnings: [ProjectWarning] }` newest first | Read | `unknown_project` |
| `ListPrs { coordinator }` (M6) | `prs { prs: [PrRow] }` | Read | `not_found` |
| `StartCoordinatorSession { coordinator, daemon? }` (changed) | `coordinator_runtime` | Write | built codes plus `no_capacity`; `daemon` absent means the orchestrator chooses (R5) |

A repository change answers the whole registry (`project_registry`, as `UpdateProject` does) and
is an `Upsert` of a `ProjectRepositories { id: <identity>, repositories }` row in the feed
(snapshot list `project_repositories`), so every open window sees it without a reload (FR-041,
SC-014). Adding a repository clones nothing. **Recorded deviation (M1):** the feed's `Project` row
is one per daemon placement and a registry project may have no placement, so the repositories ride
their own row keyed by identity instead of the project row.

Built and reused unchanged: `CreateCoordinator`, `SetCoordinatorProjects`, `StartCoordinator`,
`RemoveCoordinator`, `GetCoordinatorRuntime`.

`AnswerQuestion` is the only way a user answers. The user cannot enqueue a task (the coordinator does, from
the goal) and cannot register, change or end a PR monitor: the PR view is read only (FR-079).
Neither `AnswerQuestion`, `DismissQuestion`, `ReorderQueueTask`, `CancelQueueTask`,
`AddProjectRepository`, `RemoveProjectRepository`, `SetProjectHarness` nor `CreateCoordinator` exists in the daemon link protocol or an MCP tool (FR-039); a test enumerates
both lists and fails if one appears.

## Feed

`ChangeKind` is unchanged (`Upsert { entity, after_key }`, `Remove { entity }`, ordered in the
existing `seq`). The rows are five new `Entity` variants (`Coordinator(CoordinatorView)` in M1,
`Question(QuestionRow)` in M3, `Child(ChildRow)` in M4, then `Task(TaskRow)` in M5 and `Pr(PrRow)` in M6) and the
matching `EntityRef` tuple variants holding a `String`, as the built `Daemon(String)` does:
`Coordinator(String)` (the id), `Child(String)` (the unit), `Question(String)` (the request id),
`Task(String)` (the task id), `Pr(String)` (`<project>/<repository>#<number>`); removing a coordinator removes its
child, question and PR rows too. Its task rows stay, as its projects' boards show them (#3031). The list requests
for its children, questions and PRs answer `not_found`, and its name is free for a new one (#3032).
The feed never moves an existing row (`order.ts`): `after_key` fixes only the first
position; children (by last activity, FR-021) and the inbox ("needs you" first, FR-032) are sorted
on the client. See data-model.md, *Feed shape*.
A `Child` upsert fires when `child_state` output, last activity, PR number or ready-to-close changes; a `Task` upsert
on enqueue, reorder (one per changed row), cancel, claim, finish and a blocked or unblocked change; a `Pr` upsert
when the monitor's record changes; a `Question` upsert
on store, escalate, answer, ack, asker-gone, dismiss; a `Coordinator` upsert on create, selection
change, runtime state change, removal, and when `needs_you` changes.
