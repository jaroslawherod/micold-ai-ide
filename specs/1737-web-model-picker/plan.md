# Implementation Plan: Web composer model picker

**Branch**: `feat/1737_triage-web-composer` | **Date**: 2026-12-09 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/1737-web-model-picker/spec.md`

## Summary

The daemon already stores, asks, defers, answers and restores a structured session's model (#943);
the gap is the client API and the web client. The plan adds `set_model` to `/api/ws` beside
`set_effort` (R1), `model` and `provider` on the session row so every client sees the choice and
only Claude Code sessions get a chip (R2), the reported model list on the transcript open and a
`models_reported` push (R3), `model_changed`/`model_refused` transcript entries (R4), and `model` on
`create_session` carried to the daemon by a new `SessionCreate.model` field (wire `N`, the next free protocol version when M2 starts; 110 today) so a model
picked in the New session dialog is stored before the first launch (R5). The web composer gets an
always-visible model chip on the shared `ChoiceChip` with an **Other model…** entry that opens a
new shared `TextEntryDialog` (R6, R7), client validation mirroring `ModelName::parse` (R8), and the
effort chip's busy/failure handling (R9); the mock backend and the stack fake CLI learn `set_model`
(R10). `/model` stays out (FR-013, #2333). Details: [research.md](research.md),
[data-model.md](data-model.md), [contracts/model-ws.md](contracts/model-ws.md).

## Technical Context

**Language/Version**: Rust stable (workspace toolchain); TypeScript (client, `packages/protocol`)

**Primary Dependencies**: existing only: `serde`, `schemars` (client API schema), `postcard`
(daemon wire), React Native Web + `react-native-paper`, Playwright. No new crate or npm package.

**Storage**: none new. The model choice is the existing `model` of the session record; the daemon's
catalog writes it (`Catalog::set_model`), also at create (R5).

**Testing**: core unit tests (`client_api::messages`, `client_api::content`), `protocol_roundtrip`
and `schema_hash`; daemon integration tests (`tests/structured_model.rs`,
`tests/orchestrator/ws_structured.rs`) against the stand-in CLI; client Jest tests
(`apps/client/tests/transcript/modelChip.test.tsx` NEW, the New session dialog tests); Playwright
mock e2e on three engines and the stack e2e through the real orchestrator and daemon.

**Target Platform**: Linux daemon and orchestrator; web client on Chromium, Firefox, WebKit.

**Project Type**: web service (orchestrator + daemon, Rust) with a web client (TypeScript).

**Performance Goals**: an accepted change on every client ≤ 1 s (SC-002), through the existing
session-row feed.

**Constraints**: postcard frames are not self-describing, so `SessionCreate.model` needs the
protocol bump and an orchestrator-side version check (R5); Claude Code's refusal text is shown as
given, not translated (R1, R9).

**Scale/Scope**: one chip, one dialog field, five request/reply shapes.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.* Re-checked after Phase 1:
unchanged.

| Principle | Status | How |
|---|---|---|
| **I. Test-First** | PASS | Each layer's behaviour starts as a failing test: contract round trips and `content` mapping in core; `ws_structured.rs` and `structured_model.rs` against the stand-in for the orchestrator and daemon paths; Jest for the option list, validation, visibility and refusal display; Playwright for FR-014; one stack e2e drives the real orchestrator and daemon (only the CLI is the existing fake). |
| **II. Multi-Session** | PASS | The choice is per session record; `set_model` names its session; tests pick on one session and check another is untouched, and two sockets on one session see the same last accepted pick. |
| **III. Worktree Integration** | PASS | No file, VCS or location change; launches keep their location. |
| **IV. Local-First** | PASS | No new storage or service; the model name goes only to the local Claude Code CLI, as today. |
| **V. TS client, Rust core** | PASS | The client talks only to `/api/ws`; new types come from `client_api` through `scripts/api-types.sh`; every label goes through `en.json`/`pl.json`; names are validated by `ModelName` in Rust (orchestrator and daemon) and mirrored, not replaced, in the client. |
| **VI. Linux daemons, web reach** | PASS | Playwright runs FR-014 on Chromium, Firefox and WebKit; the typed-name field uses `TextEncoder`, no browser branch; Part B covers keyboard use per engine. |
| **VII. Documentation** | PASS | `docs/user-guide/web-client.md` *The composer* gains **Model** (chip, list, typed name, refusals) in M3, the typed name in M4 and the dialog's choice in M5; the *Web API* bullet names `set_model` and `create_session.model` in M1. |
| **VIII. Reusable UI** | PASS | The chip is the shared `ChoiceChip` (gains an optional typed `description` per option); the typed name is a new shared `components/TextEntryDialog.tsx` with typed props, used by the composer and the dialog; the dialog's list is the shared `SelectField`. |

No violations; Complexity Tracking is empty.

## Integration points

`origin/main` 196f49f71 has #943 (model switching), #2061 M3c (`set_effort`), #2206 (permission
mode, `create_session.permission_mode`) and #2208 (composer + menu). A concurrent `PROTOCOL_VERSION`
bump is a rebase conflict resolved by taking the higher number + 1 and moving
`MODEL_AT_CREATE_PROTOCOL_VERSION` with it. #2250 is closed as a duplicate when the last milestone
merges (SC-005); #2333 owns `/model` and `/effort`.

## Project Structure

### Documentation (this feature)

```text
specs/1737-web-model-picker/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   └── model-ws.md        # /api/ws additions
└── tasks.md               # tasks unit
```

### Source Code (repository root)

```text
crates/micold-core/src/
├── client_api/messages.rs        # RequestBody::SetModel; CreateSession.model; Session.model,
│                                 #   Session.provider; ReportedModelRow; ServerBody::ModelsReported;
│                                 #   TranscriptOpened.models; EntryKind::{ModelChanged, ModelRefused};
│                                 #   ContentEntry.model; contract round-trip tests
├── client_api/classify.rs        # set_model is a write request
├── client_api/content.rs         # map ModelChanged/ModelRefused; reported_models(events)
├── protocol/messages.rs          # SessionCreate.model
└── protocol/version.rs           # PROTOCOL_VERSION N, MODEL_AT_CREATE_PROTOCOL_VERSION = N
crates/micold-core/tests/
└── protocol_roundtrip.rs, schema_hash.rs

crates/micold-daemon/src/
├── orchestrator/ws.rs            # dispatch SetModel; CreateSession.model
├── orchestrator/directory.rs     # set_model (ModelName::parse, operate_with, model_refused);
│                                 #   create_session model + version check; Session.model/provider;
│                                 #   TranscriptOpened.models
├── orchestrator/transcript.rs    # relay: models_reported push beside TranscriptEntries
├── server.rs                     # SessionCreate unpacks model
├── state.rs                      # create_session_in_mode takes model
└── catalog.rs                    # create_session_in_mode stores model before the first launch
crates/micold-daemon/tests/
├── structured_model.rs           # create with model → first argv --model
└── orchestrator/ws_structured.rs # set_model and create_session.model cases

packages/protocol/
├── schema/client-api.schema.json, src/generated/client-api.ts   # regenerated (mise run api-types)
├── src/types.ts, src/wire.ts     # Session.model/provider, ReportedModel, entry kinds
├── src/api.ts                    # setModel; createSession option model
├── src/model.ts                  # NEW validateModelName, SHORTCUT_MODELS, option list
├── src/index.ts                  # exports model.ts
├── tests/model.test.ts           # NEW; wire, api, mock, mockContract tests extended
├── src/real/RealOrchestratorApi.ts
└── src/mock/index.ts             # setModel, create model, reported list, refuse-me

apps/client/src/
├── components/ChoiceChip.tsx     # optional option description
├── components/TextEntryDialog.tsx  # NEW shared dialog
├── features/transcript/Composer.tsx       # ModelChip, ChipFailure detail
├── features/transcript/TranscriptView.tsx # models + provider/model to the composer;
│                                          #   model_changed / model_refused markers
├── features/transcript/stream.ts           # TranscriptState.models
├── features/session/NewSessionDialog.tsx, NewSessionDetails.tsx  # model choice
├── features/session/SessionContent.tsx    # pass model, provider
└── i18n/en.json, pl.json         # model.* keys
apps/client/tests/transcript/modelChip.test.tsx   # NEW; TranscriptView, commands tests extended
apps/client/tests/components/TextEntryDialog.test.tsx  # NEW; ChoiceChip test extended
apps/client/tests/session/NewSessionDialog.test.tsx
apps/client/e2e/composer.spec.ts, new-session-picker.spec.ts
apps/client/e2e/stack/structured.spec.ts, stack/fake-cli/claude   # set_model answers
docs/user-guide/web-client.md
```

**Structure Decision**: the existing split. Contracts and mapping in `micold-core::client_api`; the
orchestrator in `micold-daemon/src/orchestrator`; the daemon create path in `state.rs`; the client
in `packages/protocol` (API) and `apps/client` (UI).

## Requirement Coverage

Test layers: **core** = `micold-core` unit/round-trip tests; **daemon** = `micold-daemon` integration
tests against the stand-in CLI; **client** = Jest; **e2e** = Playwright mock on three engines;
**stack** = Playwright through the real orchestrator and daemon; **§B** = [quickstart.md](quickstart.md)
Part B.

| FR | Design | Test layer |
|---|---|---|
| FR-001 | R2 `Session.model`; R6 always-visible chip | core (row); client (label Default / name / display name); e2e; §B 1 |
| FR-002 | R3 list; R6 options | core (`reported_models`); daemon (open carries `models`, relaunch pushes); client (options table) |
| FR-003 | R1 `set_model` → `SetSessionModel` (#943 ask/defer) | daemon (idle ok + same process; busy ok, applied at turn end); e2e; stack |
| FR-004 | #943 `Catalog::set_model`, unchanged | daemon (not running → stored, next launch argv) |
| FR-005 | R2 row; R4 `model_changed` | daemon (second socket ≤ 1 s, entry); client (marker); e2e (second context) |
| FR-006 | R1 `model_refused`; R4 `model_refused` entry; R9 detail | daemon (idle refused, busy refused + row back); client (detail text); e2e |
| FR-007 | R8 `validateModelName`; R1 `invalid_model` | client (table); daemon (refused, nothing sent) |
| FR-008 | R9 `useChipRequest`, `enabled` | client (disabled while busy and not enabled; transport failure shown) |
| FR-009 | R2 `provider`; chip only for `structured` + `claude_code` | client (terminal, other CLI: no chip); daemon (terminal → `model_refused`) |
| FR-010 | #943 pick counters; R2 row | daemon (two sockets, two picks, both end on the last accepted) |
| FR-011 | R10 mock | e2e runs on the mock |
| FR-012 | R5 `SessionCreate.model`, `create_session.model`; dialog `SelectField` + `TextEntryDialog` | core (round trip); daemon (stored before launch, first argv, refusals); client (offered only for `claude_code`, sent); e2e; §B 5 |
| FR-013 | no change: the command list keeps leaving out app commands | client (NEW assertion in `apps/client/tests/transcript/commands.test.ts`: the list has no `/model` and no `/effort`) |
| FR-014 | R10 | e2e on Chromium, Firefox, WebKit |
| SC-001 | R6 | §B 2–3 (two picks; three with a typed name) |
| SC-002 | FR-005 | daemon (≤ 1 s); e2e |
| SC-003 | FR-006 | daemon, client, e2e |
| SC-004 | FR-014 | CI's three-engine e2e |
| SC-005 | all | close unit closes #1737 and #2250 |

## Delivery

Five milestones, each merging to `main` on its own and leaving the app working. The composer was
one milestone in the first cut; the tasks unit split off the typed name (M4) because the composer
would have had about 20 tasks (milestone rule: split along an acceptance scenario).

| M | Delivers | Depends on |
|---|---|---|
| M1 | Client API: `set_model`, `Session.model`/`provider`, `models` on open + `models_reported`, the two entry kinds; orchestrator handlers and relay; regenerated TS types and `api.ts`/`wire.ts`/mock `setModel`; guide *Web API* bullet. No UI | — |
| M2 | Model at create: `SessionCreate.model`, wire `N`, daemon stores before launch, `create_session.model` with its refusals; mock `createSession` model | M1 |
| M3 | Composer chip: `ModelChip` with the listed models, `ChoiceChip` description, `ChipFailure` detail, transcript markers, i18n, Jest, mock e2e (FR-014 composer cases), stack fake CLI `set_model` + stack e2e; guide *Model* | M1 |
| M4 | Typed name: `validateModelName`, shared `TextEntryDialog`, **Other model…** in the chip, Jest, e2e; guide | M3 |
| M5 | New session dialog: model `SelectField` + typed name, i18n, Jest, e2e (dialog case); guide | M2, M4 |

## Complexity Tracking

None.
