# Spec: review a task's changes in the app (#3178)

Feedback stays in Micold (nothing is posted to the pull request).

## Stories and acceptance

**US1 (P1) Open a task's changes.** Beside each pull request link of a task (board card, workers table,
Desk worker list, coordinator PR list, decision dialog, go-ahead question) and on every open task whose
worker started, a review icon button (label and tooltip "Review changes", 44 px target) opens the task's
changes per file, on phone and wide layouts. It opens on the pull request source when there is one, else
the working tree. No button for TODO or ended tasks, or a PR no task owns. Line comments as in the
Changes view (#482, #1149).

**US2 (P1) Send feedback.** In that view the user writes an overall note and line comments and sends both
to the task's worker. A parked worker is brought back. The phase does not change. "Sent" is shown, or the
refusal with its reason; on refusal the note and drafts stay.

**US3 (P1) Request changes.** In CI and REVIEW/SHIP "Request changes" sends the same text and returns the
item to IMPLEMENT (#2814 FR-041). In CI this is new.

**US4 (P2) Approve.** In REVIEW/SHIP an owner gets "Approve", opening the existing decision dialog. Reject
stays on the board.

## Requirements

- FR-001: A viewer reads the changes and gets no send, request or approve control.
- FR-002: Sending needs a note or at least one draft comment.
- FR-003: The sent text (note plus rendered comments) is at most 16 KiB; over it the send is refused.
- FR-004: Comments delivered are marked sent; `report_review_comment` works for them as before. Comments not
  delivered stay drafts.
- FR-005: Every send is in the audit log with user and task (request changes: as #2814 FR-048).
- FR-006: Refusals: forbidden, not_found, on_hold, ended (no worker), not_in_review (request changes outside
  CI and REVIEW/SHIP), heads_changed, already_decided, too_large, note_required (nothing to send), offline
  (request with drafts whose worker's files cannot be reached).
- FR-007: A worker whose files cannot be reached (pod released) shows the offline state; a note alone can
  still be sent.
