# Data model: Coordinator Desk

No server data changes. Everything is derived in the client from the snapshot.

| Entity | Derived from | Fields and rules |
|---|---|---|
| Selection | address `id`, `sessionStorage`, `localStorage`, `snapshot.coordinators` | `resolveSelection(list, id, remembered)`: the named one if it exists; with no id, the remembered one if it exists; else the first; none when the list is empty |
| Coordinator row | `CoordinatorView`, `children`, `needsYouCounts` | name, state dot and word, workers not finished (`!isFinished`), badge when the count is above 0 |
| Waiting item | `questions`, `tasks` | `needsYouItems(snapshot, id)`: questions that `waitsForUser`, oldest first, then `overdueItems`; `count` is their number. Separately `gone`: status `asker_gone`, oldest first, not counted |
| Worker | `ChildRow`, `tasks`, `prs`, `projects` | title of the task with the same `unit`, else the project label; `childStateKey`; a chip per pull request; `sortChildren`; finished folded |
| Workers summary | the coordinator's `children` | unfinished number; of them ready (`ready_for_review`), waiting (`waiting_on_user`, or a pod that `isUsers`, whatever the state) and working (`working`), each worker counted once, waiting before ready before working; failed and stopped ones are in the total only. The row shows when the coordinator has any worker |
| Queued task | `TaskRow` | `queueOf(snapshot, id)`: this coordinator's `phase === "todo"`; those with `first` by `first.place`, then the rest by `position`; marks: `first`, `hold`, non-empty `blocks` |
| All-sessions counts | `sessions`, `triage` | total sessions; `counts["needs-you"]` |

## Browser keys

| Key | Storage | Value |
|---|---|---|
| `micold.coordinator.last` | local | id last shown in this browser; written whenever an existing coordinator is shown |
| `micold.coordinator.window` | session | id last shown in this window |
| `micold.coordinator.tab.<id>` | local | existing; `chat`, `kanban`, `children` |

Storage that is absent or throws reads as nothing (`safeRead`), so the first coordinator opens.
