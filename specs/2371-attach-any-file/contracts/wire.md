# Contract: wire and agent line (#2371)

All additions are optional on read (`serde(default)`) and omitted when empty, so a frame without files is byte-identical to today's.

## Browser to orchestrator (`client_api/messages.rs`)

`SendPrompt { daemon, session, text, images, files }`: `files: Vec<PromptFile>` (`#[serde(default, skip_serializing_if = "Vec::is_empty")]`), `PromptFile { name, data }`. Refusal: `attachment_refused` with the `AttachmentRefusal` sentence, as for pictures. The JSON schema and `packages/protocol/src/generated/client-api.ts` are regenerated; `RealOrchestratorApi.sendPrompt(ref, text, images, files)`.

## Orchestrator to daemon (`protocol/messages.rs`)

`SessionUserMessage { req, session, text, images, files: Vec<FileAttachment>, stored_files: Vec<StoredFile> }`. `stored_files` are files already on disk for this session (from a take, below); the daemon accepts one only when `AttachmentStore::contains(session, path)` and the file exists, else refuses naming it. Answers: `OperationError` with the refusal sentence (judge or store failed), else as today. `QueuedSummary.files: Vec<AttachedFileMeta>`. `QueueEdit.keep_files: Vec<u32>` keeps queued files by index like `keep` (a `Vec<u32>`) does pictures.

`OperationResult::Taken { text, images, files: Vec<StoredFile> }`: a take returns the queued message's files as references (name, size, path) because the composer holds no bytes for them. The composer shows them as chips marked stored (removable), and a later send carries them in `stored_files`; nothing is re-uploaded and none is lost silently (FR-007, FR-009).

### Version and capability gate

Control frames are JSON, so an older daemon would drop an unknown `files` field and deliver the prompt without the files and without a refusal. Therefore: a new capability `attach-files/1`: constant `CAP_ATTACH_FILES` beside `CAP_PERMISSION_AUTO` in `work_order.rs`, added to `CAPABILITIES` in `orchestrator_link/mod.rs`. The orchestrator's `send_prompt` (`directory.rs`) checks the daemon's announced capabilities (not the numeric `FIRST_PROMPT_PROTOCOL_VERSION` compare) and sends `files` only to a daemon that announces it and otherwise answers `attachment_refused` with `<name> was not attached: this daemon is too old to receive files.` `protocol/version.rs` gets the `PROTOCOL_VERSION` bump (109 to 110) with its bump-log note ( `MIN_COMPATIBLE_PROTOCOL_VERSION` unchanged because pictures-only traffic stays compatible).

## Refusal sentences (English; the client translates by id)

- `<name> was not attached: it is <size> and a message's attachments may be at most 9 MiB in all.`
- `<name> was not attached: a message carries at most 10 files.`
- `<name> was not attached: a message's attachments may be at most 9 MiB in all.` (total with pictures)
- `<name> was not attached: it could not be saved (<why>).`

The old `it is not a PNG, JPEG, GIF or WebP picture` is never produced for a file (US2.3); it stays only for the daemon's picture check of a frame whose `images` entry is not a picture.

## Agent line (`encode_user_message(text, images, files)`)

With no files the line is today's, byte for byte. With files, after the text block and before image blocks, one more text block:

```text
Attached files (read them from disk):
- <name> (<n> bytes): <absolute path>
```

## Client chips

Sent message: `StructuredEvent::UserSent.files` renders one chip per file (name, size) beside the picture chips; history replays them from the saved form. `SavedEvent::UserSent` is left as it is (postcard, `EVENTS_FORMAT_VERSION = 1`, damaged never migrated): a new variant `SavedEvent::UserSentV2 { text, attachments, files }` is appended after the existing ones, only the new form is written, and the old one is still read (files empty). A core test decodes a version-1 `.events` fixture holding `UserSent`.
