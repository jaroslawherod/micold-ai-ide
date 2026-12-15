# TDD cycle log — #1736

No `tdd/test-list.md`: tasks.md drives, one entry per test/implementation task pair.

## M1 (T001–T015)

Reds run on the tree before each implementation task (tests from `test(1736): M1 tests first`,
plus the T007 test), on the shared target dir.

| Tasks | Behaviour | Red | Green |
|---|---|---|---|
| T001 → T003 | `auth_ok` and `role_changed` are typed server messages with no `id` | `auth_ok_and_role_changed_round_trip_without_an_id` FAILED: `unknown variant \`auth_ok\`` | ok |
| T007 → T012 | `classify` marks exactly the five follow kinds `Access::Follow` | with an empty `Access::Follow` added: `only_following_a_transcript_and_reporting_a_view_are_follow` FAILED, left `{}` | ok |
| T008 → T013 | `may_change`: owner and operator yes, viewer no | not observed: the queued run held a `may_change` stub returning `true` (fails `!may_change(Viewer)`), but the build lock let it compile only after T013 landed | `an_owner_and_an_operator_may_change_and_a_viewer_may_not` ok |
| T002 → T004, T005 | `auth_ok` names the role (characterization: passes at base, the wire shape is unchanged); `role_changed` within 5 s on the event, tick and request paths, once per change | with T004 done: `auth_ok_names_the_signed_in_users_role` and `ws_auth` pass; `a_published_role_change_is_pushed_to_an_idle_socket`, `a_role_stored_with_no_event_is_pushed_by_the_revalidation_tick`, `a_role_change_is_pushed_once_not_on_every_tick` FAILED (no push in 5 s), `a_role_change_seen_at_a_request_is_pushed_before_its_reply` FAILED (pong first) | all 8 `ws_viewer` tests and `ws_auth` ok (orchestrator suite: 488 passed; the 3 failures `restart::…writes_only_its_registry`, `ws_review::an_unchanged_file…`, `ws_review_pr::a_comment_is_anchored…` also fail in other worktrees' gates on this host, unrelated) |
| T009 → T014 | a viewer is refused every `Write` kind `forbidden` before the daemon check; reads and follows served; operator and owner unchanged; demotion applies at the next request | `a_viewer_is_refused_every_write_and_served_every_read_and_follow` FAILED (`forget_daemon` got `refused`/`not_permitted`), `a_demoted_operator_is_refused_on_the_next_write_with_no_reconnect` FAILED (`refused`); `an_operator_and_an_owner_reach_the_daemon_check_on_every_write` passes (characterization) | `a_viewer_is_refused_every_write_and_served_every_read_and_follow`, `a_demoted_operator_is_refused_on_the_next_write_with_no_reconnect` ok |
| T011 → T014 | e2e: a viewer's prompt is refused on the existing error surface and never reaches the session | not observed: written before T014, but this host cannot launch Playwright browsers (missing system libraries: libglib-2.0, libX11 …) | left to CI's `client-e2e-stack` job (Chromium, Firefox, WebKit) |

## M2 (T016–T024)

Written across two units: the first wrote T016/T017 with T020/T021 (commit 98650dff5) and left
T018 and T022/T023 uncommitted; the resuming unit finished them. Neither unit recorded a red run, so
red is marked *not observed* below rather than reconstructed. Green runs are from the resuming unit.

| Tasks | Behaviour | Red | Green |
|---|---|---|---|
| T016 → T020 | `caller` unknown before `auth_ok`, follows `auth_ok`/`role_changed`, unknown for a bad role, kept across reconnect, `mayChange` owner/operator only | not observed | `caller.test.ts` green (protocol 85/85 with mock) |
| T016 (review A M2 F1) | sign-out forgets the role | not observed (written with the fix) | `forgets the role on sign-out` green |
| T017 → T021 | mock reports `owner`, `setRole` notifies | not observed | `mock.test.ts` green |
| T018 → T022, T023 | `WhenMayChange`; viewer has no composer, chips, allow/deny, end/rename, terminal (notice, no `openTerminal`); owner/operator keep them; role change in place | not observed | `readOnly.test.tsx` 18/18 green |
| T019 → T023 | live transcript, no controls, permission card without allow/deny, terminal notice, owner contrast, role change ≤ 5 s | CI only (needs the stack) | CI `client-e2e-stack` |
