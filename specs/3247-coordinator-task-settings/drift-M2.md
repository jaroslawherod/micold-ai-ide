# Plan drift, M2

`plan-drift.sh` compares full paths; tasks.md abbreviates them, so most lines are artefacts.

| Paths | Reason |
|---|---|
| MISSING `orch/…`, `core/…`, `data-model.md` | abbreviations of `crates/micold-orchestrator/…`, `crates/micold-core/…` and the feature's own document; the files are in the diff or are not to change |
| MISSING `merge_gate.rs`, `decisions_store.rs` | unchanged: since M1 both store and record the source's text, which is `task` for an override and for a linked "required"; T018's gate tests cover it |
| `crates/micold-{core,orchestrator}/src/**`, `tests/**` | the files T016 to T021 name in short form; `settings.rs`, `setting_wire.rs` hold the task types beside M1's; `queue.rs`, `holds.rs`, `board_store.rs`, `settings_store.rs`, `queue_store.rs` read and show the new row; `tokens.rs` refuses a preview for an unknown or ended task |
| `apps/client/src/features/coordination/**`, `i18n/**`, `tests/**` | T022 and T023; `BoardPane.tsx` holds the open dialog, `useApprovalSetting.tsx` is the save flow shared with the coordinator view; the other tests follow the removed `TaskAutoFix.tsx` |
| `apps/client/e2e/**` | T024; `coordinator-auto-fix.spec.ts` follows the switch into the dialog |
| `packages/protocol/**` | schema, generated types, client and mock of the API of T021 |

## Deviations

- `set_task_auto_fix` is not a thin caller of `set_task_setting` (T020, plan.md Design 3): auto-fix keeps its
  column, its audit action and its request (contract client-api), so a shared setter would only branch on the
  setting. It shares the refusal of an ended task.
- SC-004 on a phone: a task outside the column shown takes one more press, to show its column. The four presses
  are desk menu, Board, **Settings**, value.
