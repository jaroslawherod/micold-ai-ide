# Plan (#3178)

Reuses: `ChangesView`/`DiffView`/`LineComments`/`useReview`, `DecisionDialog`, `decide_task`,
`micold_core::review::prompt`, the board session loop's answer resume (#2899). Visual rules:
`docs/development/ui-design-rules.md` (R-ids via `ui-design`): `IconAction` for the button, tokens only.

## Contract

Client API (`micold-core` `platform/client_api`, TypeScript regenerated into `packages/protocol`):

- `send_task_feedback { task, note?, request_changes (default false), heads: [DecidedHead] }` answered
  `task { task: TaskRow }`. Owner and operator only (classified like `decide_task`). `heads` is used with
  `request_changes` in REVIEW/SHIP, as `decide_task`; empty in CI and for a plain send.

Orchestrator (`send_task_feedback`):

1. Find the task, its unit and the worker's daemon, project and worktree. Check refusals (FR-006).
2. Read the drafts of the worktree (working tree and, per open PR of the task, that PR) from the daemon,
   rendered to text (daemon protocol below). Unreachable daemon: go on with the note alone.
3. text = note, then each rendered batch. Over 16 KiB: `too_large`.
4. `request_changes`: the existing decide path with kind Changes and note = text (core and
   `decisions_store` accept Changes in CI as well as REVIEW/SHIP). Else: an event of type `feedback` in the
   worker's inbox with the text; a parked worker is resumed for it without a phase change (extend
   `owes_answer`/`answer_resumes` to it).
5. Only after 4 succeeded: mark the rendered drafts sent.

Daemon protocol (version bump): `ReviewRender { project, worktree_dir, pr: Option<PrSend> }` answering the
prompt text (the same builder as `ReviewSend`) and comment ids without changing state; and
`ReviewMarkSent { project, worktree_dir, ids }`. `ReviewSend` is unchanged.

## Client

- `history.ts`: `task=<id>` beside `changes=<location>`.
- A `ReviewTaskButton({ unit })`: finds the open task of the unit and its session's location in the
  snapshot; renders nothing otherwise.
- `ChangesView` in task mode: the PR source by default; a feedback bar (note field, draft count, Send,
  Request changes in ci/review_ship, Approve for the owner in review_ship) in place of the send of
  `ReviewBar`; "Sent" and refusal states.
