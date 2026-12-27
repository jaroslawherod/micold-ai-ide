# Contract: board rules and `auto_started`

`list_queue` `rules` and `BoardRules` add `auto_start` (bool) and `max_waiting_in_plan` (int 1..=100).
Config key paths: `kanban.rules.auto_start`, `kanban.rules.max_waiting_in_plan`; board file `rules.*`.
An out-of-range value is refused as `InvalidKanban` naming `rules.max_waiting_in_plan` and `1 to 100`.

Coordinator event `auto_started`, inbox text "auto-started: <title>": body `{ task, title, project, target }`.
`start_task`, `capacity_free` and their schemas are unchanged.
