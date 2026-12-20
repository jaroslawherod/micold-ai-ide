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
| `StartCoordinatorSession { coordinator, daemon? }` (changed) | `coordinator_runtime` | Write | built codes plus `no_capacity`; `daemon` absent means the orchestrator chooses (R5) |

Built and reused unchanged: `CreateCoordinator`, `SetCoordinatorProjects`, `StartCoordinator`,
`RemoveCoordinator`, `GetCoordinatorRuntime`.

`AnswerQuestion` is the only way a user answers. Neither it, `DismissQuestion` nor
`CreateCoordinator` exists in the daemon link protocol or an MCP tool (FR-039); a test enumerates
both lists and fails if one appears.

## Feed

`ChangeKind` is unchanged (`Upsert { entity, after_key }`, `Remove { entity }`, ordered in the
existing `seq`). The rows are three new `Entity` variants (`Coordinator(CoordinatorView)`,
`Child(ChildRow)`, `Question(QuestionRow)`) and three `EntityRef` variants (`Coordinator { id }`,
`Child { unit }`, `Question { request_id }`); removing a coordinator removes its child and question
rows too. The feed never moves an existing row (`order.ts`): `after_key` fixes only the first
position; children (by last activity, FR-021) and the inbox ("needs you" first, FR-032) are sorted
on the client. See data-model.md, *Feed shape*.
A `Child` upsert fires when `child_state` output, last activity or PR changes; a `Question` upsert
on store, escalate, answer, ack, asker-gone, dismiss; a `Coordinator` upsert on create, selection
change, runtime state change, removal, and when `needs_you` changes.
