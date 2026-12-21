# Data model: Web composer model picker (#1737)

Existing types are reused; only the client API and one daemon message grow. NEW marks additions.

## Model choice (exists)

`micold_core::structured::model::ModelChoice`: `Default` or `Named(ModelName)`. `ModelName::parse`
refuses blank, any whitespace, a leading `-`, more than `MAX_MODEL_NAME_BYTES` (128) bytes
(`ModelRefusal::Invalid`). Persisted on the session record (`Catalog::set_model`), one per session
(Principle II). On the client API it is `Option<String>`: absent = Default.

## Reported model (exists, daemon side)

`structured::event::ReportedModel { value, display_name?, description?, effort? }`, held by
`StructuredEvent::CommandsReported` at each spawn. The client sees **ReportedModelRow** (NEW,
`client_api::messages`): `{ value: String, display_name?: String, description?: String }`.

Picker rule (client, FR-002): rows with `value == "default"` merge into Default; an empty or absent
list is replaced by `sonnet`, `opus`, `haiku`; a current choice not in the list is added.

## Model change answer (exists, daemon side)

`ModelPick::Answered | Asked` → on `/api/ws`: `ok` (accepted now, or deferred to the turn end), or
`refused`:

| reason | message | when |
|---|---|---|
| `invalid_model` (NEW) | the `ModelRefusal` sentence | name fails `ModelName::parse` (orchestrator) |
| `model_refused` (NEW) | Claude Code's text, or `TERMINAL_MODEL_REFUSAL` | the daemon's `OperationError` |
| `daemon_outdated` | fixed sentence | `create_session.model` for a daemon < protocol `N` |
| `not_structured` | fixed sentence | `create_session.model` with a terminal kind or another CLI |

## Client API additions (`crates/micold-core/src/client_api/messages.rs`)

| Type | Field | Type | Notes |
|---|---|---|---|
| `RequestBody::SetModel` NEW | `daemon`, `session`, `model?` | `String`, `String`, `Option<String>` | write request (`may_drive`) |
| `RequestBody::CreateSession` | `model?` NEW | `Option<String>` | structured Claude Code only |
| `Session` | `model?` NEW | `Option<String>` | absent = Default or terminal |
| `Session` | `provider?` NEW | `Option<String>` | `provider_id(SessionSummary.provider)` |
| `ServerBody::TranscriptOpened` | `models` NEW | `Vec<ReportedModelRow>` | skipped when empty |
| `ServerBody::ModelsReported` NEW | `session`, `models`, `raw` | push | after each `CommandsReported` |
| `EntryKind` | `ModelChanged`, `ModelRefused` NEW | | from the daemon notes |
| `ContentEntry` | `model?` NEW | `Option<String>` | the refused name, on `model_refused` only |

TypeScript: regenerated into `packages/protocol/src/generated/client-api.ts` by `mise run api-types`
(`scripts/api-types.sh`); hand mapping in `packages/protocol/src/wire.ts` and `types.ts`
(`Session.model?`, `Session.provider?`, `ReportedModel`), `api.ts` (`setModel`, `createSession`
option `model`).

## Daemon wire (`crates/micold-core/src/protocol/messages.rs`)

`ClientMsg::SessionCreate.model: ModelChoice` NEW, appended, `#[serde(default)]`, always written.
`PROTOCOL_VERSION` `N`; `MODEL_AT_CREATE_PROTOCOL_VERSION = N` NEW in `protocol/version.rs`. `N` is the
current `PROTOCOL_VERSION` + 1 when M2 starts (110 today; the 2349 design on main also claims 110,
so whichever lands second takes the next number).

## Client state

- Composer (per open transcript): `models: ReportedModelRow[] | undefined` from the transcript
  state (`transcript_opened.models`, replaced by each `models_reported`); `busy`, `failure`,
  `detail` from `useChipRequest`; `typing: boolean` (the dialog open).
- New session dialog: `model: string | null` (null = Default, preselected); reset when the daemon or
  the provider changes, as `mode` is.

No state transitions beyond the daemon's existing ones (#943 data-model *Model pick*).
