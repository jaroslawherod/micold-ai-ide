# Data model: Composer model, effort and permission controls (#2344)

No storage change. The daemon already stores the model choice per session
(`crates/micold-core/src/session.rs` `model: ModelChoice`, `SessionSummary.model` in
`crates/micold-core/src/protocol/messages.rs`). This feature only exposes it on the client API.

## Session model choice (client API)

| Where | Field | Type | Meaning |
|---|---|---|---|
| `client_api::messages::Session` (new field) | `model` | `Option<String>`, absent when `None` | The session's model choice: absent for the CLI default, else the model name. Older rows without it read as Default. |
| `RequestBody::SetModel` (new) | `daemon`, `session` | `String` | The session. |
| | `model` | `Option<String>`, absent or `null` for the default | The choice to set. |

- **Mapping** (`orchestrator/directory.rs` `add_project`): `ModelChoice::Default` to `None`,
  `ModelChoice::Named(n)` to `Some(n.as_str().to_owned())`.
- **Client mapping** (`packages/protocol/src/wire.ts`): the wire row's `model` is copied to the
  client `Session.model?: string` (`packages/protocol/src/types.ts`) when present, as `effort` is.
- **Validation** (`orchestrator/directory.rs`, new `model()`): `Some(name)` must pass
  `ModelName::parse` (non-blank, no whitespace, not starting with `-`, at most 128 bytes), else
  `refused` `invalid_model`. `None` is `ModelChoice::Default`.
- **Generated TypeScript**: `Session.model?: string | null` and the `set_model` request variant in
  `packages/protocol/src/generated/client-api.ts`.

## Offered model (client only)

The chip's option list, derived, not stored:

`["default", "sonnet", "opus", "haiku"]`, plus `current` appended when `current` is none of them.

- `current = session.model ?? "default"`.
- Picking `"default"` sends `setModel(ref, null)`; any other value sends `setModel(ref, value)`.
- Label: catalog key `model.<value>` for the four known values, else the name itself.

## Chip request state (client only, per chip, per mounted composer)

| State | Meaning |
|---|---|
| `busy` | This chip's request is in flight; the chip is disabled. The other two chips are unaffected. |
| `failure` | The reason key of the last refused request, shown under the title `model.failed`; cleared by the next request and, for the model chip, when `session.model` changes (as the mode chip clears on `mode`). |

State transitions are those of the existing `useChipRequest` (moved, unchanged).
