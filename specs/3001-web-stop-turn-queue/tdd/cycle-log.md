# Cycle log: #3001 M1

Append only. Newest last.

## Browser cases (T018, T027, T036, T042): red shown afterwards

The browser cases were committed after the view (`aaa9498`), so they had no red run of their own (review B4). Each story was
then switched off in the view, one at a time, the mock exported again and the cases run on Chromium: `turn-queue.spec.ts` and the
waiting-message cases of `geometry.spec.ts` and `desk.spec.ts`, 27 in all. Each edit was reverted.

| Story | Switched off | Failed | Which |
|---|---|---|---|
| US1 stop | `TurnStrip` draws nothing | 11 | stop by keyboard at 1280 and 390 px; Stopping and overdue; both windows; reader; desk folded, open and overdue at both heights |
| US2 queue | `QueueCard` draws no card | 20 | edit, remove and take back, and the form in view, at both widths; hold; Stopping and overdue; both windows; edit of a sent message; reader; the 4 geometry cases; desk folded, open and stopped at both heights |
| US3 hold | the shown hold is always none | 7 | hold and **Send queued** at both widths; stopped session; both windows; reader; desk stopped at both heights |
| US4 cut input | no caption and no **Show all of it** | 4 | the 1 MB input at both widths; answered elsewhere; reader |

With the view as it is: `turn-queue`, `desk`, `geometry`, `composer*` and `transcript-state`, 128 passed.

## Review round 1 fixes (A1 to A7, B5, B6)

Tests first, run against the code of `b926578`:

- red, orchestrator: `a_take_back_is_waited_for_longer_than_a_list` (`timeout`), `a_coordinators_session_is_not_stopped` (`ok`);
  `a_take_back_whose_daemon_is_gone_says_that_no_answer_came` with only its mapping taken out again (`refused`, "ended: DaemonOffline")
- red, Jest: 11 failed (time-out opens again, sign-in during a take, send and large editor during a take, no answer by code,
  coordinator's notice, refusal reason, the client's time for a take)
- red, Chromium: 9 failed (focus after **Stop**, **Stop the session** and **Send queued**; the coordinator desk's notice and folded reason)
- green: 16 `ws_turn_queue` cases, Jest and the 128 browser cases above
