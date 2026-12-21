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
