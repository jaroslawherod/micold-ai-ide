# TDD cycle log, M3 (#2778)

Honest record. Parts 1 to 4 of M3 were written with tests and code in the same commits; no separate red run was captured, so their evidence is **test-after**: the tests exist and pass, but no log shows them failing first.

| Behavior | Test | Red evidence | Green |
|---|---|---|---|
| Pure rules: ids, replay, first answer wins, pointers, done once, notice after done (T036) | `micold-core` `orchestrator::message::tests` | test-after (same commit as T038) | 11 pass |
| `child_state` precedence (T035) | `micold-core` `orchestrator::child_state` | test-after | pass |
| Store: migration 0023, conditional update, reopen (T037) | `micold-daemon --test orchestrator messages::` | test-after | pass |
| Service, ws, settle_exited, parent input (T040-T042) | same | test-after | pass |
| Kind e2e (T034) | `micold-e2e` `coordinator::messages` | not run (no kind in the cloud container); T044 open until CI runs it | pending CI |

## Review round 1 fixes (test-first)

Tests written first, run red, then fixed. Red run: `cargo test -p micold-daemon --test orchestrator messages::` -> `14 passed; 3 failed`.

| Finding | Test | Red (reason) | Green |
|---|---|---|---|
| A-F1 / B-F5 two workers, same `request_id` | `service::two_workers_with_the_same_request_id_do_not_collide` | second worker's ask succeeded (`unwrap_err` on `Ok`, line 316) | refused `request_mismatch`; answer row uses `reply:<question id>` |
| A-F2 claim before store | `service::a_failed_answer_store_leaves_the_question_open` | `answered_by` stayed set after the answer insert failed | claim released by `MessageStore::release_answer` |
| A-F4 claim on a closed question | `a_closed_question_cannot_be_claimed` (sqlite and postgres when available) | claim succeeded on an asker-gone question | claim requires `asker_gone_at` and `dismissed_at` null |
| A-F3 / B-F1 catalog | `mcp_tools_catalog::tools_list_names_exactly_the_shipped_tools` | failed (6 tools missing from the list) | list updated |

Green: 17 messages tests, 11 core message tests, 69 catalog tests.

# M4 (#2778)

M4 parts 1 and 2 wrote the failing tests (T045 to T048) in their own commits before the code (T049 to T052), but no red run output was kept, so the evidence below is marked as such.

| Behavior | Test | Red evidence | Green |
|---|---|---|---|
| Stack e2e: children, escalate and answer, shell (T045, T046) | `apps/client/e2e/stack/coordinator-children.spec.ts` | test-after (red not captured) | Chromium pass |
| Child ordering, needs-you, notify once, triage (T047) | `apps/client/tests/coordinators/*` | written first, red not captured | jest pass |
| Reducer: Child and Question entities, stable rows (T048) | `packages/protocol/tests/children.test.ts` | written first, red not captured | jest pass |
| `list_children`, child rows, feed (T049) | `micold-daemon --test orchestrator messages::` children tests | test-after | pass |
| Protocol client (T050), panes (T051), shell (T052) | the T047/T048 tests | test-after | pass |

## M4 review round 1 fixes

| Finding | Test | Red | Green |
|---|---|---|---|
| A-F1 permission prompt | `service::a_child_whose_session_shows_a_permission_prompt_waits_on_the_user`; e2e "permission please" child | test-after (the function was added with the test) | pass |
| A-F2 non-running coordinator | `child.test.ts` starting/recovering/not_started/removing cases | test-after | pass |
| A-F3 unknown cursor | `service::children_page_by_unit_cursor` | test-after | pass |
| B-F4 e2e gaps | third test of `coordinator-children.spec.ts` | test-after | see ledger gates |

## M5 and M6 (parts 2 to 4)

| Behavior | Test | Order | Result |
|---|---|---|---|
| Queue in the client API and feed (T064) | `tests/orchestrator/queue.rs` ws cases; protocol `queue.test.ts` | test-after | pass |
| Queue pane (T065) | `tests/coordinators/queuePane.test.tsx`; stack `coordinator-queue.spec.ts` | test-after | pass (chromium) |
| PR rules (T070) | `pr_monitor.rs` `pr_transitions_table`, ready to close table | test-first | pass |
| PR store and service (T071, T073) | `tests/orchestrator/pr_monitors.rs` | test-after | pass (SQLite) |
| PR row, child PRs, ready to close (T075) | `pr_monitors::the_client_row_and_the_child_carry_the_pr_and_ready_to_close`; `tests/coordinators/prChip.test.tsx` | test-after | pass |
| Scripted PR state (T072) | `fake_github::a_monitor_read_answers_each_alias_from_its_script` | test-after | pass |
| PR monitors on kind (T068) | `coordinator::prs` | written, not run here | CI |
| PR chip in the stack (T069) | `coordinator-prs.spec.ts` | test-after | pass (chromium) |
| Journey (T069) | `coordinator-journey.spec.ts` | written first | red, then pass (chromium): the worker's answer row named `reply:<question id>`, not the request id it asked under, so it never resumed |
| An answer names its question's request id (journey fix) | `messages::service::an_answer_names_the_question_request_id_it_answers`; notice `request_id` in `an_answer_after_done_is_a_notice_for_the_coordinator` | test-first (red: `reply:<uuid>` != `rq-journey-1`) | pass |
