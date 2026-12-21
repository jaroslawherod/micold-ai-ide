# Contract: wire changes (daemon protocol 109 → 110, client API)

**Feature**: 2349-mcp-late-confirmation | Extends
[034 contracts/protocol-delta.md](../../034-daemon-mcp-server/contracts/protocol-delta.md) §2.

## Daemon → window: `DaemonMsg::ConfirmationRequested`

```rust
ConfirmationRequested {
    id: u64,                 // now seeded per run (wall-clock ms × 1 000), < 2^53
    project, caller, caller_label, operation, target_label, loss, self_targeted, // unchanged
    expires_in_ms: u32,      // time left of the current phase: the 60 s, or the 10 min retained period
    #[serde(default)]
    retained: bool,          // NEW: the agent's call no longer waits; the answer applies on its follow-up
}
```

- Sent when a prompt opens (`retained: false`), again with the same id when its 60 s pass
  unanswered (`retained: true`, `expires_in_ms` = 600 000), and on replay to a window that
  connects (with the current phase and time left).
- `ConfirmationWithdrawn { id }` unchanged; sent on every answer, on the retained period's end, and
  when the target or caller goes away.
- `ClientMsg::ConfirmationAnswer { id, allow }` unchanged; it now also answers a retained prompt.
- `PROTOCOL_VERSION` 109 → 110 (doc line in `version.rs`); `MIN_COMPATIBLE_PROTOCOL_VERSION` stays
  97. An older orchestrator ignores `retained` and shows the prompt with its longer timer; a newer
  orchestrator reads an older daemon's prompt as `retained: false`.

## Orchestrator → client: `PendingConfirmation` (client API)

```rust
pub struct PendingConfirmation {
    // daemon, id, operation, target, requester, expires_in_ms, self_targeted,
    // unsaved_files, unpushed_commits: unchanged
    /// The agent's call no longer waits; it applies the answer when it asks again (#2349).
    #[serde(default)]
    pub retained: bool,
}
```

`expires_in_ms` is the time left when the list was sent, of whichever phase the prompt is in.
Regenerate `packages/protocol/schema/client-api.schema.json` (`micold-api-schema`) and the TS
types (`scripts/api-types.sh`); the mock API in `packages/protocol/src/mock` sets `retained`.

## Client dialog (`ConfirmationHost`)

For a `retained` item, below the request line:

- `confirmation.retained`: "The agent is no longer waiting. It will apply your answer when it asks again."
- `confirmation.expiresIn`: "Expires in {time}." with `{time}` as `m:ss`, from a deadline taken at
  receipt and refreshed every second.

Confirm and Deny keep their labels and behaviour; answering withdraws the prompt from every
window as today. Polish strings in `pl.json`.
