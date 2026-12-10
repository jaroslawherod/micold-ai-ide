# Quickstart: validating the web composer model picker (#1737)

Wire shapes: [contracts/model-ws.md](contracts/model-ws.md). Types: [data-model.md](data-model.md).

## Part A — automated

| Check | Command | Expect |
|---|---|---|
| Client API shapes | `scripts/build-lock.sh cargo test -p micold-core --lib -- client_api` | the contract's examples round-trip; `content::entries` maps `ModelChanged`/`ModelRefused` to `model_changed`/`model_refused` with and without `raw`; `content::reported_models` returns the last list, none when never reported |
| Daemon wire | `scripts/build-lock.sh cargo test -p micold-core --test protocol_roundtrip --test schema_hash` | `SessionCreate.model` round-trips; `MODEL_AT_CREATE_PROTOCOL_VERSION == PROTOCOL_VERSION` |
| Model at create | `scripts/build-lock.sh cargo test -p micold-daemon --test structured_model` (the #943 suite, extended) | a create with `opus` stores it before the spawn: the first argv has `--model opus` and the first prompt follows it (FR-012) |
| Orchestrator over the stand-in | `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator ws_structured` | `set_model` idle accepted → `ok`, row `model` on a second socket ≤ 1 s, `model_changed` entry; invalid name → `invalid_model`, nothing sent; idle refused → `model_refused` with the CLI text, row unchanged; busy refused → `ok`, then `model_refused` entry and row back; terminal → `model_refused`; Default clears `model`; `create_session.model` (stored; `not_structured` for terminal/other CLI; `daemon_outdated` below `MODEL_AT_CREATE_PROTOCOL_VERSION`); transcript open carries `models`, a relaunch pushes `models_reported` |
| Client units | `pnpm --filter @micold/client test -- modelChip newSession model` | `validateModelName` table (blank, space, tab, `-x`, 128 vs 129 bytes with multibyte); option list (reported, `default` merged, fallback trio, current added, descriptions); chip hidden for terminal and non-Claude rows; disabled while busy and when `enabled` is false; refusal shows the CLI text; dialog offers model only for `claude_code` and sends `model` |
| Mock e2e, three engines | `mise run client-e2e` (`e2e/composer.spec.ts`, `e2e/new-session-picker.spec.ts`) | FR-014: chip names the model; a pick updates it; `refuse-me` shows the reason and keeps the chip; a second context sees the change; a dialog pick is the new session's model — Chromium, Firefox, WebKit |
| Real path | `mise run client-e2e-stack` (`e2e/stack/structured.spec.ts`) | the fake CLI accepts `set_model`: chip and marker update through orchestrator and daemon |
| Everything else | `mise run gate` | green |

## Part B — visual pass (each of Chromium, Firefox, WebKit; light and dark)

1. Open a structured Claude Code session: the composer's chip row shows **Model: Default** first,
   without opening the + menu (FR-001). A terminal session and a Copilot structured session show no
   model chip (FR-009).
2. Open the chip: Default (marked), the listed models with display names and descriptions, **Other
   model…**. Keyboard: arrows move, Enter picks, Escape closes (Edge Case *Browsers*).
3. Pick **Other model…**, type `my model`: the dialog says a name has no spaces and Confirm stays
   disabled; type `refuse-me` (stack) or an unknown name (real CLI): the chip keeps the previous
   model and the reason shows below it (Story 2).
4. Phone width (390 px): the model, mode and effort chips wrap inside the composer, nothing
   overflows (Edge Case *Narrow layout*).
5. New session dialog with **claude_code**: a **Model** dropdown under **Permission mode**,
   **Default** preselected; with **Terminal**, no model dropdown (FR-012).
6. Guide: `docs/user-guide/web-client.md` describes the model chip, the typed name, refusals and
   the dialog's model choice (Principle VII).
