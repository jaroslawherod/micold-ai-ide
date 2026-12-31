# Test list: 3247 (milestone 1, core)

Tests in `crates/micold-core/tests/coordination_settings.rs`.

| Behaviour | Trace |
|---|---|
| The value and source for every combination of present and absent levels (approval, auto-fix) | FR-002, FR-019, SC-001 |
| Auto-fix off is a coordinator value, on is the installation default | FR-004, FR-019 |
| Stored rows: an unreadable approval is required, anything else unreadable is absent | FR-015 |
| A setting without a coordinator level cannot be named | FR-001 |
| A source is `{ level, id?, name? }` | FR-019 |
| Approval per task from coordinator, registered project, installation; coordinators independent | FR-002, FR-015, SC-008 |
| Preview of a coordinator, selection or project change: projects, tasks, no-checks-green, confirmation | FR-012, FR-014 |
| The new requests parse; another choice is answered with the choices | FR-005, FR-001 |
| Setter is a write, preview is owner only | FR-006, FR-011 |
| Refusals and rows on the wire | FR-005, FR-014, FR-019, FR-020 |

## M3 (US5, core)

| Behaviour | Trace |
|---|---|
| Each of the four values is the coordinator's, else the project's with its identity, else the installation's | FR-002, FR-019 |
| A task overrides only `max_ci_bounces` | FR-001, FR-022 |
| Stored rows: in range is read, out of range or unreadable is absent and reported | FR-005, FR-015 |
| A value of the pace is written, read and parsed; a task cannot name the other three | FR-001, FR-005 |
| Each item is returned as often as its own limit says, the count stays | FR-022, FR-026 |
| Automatic start follows the candidate's `auto_start` | FR-023 |
| The wait in PLAN counts every coordinator's items, compared per candidate; a fast-path task is not held | FR-024 |
| The reminder comes after the hours given | FR-025 |

## M3 (US5, orchestrator)

| Behaviour | Trace |
|---|---|
| Only the tasks of a coordinator with `auto_start` in force start by themselves, per project where it has no value | US5 1, 3, FR-023 |
| The tasks of every coordinator that wait in PLAN count against the starting task's own limit; a fast-path task is not held | US5 2, 4, FR-024 |
| A task and its coordinator limit the failed attempts; the question lists all of them; a lower limit asks at the next one | US5 5, FR-022 |
| The reminder comes after the coordinator's hours, else the project's | US5 6, FR-025 |
| `list_queue` and the client's rows carry the four values with their source; the project's rules stay its own | FR-008, FR-020 |
| A value outside its range is refused; a change is pushed at once | FR-005, SC-006 |

## M3 (US5, client)

| Behaviour | Trace |
|---|---|
| A coordinator's numbers are fields with their range, saved with Enter or a button and removed with "Default"; automatic start is On, Off or Default; each says its source, per project where they differ | US5, FR-017, FR-019 |
| An operator changes the pace, a viewer only reads it | FR-006 |
| A task's limit of failed attempts is set in its dialog; its card counts against the limit in force for it | US5 5, FR-018, FR-022 |
| The project's settings say its pace is the fallback and name the coordinators with their own | FR-020 |
| The controls work by keyboard and fit 390 px in light and dark | FR-021 |
