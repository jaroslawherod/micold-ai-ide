# Feature Specification: HANDOFF phase between SHIP and DONE

**Issue**: #3159. **Related**: #2814 (board), #2968 (parked workers), #3155 (out of scope). **Created**: 2026-12-29.

## Why

A merge ends a task and stops its worker at once. Nobody checks that the task is complete, and the post-merge steps of the worker's
instructions (verify acceptance, close the issue, file follow-ups) never get a turn. "Handoff" there and the phase here are the same
thing: the phase is when those steps run, and the report is how they end.

## Decisions (owner, 2026-12-29)

| # | Question | Decision |
|---|---|---|
| Q1 | Work is left | In-scope work returns the task to IMPLEMENT on the same worker (new pull request, usual checks and approval). The rest is filed as follow-up issues, listed in the report, and the task is DONE. |
| Q2 | Who closes the issue | The worker, when the task is complete. If the close is refused it does not work around it: it reports the issue open and recommends closing. The runtime never closes. |
| Q3 | Slot and pod | HANDOFF has no phase limit and is outside the PLAN/IMPLEMENT cap. A parked worker is brought back like a returned task. |
| Q4 | No pull request or no issue | A task without a pull request passes through HANDOFF like any other (changed by Q6). Without an issue the issue answer is `none`. |
| Q5 | #3155 | Separate. |
| Q6 | #3060's hand-off | One mechanism (owner, 2026-12-30): #3060's hand-off runs inside HANDOFF, `report_hand_off` carries the answers, `report_done` takes none. |

## Requirements

- **FR-001**: `HANDOFF` is a phase after `REVIEW/SHIP`, on the board, in `list_queue` and in the client. It has no limit and takes no place.
- **FR-002**: A task with a flow whose pull requests are all merged, or whose worker reported success without one, enters HANDOFF, also when
  a block is set. A task with no worker to ask (none started, unit closed, coordinator removed), and one without a flow, ends DONE as before.
- **FR-003**: In HANDOFF the worker gets the hand-off of #3060 (FR-028, FR-031): brought back if parked, typed its turn, two tries.
- **FR-004**: `report_hand_off` takes `prs_merged` (bool), `changes_needed` (in-scope changes, list), `issue` (`closed`, `open`, `none`),
  `remaining` (what else is left, list) and `body`.
- **FR-005**: A report is refused `handoff_contradicts` when `prs_merged` is true while a pull request of the task is not merged, or false with
  nothing in `changes_needed` or `remaining`. `issue: open` needs a non-empty `remaining` or `changes_needed`.
- **FR-006**: A report with empty `changes_needed` ends the task DONE. With entries it returns the task to IMPLEMENT (cause `work_left`); the
  merged pull requests do not send it to HANDOFF again. A new merge, or a new success report, does.
- **FR-007**: A hand-off that is given up, a closed unit or a removed coordinator ends the task DONE with no report.
- **FR-008**: The latest report is stored with the task and shown in `list_queue` and on the board. A task that ended DONE after HANDOFF
  without one shows that there is none.
- **FR-009**: Tasks that depend on a task may start once it is in HANDOFF: its work is merged.

## Acceptance

See #3159.
