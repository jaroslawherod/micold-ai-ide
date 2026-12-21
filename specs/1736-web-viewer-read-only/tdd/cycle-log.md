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
red was recovered afterwards (T033) by running the tests on the pre-M2 tree. Green runs are from the resuming unit.

| Tasks | Behaviour | Red | Green |
|---|---|---|---|
| T016 → T020 | `caller` unknown before `auth_ok`, follows `auth_ok`/`role_changed`, unknown for a bad role, kept across reconnect, `mayChange` owner/operator only | Recovered (T033) by reverting `apps/client/src` and `packages/protocol/src` to 3b8dec6a1 (pre-#2586) with the tests kept: FAILED `caller role (real client)` (9: unknown before auth_ok, follows auth_ok, follows role_changed, unknown without/with bad role, kept across reconnect, forgets on sign-out, new instance unknown, stops after unsubscribe), `mayChange` (owner, operator, viewer, unknown) | `caller.test.ts` green (protocol 85/85 with mock) |
| T016 (review A M2 F1) | sign-out forgets the role | FAILED at base (`forgets the role on sign-out`, see T016 → T020) | `forgets the role on sign-out` green |
| T017 → T021 | mock reports `owner`, `setRole` notifies | Recovered (T033), same revert: FAILED `mock orchestrator › reports the caller as owner by default (R4)`, `… setRole changes the caller's role and notifies subscribers` (15 failed in protocol) | `mock.test.ts` green |
| T018 → T022, T023 | `WhenMayChange`; viewer has no composer, chips, allow/deny, end/rename, terminal (notice, no `openTerminal`); owner/operator keep them; role change in place | Recovered (T033), same revert: suite FAILED to load (`Cannot find module '../../src/components/WhenMayChange'`, 0 tests ran; `WhenMayChange`, `ReadOnlyNotice`, `useMayChange` do not exist at base) | `readOnly.test.tsx` 18/18 green |
| T019 → T023 | live transcript, no controls, permission card without allow/deny, terminal notice, owner contrast, role change ≤ 5 s | CI only (needs the stack) | CI `client-e2e-stack` |

## M3 (T025–T031)

Tests written first (commit `test(1736): M3 tests first`), then the implementation tree run red by
reverting `apps/client/src` and `apps/client/app` to the merged base with the tests in place.

| Tasks | Behaviour | Red | Green |
|---|---|---|---|
| T025 → T027 | a viewer's sidebar mounts no setup tag, sends no `openSetup`, offers no new session, worktree, project or setup entry; owner and operator keep them; role change in place | `a viewer's sidebar › mounts no setup tag … for viewer` and `… for unknown`, `shows the entry points when the viewer is raised …` FAILED (setup tag and entries present) | `tests/sidebar/readOnly.test.tsx` 19/19 ok |
| T025 → T028 | a viewer's shell has no New session FAB or Add project; the shell's `newSession` shortcut handler is absent for a viewer, present for owner and operator; restored in place on a role change | `a viewer's shell › has no New session FAB … for viewer`, `… for unknown`, `brings the FAB and the shortcut back …` FAILED | ok |
| T025 → T029 | a viewer's changes view shows the diff with no send, mark, drawer toggle or line-comment control; owner and operator keep them | `a viewer's changes view › shows the diff with no review send … for viewer`, `… for unknown` FAILED | ok |
| T025 → T030 | a viewer's Settings page shows `ReadOnlyNotice` in place of its sections and index; owner and operator keep the sections; role change in place | `a viewer's Settings page › shows the read-only notice … for viewer`, `… for unknown`, `swaps the notice …` FAILED | ok |
| T026 → T027–T030 | e2e: sidebar and shell offer a viewer no new session, worktree, project or setup action; Alt+N opens nothing; the changes view has no review controls; `/settings` shows the notice | CI only (needs the stack; this host cannot launch Playwright browsers) | CI `client-e2e-stack` |

Whole client suite after the change: 225 suites, 2089 tests ok.

### M3 review round 1 fixes

Tests first in `tests/sidebar/readOnly.test.tsx` (7 FAILED on the unfixed source: Settings route Alt+N for viewer and unknown, Settings, home, Runs and sidebar dialogs kept open on a demotion, Settings notice shown while the role is unknown); the narrow FAB, Overview empty state and Runs empty state cases passed at once (already gated), added as regression guards. Fix: `useChangingState` (a dialog's state reads idle and resets when the role drops) in the home page, Runs, Sidebar and Settings route; `useMayChange` gates the Settings route's Alt+N; Settings shows the notice for `viewer` only. Whole client suite: 225 suites, 2107 tests ok.
