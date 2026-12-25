# Contract: client API (`crates/micold-core/src/platform/client_api/messages.rs`)

The TypeScript types are generated (`packages/protocol`). Every request below is added to `classify.rs` and to the scenarios of
`packages/protocol/tests/vectors/board-scenarios.json`, which the fake backend and `ws_board_contract.rs` both run (FR-033).

## Requests

| Request | Access | Answer | Refused |
|---|---|---|---|
| `hold_task { task }` | write | `task` | `forbidden`, `not_found`, `task_finished` |
| `resume_task { task }` | write | `task` | the same |
| `get_first_room { task }` | read | `first_room` | `not_found`, `task_finished` |
| `run_task_first { task, hold: [task] }` | write | `task` | the same, `held_dependency` (a picked task is one the chosen task comes after, directly or by way of others), `invalid_argument` (the task itself, over 200 ids) |
| `clear_task_first { task }` | write | `task` | `forbidden`, `not_found`, `task_finished` |

- Any task of the install's boards, of every coordinator, also while its coordinator is stopped (FR-026).
- `hold_task` of a held task, `resume_task` of one that is not held and `clear_task_first` without a mark answer the row, change nothing
  and store no event.
- `run_task_first` holds the ids it was given and no other; an id that ended or does not exist any more is passed over. On a first task it
  makes the mark the last one and clears a failed start. On a held task it also resumes it.
- Everything one request does is one transaction (FR-020).

## Changed answers of existing requests

| Request | Task on hold | Task that waits for room after a resume |
|---|---|---|
| `decide_task` approve, request changes; `retry_merge` | refused `on_hold` | as in REVIEW/SHIP today |
| `decide_task` reject | as today; `reject_todo` leaves it on hold in TODO | as today |
| every request that starts a session of the task's worker or puts input into it: `send_prompt`, `restart_session`, `start_worker_session`, `open_terminal`, `terminal_input`, `answer_permission`, `send_review` (by the worker of its location) | refused `on_hold`: resume the task | refused `waits_for_room`, naming the room |
| `answer_question` | accepted, kept | accepted, kept |
| `cancel_queue_task`, `reorder_queue_task`, `remove_task_dependency` | as today | as today |

The guard is one function over the request, like `refuse_on_worker`: a test walks every variant of `RequestBody` and fails on one that is
neither listed as guarded nor as harmless.

## `TaskRow`, new optional fields

```rust
pub hold: Option<TaskHold>,         // on hold
pub waits_since: Option<i64>,       // resumed, waits for room; `waiting` says for which
pub first: Option<TaskFirst>,

pub struct TaskHold { since: i64, by: OrderedBy, for_task: Option<String>, stopping: bool }
pub enum OrderedBy { User { name: String }, Coordinator }
pub struct TaskFirst { place: u32 /* 1 goes first */, since: i64, by: OrderedBy, lacks: Option<FirstLacks> }
pub enum FirstLacks {
    Room { full: Vec<FullRoom>, takers: Vec<Taker> },   // takers as in `first_room`: the card names them, those that need a person marked (FR-018)
    Dependency { on_hold: bool }, Blocked, CoordinatorStopped, StartFailed, NoSpace { next_try: i64 },
    CoordinatorFirst, Unreachable,
}
```

`stopping`: its worker could not be stopped yet. `holds_slot` stays and is false for both. `paused` items
of a column are those that wait for their dependency; the client counts held ones from `hold`. `WaitCause` gets `OnHoldDependency`: the
item it comes after is on hold.

## `first_room`

```rust
pub struct FirstRoom {
    task: String,
    full: Vec<FullRoom>,            // empty: there is room
    takers: Vec<Taker>,             // every task with a place of a kind in `full`
    after: Option<TaskName>,        // the task it comes after; `on_hold` when it is
}
pub struct FullRoom {
    room: RoomKind,                 // tagged `kind`: Phase { project, phase } | AllProjects | Machine | Pods
    count: u32, limit: Option<u32>,
    short: u32,                     // how many places have to be given back
    outside: Vec<Outside>,          // user_sessions | coordinators | other_workers | kept_pods | unreachable
}
pub struct Taker {
    task: String, title: String, project: String, coordinator: String, phase: TaskPhase,
    busy: bool, first: bool, needs_person: bool,
    frees: Vec<u32>,                // indices into `full`; a `Pods` room only while its worker is still starting
    pickable: bool,                 // false for the task the chosen one comes after
}
```

The picks free enough when for every `full[i]` at least `short` picked takers have `i` in `frees`. No daemon and no pod is named.
A taker frees a `Pods` room only while its worker is still starting (M1 gives back no pod of a worker that has run); when too few do, the
picks are not enough and the dialog says so; "Run first" can still be confirmed.
Scenario `all_pods_taken` of `board-scenarios.json` holds the shape of what the board shows then. That such takers free no place is the
orchestrator's reckoning (`tests/orchestrator/board.rs` `no_worker_that_runs_makes_room_for_a_pod`), and that the line stays not enough with
all of them ticked is the dialog's (`board.test.tsx`).

## User interface

Rules cited are of `docs/development/ui-design-rules.md`. The `ui-design` skill could not be loaded in the planning session, so the rules
were read by hand; the tasks unit runs it once and adds what it finds. No mockup covers the board, so M1 starts the client part with an
annotated screenshot of the four states below in both themes.

```text
IMPLEMENT  2/2  Full  · 1 on hold            Run "Fix the checks on main" first
┌──────────────────────────────┐             No free place: IMPLEMENT of api (2 of 2)
│ Paging bug                   │             ☐ Paging bug        IMPLEMENT · api-crew · working
│ ⏸ On hold · jaro · 5 min ago │             ☑ Search filter     IMPLEMENT · api-crew · waits for an answer
│ ⏳ The checks failed          │             Login form          IMPLEMENT · comes before this task, cannot be picked
│ [Resume] [Run first]         │             ✓ Enough: 1 of 1 place is freed
└──────────────────────────────┘                                              [Cancel] [Run first]
```

- **Marks** (`Mark`, icon 16 with words, R-ICON-1, R-ICON-2, R-COLOR-4): on hold `pause-circle-outline`, first `flag-outline` with
  "First" or "First, 2nd in order", waits after a hold `timer-sand`. Texts in `bodySmall`, times by `RelativeTime` (R-TYPE-1).
- **Column header**: "{count} on hold" beside the paused count, words only, gap `spacing.sm` (R-SPACE-2, R-SPACE-3).
- **Actions** on the item, as the present outlined buttons, at least 40 px high (R-DENS-1); none is destructive, so none asks for confirmation
  but the choice of tasks (R-BTN-2). "Run first" is one press from the board: 3 steps in all (SC-004).
- **Dialog** `RunFirstDialog.tsx` on `AppDialog` (R-DIALOG-1), primary action last and one per view (R-BTN-1); rows of `Choice` with
  `role="checkbox"`, a second line in `bodySmall` (R-LIST-1). The line that says whether it is enough is a polite live region (R-BANNER-1).
  Loading: a small progress indicator in the place of the list (R-STATE-2); a failed read: an error banner with a retry, which does not scroll (R-STATE-3); an empty list
  says who has the room (R-STATE-1). It opens also when there is room, says so, and confirms at once.
- **Narrow**: the dialog's list scrolls inside, the actions stay visible; the item's buttons wrap. RTL by logical layout, as the board today.
- **Themes**: roles only (R-THEME-1). **Deviations**: none.
- **`ui-design`** (run in the build): adds R-PRIN-3 and R-BTN-1 (the one filled button is "Run first" in the dialog), R-TYPE-2 (two roles in
  the dialog's body, `bodyMedium` and `bodySmall`) and R-DIALOG-1 for a phone (the same dialog at full width). It found no deviation. The
  pictures of the four states and the dialog, in both themes and at 1280 and 390 px, go with the pull request (no screenshot is committed); they were taken of the
  built screens and not before the code, as this section's sketch was the plan.
- **Names of the buttons**: what is spoken begins with what is written ("Put on hold: Paging bug"), so that a voice command finds it.
- **Texts**: keys `board.hold.*`, `board.first.*` in `en.json` and `pl.json`, with ICU plurals for counts (en: one, other; pl: one, few,
  many, other). `board.columnEmpty` is shown when the column has no item, no longer when its counts are 0.
