# Research: Web composer model picker (#1737)

Every decision below was settled by reading the code on `origin/main` 196f49f71; nothing needed a
recording, because the daemon's model switching (#943) is reused unchanged (spec *Assumptions*).

## What exists and what does not

| Piece | Where | State |
|---|---|---|
| Model choice, persisted | `micold_core::session` `Session.model: ModelChoice`; `micold-daemon/src/catalog.rs` `Catalog::set_model` | exists |
| Name validation | `micold_core::structured::model` `ModelName::parse`, `MAX_MODEL_NAME_BYTES = 128` | exists |
| Ask a running CLI, defer past a turn, restore a refused deferred pick, last pick wins | `micold-daemon/src/state.rs` `pick_model`, `finish_model_pick`, `follow_model_answer`; `structured.rs` `ask_model`, `model_answer` | exists |
| Daemon wire | `protocol/messages.rs` `ClientMsg::SetSessionModel`, `SessionSummary.model`, `SessionSummary.provider` | exists |
| Reported models | `StructuredEvent::CommandsReported { models: Vec<ReportedModel> }` (`structured/event.rs`) in each session's event history | exists |
| Transcript notes | `StructuredEvent::ModelChanged { model }`, `ModelRefused { model, message }` | exist; dropped by `client_api::content::entries` (`_ => {}`) |
| Model at create | `ClientMsg::SessionCreate` | **no `model` field** |
| Client API (`/api/ws`) | `client_api::messages` | **no `set_model`, no `Session.model`, no provider, no model list** |
| Web client | `apps/client`, `packages/protocol` | **nothing** (2061 plan.md:1011: "the web has no model picker") |

## R1 — `set_model` on `/api/ws`, copied from `set_effort`

- **Decision**: a write request `{"type":"set_model","daemon","session","model"?}`; absent `model`
  is Default. The orchestrator parses it with `ModelName::parse` (refused `invalid_model` with the
  parser's sentence) and sends `ClientMsg::SetSessionModel` through `Directory::operate`, waiting
  `CREATE_DEADLINE` as `effort` does (an idle session's CLI answers first). The daemon's
  `OperationError` becomes `refused` with reason `model_refused` and the daemon's text (Claude Code's
  reason for an idle refusal; `TERMINAL_MODEL_REFUSAL` for a terminal session) as `message`.
- **Rationale**: the effort request is the shipped shape for the same kind of change; the daemon side
  already answers both. A fixed reason code lets the client tell "Claude Code refused" (show the text
  as given) from the orchestrator's own refusals (translated by `refusalMessage`).
  Mechanism: `Directory::operate_with` with a reason function that returns `model_refused`, and
  `structured_only = false`, so a terminal session reaches the daemon and its `TERMINAL_MODEL_REFUSAL`.
- **Rejected**: `operate` as effort uses it: its `reason` is the daemon's error kind name
  (`refusal_reason(kind)`), which the client's `refusalMessage` maps to `refusal.unknown`, so the
  composer would not know to show `message`, Claude Code's reason (FR-006, SC-003).
  A separate HTTP route: the client API is WebSocket only.

## R2 — The session row carries `model` and `provider`

- **Decision**: `client_api::Session` gains `model: Option<String>` (absent for Default; always absent
  for a terminal session) and `provider: Option<String>` (the provider id `directory::provider_id`
  gives, e.g. `claude_code`; absent from an orchestrator that predates it). Both are filled in
  `directory.rs` where `effort` is, from `SessionSummary.model` / `.provider`.
- **Rationale**: the row is what every client already follows; an accepted change persisted by
  `Catalog::set_model` (same `change_session` path as `set_effort`) reaches every client through the
  same feed that already carries `effort` within the 1 s of SC-002. The provider lets the client show
  the chip only for Claude Code (FR-009); today the client does not know a session's CLI.
- **Rejected**: a `model_changed` push: a second path that can disagree with the row. Deriving
  "Claude Code" from the presence of `model`: Default is absent too.

## R3 — The model list rides on the transcript

- **Decision**: `transcript_opened` gains `models` (the last `CommandsReported.models` in the snapshot,
  absent when none), and a new push `models_reported { session, models, raw? }` follows each
  `CommandsReported` the relay forwards. Each row is `{ value, display_name?, description? }`
  (`ReportedModelRow`); effort support is not sent. New `client_api::content::reported_models(events)`
  picks the last list.
  `TranscriptOpened` is built in `orchestrator/directory.rs`; the push comes from the relay in
  `orchestrator/transcript.rs`, whose step yields the list beside the entries.
- **Rationale**: the composer exists only while the transcript is open, and the list is per spawn,
  already in the event history the relay reads; no daemon wire change. A re-launch reports again, so
  the push keeps the list current.
- **Rejected**: a field on the session row: every row of every listing would carry a list only the open
  composer reads, and `SessionSummary` would need a daemon wire bump. A `list_models` request: a
  round trip per composer for data the transcript open already reads.

## R4 — Transcript markers

- **Decision**: `content::entries` maps `ModelChanged { model }` to a `Role::System` entry of new kind
  `model_changed` (text = the resolved model) and `ModelRefused { model, message }` to kind
  `model_refused` (text = Claude Code's reason, new optional `ContentEntry.model` = the refused name).
  Both are shown with and without `raw`. The web transcript draws them as one-line markers through
  its existing status-line component with translated wording ("Model: {model}", "Model {model} not
  used: {reason}").
- **Rationale**: FR-005 (marker) and FR-006 (deferred refusal in the transcript); the desktop showed
  both (`transcript::EntryKind::ModelChanged { model, refused }`). Separate kinds keep the client's
  wording translatable instead of English text from the orchestrator.
- **Rejected**: `status` entries with English text (breaks Principle V's i18n rule). Mapping
  `EffortChanged` too: out of scope (the effort chip shipped without it).

## R5 — Model at create: `SessionCreate.model`

- **Decision**: append `model: ModelChoice` (`#[serde(default)]`) to `ClientMsg::SessionCreate`; the
  daemon stores it in the new record before the first launch (`server.rs` unpacks it and passes it
  through `state.rs` and `catalog.rs` `create_session_in_mode`, beside `permission_mode`), so the first spawn passes `--model` through the existing #943 launch
  argv and the first prompt runs on it. `PROTOCOL_VERSION` → `N` (the next free version
  when M2 starts: 110 today, unless 2349's bump lands first), new
  `MODEL_AT_CREATE_PROTOCOL_VERSION = N`; `MIN_COMPATIBLE_PROTOCOL_VERSION` stays 97. The client
  API's `create_session` gains `model?` (validated `invalid_model` as R1). The orchestrator refuses a
  non-Default `model` for a daemon below `N` with `daemon_outdated`, as `predates_first_prompt` does;
  `model` with a terminal kind or another provider is refused `not_structured`.
- **Rationale**: a postcard frame read by an older daemon drops the trailing field silently, so the
  version check is what stops a choice from vanishing. Storing before launch is the only order that
  makes the first prompt run on the model (FR-012).
- **Rejected**: create, then `set_model`, then the first prompt: the create launches at once and
  types the first prompt itself, so the change would race the first turn. A refusal of the launch
  model is the daemon's existing stored-choice handling (D5): reused unchanged.

## R6 — The chip: always shown, `ChoiceChip` + a typed-name dialog

- **Decision**: `ModelChip` in `Composer.tsx` sits first in the `composer-actions` row and is shown
  whenever the session is a structured Claude Code session, with no + menu toggle. Options: Default,
  the reported rows (a `default` value merged into Default; label = display name, else value;
  description as the option's second line), else `sonnet`/`opus`/`haiku`, the current choice when
  not listed, then **Other model…**, which opens `ModelNameDialog` (a text field validated as you type
  by `validateModelName`, confirm disabled while invalid). The label is "Model: {name}" with the
  display name when the row lists it.
- **Rationale**: spec Story 1 scenario 1 and SC-001 (two interactions) require the chip to be there
  when the composer shows; the effort and mode chips sit behind the + menu (#2208) and a toggle would
  make it four. `ChoiceChip` is the shared chip; it gains an optional `description` per option
  (typed prop, Principle VIII).
- **Rejected**: the + menu toggle (fails SC-001); a free-text field inside the menu (Paper's `Menu`
  closes on focus loss and is not keyboard-friendly on WebKit).

## R7 — One shared text-entry dialog

- **Decision**: new shared `components/TextEntryDialog.tsx` (`AppDialog` + `TextInput`, props
  `visible, title, label, initial, validate(value) → MessageId | null, confirmLabel, onConfirm,
  onDismiss, testID`). `ModelNameDialog` is a thin use of it in the composer and in the New session
  dialog. `RenameDialog` is not migrated in this feature (it carries request state).
- **Rationale**: Principle VIII: the typed name is needed in two places; a shared primitive avoids two
  copies.
- **Rejected**: copying `RenameDialog`'s field (duplication budget, review gate).

## R8 — Client-side validation mirrors `ModelName::parse`

- **Decision**: `validateModelName(name)` in `packages/protocol/src/model.ts` returns `blank`,
  `whitespace`, `flag` (leading `-`) or `too_long` (> 128 UTF-8 bytes, `TextEncoder`), or `null`;
  each maps to an i18n key. The orchestrator and daemon refuse the same names (FR-007).
- **Rationale**: the reason is shown before anything is sent (Story 2 scenario 3); bytes, not
  characters, match the Rust bound.
- **Rejected**: validating only in the orchestrator (a round trip before the dialog can say why, and
  no reason while typing); counting characters (`length`), which passes a 129-byte multibyte name the
  daemon refuses.

## R9 — In-flight, races and failures

- **Decision**: the chip uses `useChipRequest` (busy disables it; a failure shows `ChipFailure`).
  `ChipFailure` gains an optional `detail` string shown verbatim: the `message` of a `model_refused`
  refusal. A transport failure shows `model.failed` + the generic reason. The chip always names the
  row's model, so a refusal leaves it on the previous one, and the daemon's pick counter makes the
  last accepted pick win (FR-010) with no client logic.
- **Rationale**: the effort chip's pattern (FR-008); the row is the single source of truth.
- **Rejected**: optimistic client state (shows the pick before Claude Code accepts it, and must be
  rolled back on refusal, against SC-003); a chip-local state machine for races (duplicates the
  daemon's pick counters).

## R10 — Mock backend and the real-path e2e

- **Decision**: `packages/protocol/src/mock/index.ts` gains `setModel` (upserts the row; a name in
  the mock's refused set, `refuse-me`, rejects with `model_refused` and a fixed reason), `model` on
  `createSession`, and a reported list on transcript open. The stack fake CLI
  (`apps/client/e2e/stack/fake-cli/claude`) answers `set_model` (success with the name; error for
  `refuse-me`) so `e2e/stack/structured.spec.ts` drives the real orchestrator and daemon.
- **Rationale**: FR-011 (mock e2e on three engines) and Principle I (one e2e through the real path).
- **Rejected**: mock-only e2e (hides whether the orchestrator and daemon carry the change, against
  Principle I); stack-only e2e (the stack suite does not run every FR-014 case on three engines).
