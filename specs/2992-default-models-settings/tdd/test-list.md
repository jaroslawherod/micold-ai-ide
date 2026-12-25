---
feature: 2992-default-models-settings
loop: outside-in
profile: .specify/memory/tdd-profile.md
spec_criteria: 21
planned_at: 0be06f9
updated_at: 0be06f9
suite_baseline: unknown # the whole workspace is left to CI; touched crates are run per cycle
---

# Test List: Default models for coordinators and workers in Settings

## Outer loop: acceptance behaviors

Hosts: `ws` = `crates/micold-orchestrator/tests/orchestrator/ws_default_models.rs` (real orchestrator
and daemon over sockets); `e2e` = `apps/client/e2e/default-models.spec.ts` (three engines, mock).

| id | behavior | traces | kind | state | test |
| --- | --- | --- | --- | --- | --- |
| A1 | A coordinator without a choice launches on the Settings coordinator default | US1-1 | example | PENDING | ws, e2e |
| A2 | A worker without a named model launches on the Settings worker default | US1-2 | example | PENDING | ws |
| A3 | With both at "Default" the launches carry no model | US1-3 | example | PENDING | ws |
| A4 | Both Settings pickers offer "Default" and only the CLI's models | US1-4 | example | PENDING | e2e |
| A5 | Both values are there after an orchestrator restart | US1-5 | example | PENDING | ws |
| A6 | A viewer's change is refused, stored nowhere and not audited | US1-6 | example | DONE | `default_models_answer_and_push_every_shared_frame` |
| A7 | An accepted change adds one audit entry with actor, default, before and after | US1-7 | example | DONE | `default_models_answer_and_push_every_shared_frame` |
| A8 | A model that is not offered is refused with a reason | US1-8 | example | DONE | `default_models_answer_and_push_every_shared_frame` |
| A9 | After a change the running worker is not relaunched; the next takes the new value | US2-1 | example | PENDING | ws |
| A10 | A running coordinator keeps its model; its next start takes the new value | US2-2 | example | PENDING | ws, e2e |
| A11 | A queued task takes the default in force when it is started | US2-3 | example | PENDING | ws |
| A12 | Back at "Default", launches carry no model | US2-4 | example | PENDING | ws |
| A13 | A coordinator's own model wins over the Settings default | US3-1 | example | PENDING | ws |
| A14 | A coordinator's worker model wins over the Settings default | US3-2 | example | PENDING | ws |
| A15 | A model named for the worker wins over everything | US3-3 | example | PENDING | ws |
| A16 | An effort-only choice keeps its effort on the Settings default model | US3-4 | example | PENDING | ws |
| A17 | Coordinator view and dialog name the Settings default behind "Default" | US4-1 | example | PENDING | e2e |
| A18 | With both at "Default" they read plain "Default" | US4-2 | example | PENDING | e2e |
| A19 | An open view follows a change without a reload | US4-3 | example | PENDING | e2e |
| A20 | A running coordinator's view keeps its model, the dialog names the new default | US4-4 | example | PENDING | e2e |
| A21 | A running session on the CLI's default reads plain "Default" after a default is set | US4-5 | example | PENDING | Jest `coordinatorModels` |

## Inner loop: unit behaviors

### `crates/micold-core/src/coordination/coordinator.rs`

| id | behavior | traces | kind | state | test |
| --- | --- | --- | --- | --- | --- |
| U1 | Every row of `default-models.json` resolves to its model through `or_model` and `WorkerSession::resolve` | FR-004, FR-005, SC-002 | contract | DONE | `default_models_resolve_every_row_of_the_shared_vector` |
| U2 | `or_model` fills only a `Default` model and never touches the effort | FR-006 | example | DONE | `default_models_fill_only_a_default_model` |
| U3 | A start with `structured: false` takes no default | FR-009 | example | DONE | `default_models_fill_only_a_default_model` |
| U4 | A stored text that is no model name reads as `Default` | FR-006 | example | DONE | `default_models_read_a_stored_text_that_is_no_name_as_default` |

### `crates/micold-core/src/platform/client_api/` and `platform/mcp/tools.rs`

| id | behavior | traces | kind | state | test |
| --- | --- | --- | --- | --- | --- |
| U5 | `set_default_model` is a write a viewer may not send | FR-010 | example | DONE | `default_models_are_changed_by_a_write_with_both_fields` |
| U6 | The change is sent only when the pair differs, and `apply` rebuilds it | FR-012 | example | DONE | `default_models_are_sent_only_when_the_pair_differs` |
| U7 | Request, answer, change and snapshot field have their wire vectors | FR-012 | contract | DONE | `default_models_frames_print_back_as_written` |
| U8 | Both tool descriptions name the Settings default | FR-015 | example | PENDING | |

### `crates/micold-orchestrator/src/coordination/default_models_store.rs`

| id | behavior | traces | kind | state | test |
| --- | --- | --- | --- | --- | --- |
| U9 | No row and NULL both read as "Default" | FR-001 | example | DONE | `default_models_without_a_row_or_with_null_read_as_default` |
| U10 | Each role is set on its own; `set` returns before and after; values survive reopening | FR-001 | example | DONE | `default_models_are_set_one_role_at_a_time_and_survive_a_reopen` |
| U11 | Two tenants are apart | FR-001 | example | DONE | `default_models_of_two_tenants_are_apart` |

### `crates/micold-orchestrator/src/trackers/tokens.rs`, `platform/ws.rs`, `fleet/directory.rs`

| id | behavior | traces | kind | state | test |
| --- | --- | --- | --- | --- | --- |
| U12 | One audit entry per changed value; none when unchanged or refused | FR-011 | example | DONE | `default_models_are_audited_once_per_change_and_only_offered_names_are_stored` |
| U13 | A name that is not offered is refused `invalid_choice` and not stored | FR-003, SC-006 | example | DONE | `default_models_are_audited_once_per_change_and_only_offered_names_are_stored` |
| U14 | A store that does not take the write is answered `internal` | FR-012 | example | DONE | `default_models_a_failing_store_answers_internal_and_the_feed_keeps_the_pair` |
| U15 | A failed snapshot read keeps the last pair | FR-012 | example | DONE | `default_models_a_failing_store_answers_internal_and_the_feed_keeps_the_pair` |
| U16 | The shared frames replay against the real orchestrator, the real client and the mock | FR-002, FR-012, SC-007 | contract | PENDING | |

### `crates/micold-orchestrator/src/coordination/` start paths

| id | behavior | traces | kind | state | test |
| --- | --- | --- | --- | --- | --- |
| U17 | A coordinator's start resolves when its session is started, on its own pod too; a resumed one is untouched | FR-004, FR-007 | example | PENDING | |
| U18 | A worker's start takes the default on a shared machine and on its own pod, through `create_worktree` and `start_task` | FR-005, SC-001 | example | PENDING | |
| U19 | A pod's start keeps its picks over a later change; its resumed session too | FR-007 | example | PENDING | |
| U20 | A replacement takes the replaced session's model, else the coordinator's worker model, else the default | FR-005 | example | PENDING | |
| U21 | A failed read of the pair still starts | FR-009 | example | PENDING | |

### `apps/client` and `packages/protocol`

| id | behavior | traces | kind | state | test |
| --- | --- | --- | --- | --- | --- |
| U22 | Settings shows the pair, sends one role per pick, and is disabled while it runs or until the pair was read | FR-002, FR-003 | example | PENDING | |
| U23 | A refused or unsent pick keeps the value and shows the banner | FR-012 | example | PENDING | |
| U24 | A stored name that is not offered is still listed; a viewer sees no picker | FR-002, FR-003 | example | PENDING | |
| U25 | The view's two lines and the dialog show every row of data-model.md *What is shown*, live | FR-013 | example | PENDING | |
| U26 | The mock resolves every row of `default-models.json` as the core does | SC-007 | contract | PENDING | |

## Invariants and edge cases still to place

None.

## Out of scope

Effort defaults, switching running sessions, sessions started by hand, defaults per project, user or CLI.

## Verification commands

See quickstart.md §A; single test: `scripts/dev/build-lock.sh cargo test -p <crate> <test_name>`.
