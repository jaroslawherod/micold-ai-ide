# Data model: attach any file (#2371)

## FileAttachment (wire, in flight)

`name: String` (no directory, as sent), `bytes: Vec<u8>` (base64 in JSON control frames, like `ImageAttachment`). `Debug` shows name and size only (FR-013). Lives only from the frame to the store write.

## PromptFile (client API)

`name: String`, `data: String` (standard base64): the browser-side twin of `PromptImage`. Decoded and judged by `prompt_files` in `client_api/attach.rs`.

## StoredFile (held by a message, queued, saved)

| Field | Type | Rule |
|---|---|---|
| `name` | String | the safe name actually used on disk (FR-008) |
| `size` | u64 | bytes written |
| `path` | PathBuf | absolute; must be inside `attachments/<this session>/` (checked on load and before delivery) |

Replaces nothing: `Message { text, images, files }`. A message is empty only when text, images and files are all empty (`Message::is_empty`).

## AttachedFileMeta (what windows and history show)

`name`, `size`. Carried by `QueuedSummary.files`, `StructuredEvent::UserSent.files` and the appended `SavedEvent::UserSentV2` (the old `UserSent` variant is untouched, see contracts/wire.md), never the path or bytes, so another window shows a chip and nothing more (FR-011, SC-005).

## Saved queue

`saved_queue.rs` bumps `QUEUE_FORMAT_VERSION` to 2: entries become `(text, images, Vec<StoredFile>)`; `decode_queue` peeks the header version, then decodes v1 with a legacy entry type (no files) or v2 with the new one (a v2 file read by an older daemon is damaged as `OtherVersion`, accepted), so queues saved before the upgrade survive (FR-009). On load every `StoredFile` is checked with `AttachmentStore::contains(session, path)` and for existence; a failing entry is damaged as a malformed one is today. Tests: decode a v1 file, round-trip a v2 file, reject a path outside the session folder.

## Limits (constants in `structured/attachment.rs`)

| Name | Value | Refusal names |
|---|---|---|
| `MAX_MESSAGE_ATTACH_BYTES` | 9 MiB, pictures and files together | message total, and covers the per-file case |
| `MAX_FILES_PER_MESSAGE` | 10 | file count |

New `AttachmentRefusal` variants: `FileTooLarge { name, size }`, `TooManyFiles { name }`, `FilesTooLarge { name }`, `FileUnstored { name, why }`. Each `Display` starts `<name> was not attached: ` and names the limit in MiB or count.

## AttachmentStore (core, `structured/file_store.rs`)

`root` = data dir; `write(session, files) -> Result<Vec<StoredFile>, AttachmentRefusal>` (token dir, safe names, 0600, cleanup on failure); `remove(session)`; `sweep(live_sessions)`; `contains(session, path)`. Folder layout: `attachments/<session>/<token>/<safe name>`.

## State transitions

received -> judged (limits, by bytes: picture or file) -> files stored -> message submitted or queued (references) -> delivered once (text block with paths) -> remains until the session is deleted or swept.
