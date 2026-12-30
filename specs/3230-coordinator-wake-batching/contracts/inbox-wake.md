# Contract: a coordinator's inbox and its wake-up line

Amends, for the coordinator's inbox only, `specs/2778-coordinator-web/contracts/mcp-tools.md` (`read_inbox`). The worker's inbox, the tool's arguments and the form of its answer stay.

## The line

`N message(s), call \`read_inbox\``, as today. N is the number of messages `read_inbox` would return at that moment.

| Class | First line |
|---|---|
| now | when it is stored |
| grouped | more than 60 and at most 70 seconds after the oldest was stored |
| quiet | more than 30 minutes and at most 10 seconds more after the oldest was stored |

- No first line while an earlier line is outstanding: typed, and `read_inbox` not called since. Withdrawn events and closed questions do not count.
- The upper bounds hold while the session takes a line. Otherwise the line comes when it does.
- Repetitions: spec FR-009.

## `read_inbox` of a coordinator

1. Acknowledges the ids in `ack`. An id that is withdrawn, unknown or another reader's is passed over without an error.
2. Returns every message that is neither acknowledged nor withdrawn nor a closed question, of every class, also before it is due. An empty inbox is no error.
3. Marks what it returned. When the marks cannot be stored, the call fails with `internal`, and the next one returns the same messages.

## Event bodies

- `worker_back` gets `"resumed": true | false`. The other fields stay.
- `worker_no_room`, `capacity_free` and `stuck` keep their fields.

## Request ids

- `stuck`: `<unit>:stuck:<last activity>`, as today.
- `capacity_free` where workers have no pods of their own: `capacity_free:<coordinator>:v<version>`, with `:w<n>` behind it once n > 0 offers to this coordinator were withdrawn.

## The guide's table

`docs/user-guide/agent-tools.md`, *Being told a message is waiting*: a table with the columns `Message`, `Wakes the coordinator` and `When it comes`. Each `CoordinatorEvent` has one row that starts with its type in backticks; `worker_back` and `worker_no_room` have two. The second column is `at once`, `within about a minute` or `not by itself`. Questions, dones and notices have a row too. The text beside it explains the 60 seconds, the 30 minutes and withdrawn events.
