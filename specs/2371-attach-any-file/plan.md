# Implementation Plan: Attach any file in the web client composer

**Branch**: `feat/2371_web-client-composer-allow-attaching-files-other` | **Date**: 2026-12-11 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/2371-attach-any-file/spec.md` (issue #2371)

## Summary

A file that is not a picture travels with the prompt as a new `files` list, next to `images`, over the three hops the pictures already take: browser to orchestrator (`SendPrompt`), orchestrator to daemon (`SessionUserMessage`), daemon to the agent CLI. The daemon writes each file under `<data_local_dir>/attachments/<session uuid>/<message token>/<safe name>` (owner-only), keeps only a reference (name, size, path) in the queued message, and tells the agent the path in an extra text block of the user message. Pictures keep their path unchanged. Limits are one control frame: 9 MiB of attachments per message (pictures and files together, as today) and 10 files. The client drops its `accept` filter, classifies by bytes, and shows chips and refusals for files. The session's attachment folder is removed with the session. See [research.md](research.md) for the decisions and rejected alternatives.

## Technical Context

**Language/Version**: Rust 2021 (workspace `rust-toolchain.toml`), TypeScript (React Native Web client)

**Primary Dependencies**: existing only: `serde`, `base64`, `uuid`, `schemars` (generated client API types), `tokio`; no new crate

**Storage**: files under the daemon's per-user data directory (`paths::data_local_dir`, set on the state by `set_pasted_data_dir`), next to `pasted/` and `terminal-history/`; the saved queue (`structured/saved_queue.rs`) stores file references, not bytes

**Testing**: `cargo test` (core unit and wire tests, daemon integration tests in `crates/micold-daemon/tests/structured_input*.rs`), client Jest tests in `apps/client/tests/transcript/`, sandbox real-runtime test (`mise run test-sandbox`), quickstart visual pass on Chromium, Firefox, Safari

**Target Platform**: Linux daemons (also sandboxed), web client on Chromium, Firefox, Safari

**Project Type**: Rust core and daemon plus a TypeScript client (web application)

**Performance Goals**: a 9 MiB message is written to disk and queued in well under a second on local disk; the write runs off the connection loop (`spawn_blocking`)

**Constraints**: one 16 MiB control frame (`MAX_FRAME_LENGTH`) per prompt, base64 included; never log file content (FR-013); owner-only files (0600 files, 0700 folders)

**Scale/Scope**: at most 10 files and 9 MiB per message

## Constitution Check

| # | Principle | Status | Note |
|---|---|---|---|
| I | Test-First | PASS | Every unit below lists its test layer in the Test strategy; tasks put each failing test before its code. |
| II | Multi-Session | PASS | State is keyed by session uuid (`attachments/<session>/`); a session's references only name its own folder, and the daemon checks a saved reference stays inside it (data-model, `StoredFile`). |
| III | Worktree Integration | PASS | The folder is outside every worktree (git never sees it); the session still maps to its worktree or Default location; no manual git step. |
| IV | Local-First Storage | PASS | Plain files on the local disk; no service, nothing leaves the device beyond the agent CLI the user already runs. |
| V | TS client, Rust core | PASS | The client talks only through the generated API types (`mise run api-types`); core and daemon changes are Rust; the kind of an attachment is an enum, not a flag. |
| VI | Linux daemons, web reach | PASS | The picker has no `accept` (Safari ignores no filter); drop and pick share one path; CI browser matrix covers the client change. |
| VII | Documentation | PASS | `docs/user-guide/web-client.md` rewritten for the attach behaviour and limits in the same change. |
| VIII | Reusable UI | PASS | No new component: the existing composer chips and the shared refusal text are extended; no feature-local one-off. |

No violations; Complexity Tracking is empty.

Re-check after design: unchanged. The protocol grows `serde(default)` fields behind a capability gate and `PROTOCOL_VERSION` is bumped in `protocol/version.rs` (see contracts/wire.md).

## Project Structure

### Documentation (this feature)

```text
specs/2371-attach-any-file/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   └── wire.md
└── tasks.md             # /speckit-tasks, not created here
```

### Source Code (repository root)

```text
crates/micold-core/src/
├── structured/
│   ├── attachment.rs         # extend: FileAttachment, limits, admit_files, safe_name (new items; pictures untouched)
│   ├── file_store.rs         # NEW: AttachmentStore (write, remove, sweep, reference check)
│   ├── input.rs              # Message gains `files: Vec<StoredFile>`; QueuedSummary gains files
│   ├── user_message.rs       # encode_user_message adds the "attached files" text block
│   ├── saved_queue.rs        # format v2 persists StoredFile references, still reads v1
│   ├── event.rs, saved.rs    # UserSent gains `files`; saved form is a new appended variant UserSentV2
├── protocol/messages.rs      # SessionUserMessage.files and .stored_files, QueueEdit.keep_files, QueuedSummary.files, Taken.files (StoredFile)
├── protocol/version.rs       # PROTOCOL_VERSION bump, capability attach-files/1
└── client_api/
    ├── messages.rs           # SendPrompt.files: Vec<PromptFile>, PromptFile
    └── attach.rs             # prompt_files(): decode and judge PromptFile
crates/micold-daemon/src/
├── orchestrator/ws.rs, directory.rs   # pass files through send_prompt, gated on the daemon's capability
├── server.rs                 # SessionUserMessage: judge, store, then submit
└── state.rs                  # delete_session and start-up sweep also remove attachments
packages/protocol/            # generated types and RealOrchestratorApi.sendPrompt(files)
apps/client/src/
├── platform/files.ts         # no `accept`
├── features/transcript/attachments.ts, Composer.tsx   # kind, limits, chips
└── i18n/en.json, pl.json     # new refusal and label strings
docs/user-guide/web-client.md
```

**Structure Decision**: extend the existing picture path in place (core `structured`, `client_api`, daemon `server.rs`, client `transcript`); one new file, `file_store.rs`, for the disk part, because nothing in core writes per-session files by session (the pasted images layout is the closest; its `PastedLayout` is reused for the folder name rule, not its worktree variant).

## Requirement map

| FR | Where |
|---|---|
| FR-001 | `files.ts` drops `accept`; `Composer.tsx` `attach` accepts any file |
| FR-002 | `ImageMedia::sniff` decides (unchanged); `attachments.ts` `classify` by bytes, picture limits unchanged |
| FR-003, FR-004 | `AttachmentStore::write`; `encode_user_message` text block with name and path; no inline text (research R4) |
| FR-005 | store layout and modes (data-model `StoredFile`, research R1); sandbox mount already covers it (R1) |
| FR-006, FR-007 | `MAX_MESSAGE_ATTACH_BYTES`, `MAX_FILES_PER_MESSAGE`, `AttachmentRefusal` variants, client mirror; sentences in contracts/wire.md |
| FR-008 | `safe_name`, per-message token directory (research R3) |
| FR-009 | `StoredFile` references in `saved_queue.rs`; files outlive the process |
| FR-010 | no unpack code; the text block only names the file |
| FR-011 | `UserSent.files`, `QueuedSummary.files`; transcript chip reads them |
| FR-012 | `delete_session` and start-up sweep call `AttachmentStore::remove` and `sweep` |
| FR-013 | `Debug` for `FileAttachment` and `PromptFile` shows name and size only |

## Test strategy

- **Core unit** (`mise run test-core`): `safe_name` (separators, `..`, control characters, length, extension kept, empty), `admit_files` limits (size, count, message total with pictures), refusal sentences name file and limit, `AttachmentStore` write/remove/sweep/permissions/same-name/inside-folder check, `encode_user_message` with files (and picture-only line byte-identical, SC-003), saved queue (v1 file decodes, v2 round trip, outside-folder path rejected), saved events (version-1 `.events` fixture with `UserSent` decodes), `prompt_files`.
- **Core wire** (`tests/structured_wire.rs`): old frames without `files` still decode; new frames round trip; generated schema check (`mise run api-types -- --check`).
- **Daemon integration** (`tests/structured_input*.rs`): file reaches the CLI line with its path and the bytes on disk match; refusal leaves nothing on disk and nothing queued; store failure refuses the whole message; queued message with files survives a restart and is delivered once; two sessions do not see each other's folder; delete removes the folder; sweep removes an orphan; take then resend a message with a file keeps it (`stored_files`); an older daemon without the capability gets a refusal, not a silent drop.
- **Client Jest** (`apps/client/tests/transcript/attachments.test.tsx` and the composer test): any file attaches, a PNG named `.txt` is a picture, `photo.png` of text is a file, limits and refusal ids, drop equals pick, chip and remove; existing picture tests pass unedited (SC-003).
- **Sandbox** (`mise run test-sandbox`): a file sent to a sandboxed daemon is readable at its path inside the container.
- **Quickstart visual pass** ([quickstart.md](quickstart.md) §B) on Chromium, Firefox, Safari, geometry gates unchanged (no layout change beyond chips already present).
