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
| Q4 | No pull request or no issue | A task without a pull request gives the answers in its `report_done` and goes to DONE. Without an issue the issue answer is `none`. |
| Q5 | #3155 | Separate. |

## Requirements

- **FR-001**: `HANDOFF` is a phase after `REVIEW/SHIP`, on the board, in `list_queue` and in the client. It has no limit.
- **FR-002**: A task whose pull requests are all merged enters HANDOFF (cause `merged`) from PLAN, IMPLEMENT, CI or REVIEW/SHIP, also when
  a block is set. A task with no worker to ask (none started, unit closed, coordinator removed) ends DONE as before.
- **FR-003**: On entering HANDOFF the worker gets a `handoff` event that says what to answer. A parked worker is brought back.
- **FR-004**: `report_done` takes `handoff`: `prs_merged` (bool), `changes_needed` (in-scope changes, list), `issue` (`closed`, `open`, `none`),
  `remaining` (what else is left, list).
- **FR-005**: `handoff` is required from a task's worker in HANDOFF, and from one that reports `succeeded` without a pull request in PLAN or
  IMPLEMENT. Without it the call is refused `handoff_required`.
- **FR-006**: A report is refused `handoff_contradicts` when `prs_merged` is true while a pull request of the task is not merged, or false with
  nothing in `changes_needed` or `remaining`. `issue: open` needs a non-empty `remaining` or `changes_needed`.
- **FR-007**: In HANDOFF a report with empty `changes_needed` ends the task DONE. With entries it returns the task to IMPLEMENT (cause
  `work_left`); the merged pull requests do not send it to HANDOFF again. A new merge does.
- **FR-008**: In HANDOFF a closed unit or removed coordinator ends the task DONE with no report. A failed or stopped worker marks it blocked.
- **FR-009**: The latest report is stored with the task and shown in `list_queue`, on the board and in the coordinator's `done` message. A task
  that ended DONE after HANDOFF without one shows that there is none.
- **FR-010**: Tasks that depend on a task wait for DONE to merge, as before.

## Acceptance

See #3159.
