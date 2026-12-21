# Contract: confirmation follow-up and outcome reporting (MCP tools)

**Feature**: 2349-mcp-late-confirmation | Extends
[034 contracts/mcp-tools.md](../../034-daemon-mcp-server/contracts/mcp-tools.md) (*Results*,
*confirm*). FR-015 folds this into that file.

## The argument

The six tools that can ask for a confirmation take an optional `confirmation_id`:
`delete_worktree`, `stop_session`, `delete_session`, `interrupt_session`, `send_session_input`,
`send_parent_input`.

```json
"confirmation_id": {"type": "integer", "minimum": 1,
  "description": "The id a needs_confirmation reply gave. Repeat the same call with it to get the user's answer: no new prompt opens."}
```

Not an integer ≥ 1 (string, float, 0, negative, null-like empty) → `invalid_input`, from the
arguments alone. Any other tool given `confirmation_id` → `invalid_input` (unknown argument, as
today).

## Check order with an id (FR-005)

1. the arguments alone → `invalid_input`;
2. the id: not issued by this daemon run, issued to another calling session, or issued for another
   tool or other arguments → `invalid_input` "no confirmation request <id> for this call"
   (one message for all three); ended → its outcome (below);
3. the contract's order: scope → input that needs the target → policy → state conflicts and no-ops;
4. the answer: allowed → the operation runs and the call returns its normal output; unanswered →
   wait up to 60 s (not past the retained period); declined, expired, target gone → that outcome.
   Before an allow is used: a target that resolves to another session or worktree than the prompt
   named (`send_parent_input` resolves its parent anew), or a target session whose process or
   open structured turn is not the one the prompt was about → `conflict` "the target changed since
   the prompt; make the call again without confirmation_id to ask again", nothing performed, the
   allow used up. `delete_worktree`: a changed loss → `conflict` (below).
   If the policy no longer needs a confirmation, the operation runs and the request ends as used.

A failure in step 3 leaves an allowed answer unused; the step 4 conflicts use it up (FR-017, FR-018). Without `confirmation_id` a call is new and
opens a new prompt, as today.

## Failure result

```json
{"content":[{"type":"text","text":"<category>: <message>"}],
 "structuredContent":{"error":{"category":"<category>","message":"<message>",
   "confirmation":{"outcome":"<outcome>","id":<id>}}},
 "isError":true}
```

`confirmation` is present on every confirmation failure and on nothing else; `id` is absent only
for `no_window`.

| outcome | category | message (`<id>` is the request id) |
|---|---|---|
| `pending` | `needs_confirmation` | `no answer in an application window within 60 seconds; the user can still answer request <id> for 10 minutes: repeat this call with "confirmation_id": <id> to get the answer` |
| `declined` | `refused_by_policy` | `declined by the user (request <id>)` |
| `expired` | `needs_confirmation` | `request <id> expired: it was not answered in time, or its answer was already used; make the call again without confirmation_id to ask again` |
| `no_window` | `needs_confirmation` | `no application window is open to confirm it` (unchanged) |
| `target_gone` | `not_found` | `the target or the calling session went away while waiting for confirmation (request <id>)` |

A follow-up's `pending` repeats the same id; its time left is the rest of the 10 minutes; the
message is the same fixed text.

`delete_worktree` follow-up whose worktree changed: `conflict` "the worktree changed since the
prompt (uncommitted files or unpushed commits differ); make the call again without
confirmation_id to ask again". No `confirmation` object: it is a state conflict, and the allow is
used up.

## Connection close

- First call, while it waits: unchanged — the prompt is withdrawn and nothing changes.
- After the first call returned `pending`, or while a follow-up waits: the prompt stays.

## Logging (034 FR-018, spec FR-016)

The one `info` line per mutating call gains, when the call carried or produced a request id,
`confirmation=<id>` and `confirmation_outcome=<outcome|allowed>`; a follow-up that failed with no
confirmation outcome (a `conflict`, or a scope or policy failure) logs the id only. A first call
allowed within 60 s logs neither. `outcome=` stays `ok` or the category. Text and prompt still never appear.

## Server instructions and tool descriptions

The MCP server's instructions (`crates/micold-core/src/mcp/jsonrpc.rs`) and the six tools'
descriptions say: when the reply is `needs_confirmation` with outcome `pending`, repeat the same
call with `confirmation_id` once the user may have answered.
