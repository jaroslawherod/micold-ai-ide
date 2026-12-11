# Research: attach any file (#2371)

## R1. Where files live (FR-005, clarified D1)

**Decision**: `<data_local_dir>/attachments/<session uuid>/<message token>/<safe name>`, folders 0700, files 0600. The root is the directory already given to the state by `set_pasted_data_dir`.

**Rationale**: the sandbox mounts the data directory at its own path (`sandbox::StateMount`, research R2 of feature 487), so no new mount; it is outside every worktree, so git never sees it; the folder is keyed by session uuid like `PastedLayout::in_data_dir`, so delete and sweep follow the same pattern. Isolation is Micold-level, as the spec says.

**Rejected**: inside the worktree (`.micold-pasted` style): git could commit it and the Default location has no worktree; `/tmp`: not mounted in a sandbox, cleared on reboot while queued messages survive; a new sandbox mount: more surface for no gain.

## R2. How the agent receives a file (FR-003)

**Decision**: an extra text block in the same stream-json user message: a line `Attached files (read them from disk):` followed by one `- <name> (<size> bytes): <absolute path>` per file. The user's own text block stays first and unchanged.

**Rationale**: the CLI input contract has no file block; pictures use image blocks, everything else is text the agent acts on. A text block keeps the picture-only line byte-identical (SC-003).

**Rejected**: appending the paths to the user's text (changes what history shows as the user's words, and the edit-in-queue text); the CLI's `@path` syntax (CLI-specific, not in the stream-json contract).

## R3. Names and collisions (FR-008)

**Decision**: each message gets a token directory (`uuid` v4 simple form); the file keeps its safe name inside it. Same-name files in one message get `name`, `name (2)` before the extension. `safe_name`: take the last component after `/` and `\`, replace control characters and `:*?"<>|` with `_`, trim leading dots and spaces, cap at 120 bytes on a char boundary keeping the extension, fall back to `file` when empty.

**Rationale**: readable names for the agent, no overwrite across messages by construction, no counter to persist or scan.

**Rejected**: `<n>-<name>` prefixes (needs a per-session counter, name no longer the user's); hashing the name (unreadable).

## R4. Inline text (FR-004 is MAY)

**Decision**: never inline; path only.

**Rationale**: one code path, exact bytes, and the agent reads text files as well as binary ones. Inlining would need a UTF-8 decision, a second size rule and a second history form.

**Rejected**: inline small text files (more code, a second path to test, same outcome for the user).

## R5. Limits (FR-006, clarified D3)

**Decision**: `MAX_MESSAGE_ATTACH_BYTES = 9 MiB` for pictures and files together (equal to today's `MAX_MESSAGE_IMAGE_BYTES`), `MAX_FILES_PER_MESSAGE = 10`; the per-file limit equals the message total. Picture limits (3.75 MB each, 20, 9 MiB together) stay as they are. Sentences name the passed limit: file size, file count or message total.

**Rationale**: 9 MiB as base64 is 12 MiB of the 16 MiB frame, leaving the text and the JSON envelope; no new upload path.

**Rejected**: chunked upload (out of scope, follow-up issue); raising the frame cap (every client and the orchestrator share it).

## R6. When the bytes are written, and queued messages (FR-009)

**Decision**: the daemon writes the files on receipt of `SessionUserMessage`, before submit or queue, then holds only `StoredFile` references. Failure to write any file removes what was written and refuses the whole message with a sentence naming the file (nothing queued, nothing half-attached). The saved queue persists references.

**Rationale**: the queue and its disk file never hold 9 MiB base64 bodies; a restart finds the files where they were; delivery is once because the queue entry, not the file, is the delivery unit.

**Rejected**: keep bytes in the queue like pictures (saved queue grows by the base64 size, rewritten on every change); write at delivery time (a failure after the queue acknowledged the message cannot be refused to the user).

Files of a queue entry that is edited away or removed stay until the session is deleted: they are small, private, and deleting them early would need reference counting across edits. Recorded as accepted.

## R7. Removal (FR-012)

**Decision**: `delete_session` removes `attachments/<session>/` next to `remove_pasted_images`; the start-up sweep removes folders of sessions the catalog no longer shows (same guard as `sweep_pasted_images`: only when the catalog loaded).

**Rejected**: deleting a file when its queue entry is edited away or removed (needs reference counting across edit, take and resend); a time-based expiry (a session may be read later; surprising loss).

## R8. Protocol evolution

**Decision**: new fields are `#[serde(default)]` in the JSON control frames, gated by a new capability `attach-files/1` so an older daemon is never sent files it would silently drop; `PROTOCOL_VERSION` is bumped in `protocol/version.rs` (current 109) with a bump-log note. The persisted postcard forms are versioned separately: the saved queue goes to format 2 and still reads 1; the saved events get an appended `UserSentV2` variant, `UserSent` untouched. The generated client API schema and TS types are regenerated (`mise run api-types`).

**Rejected**: only bumping `MIN_COMPATIBLE_PROTOCOL_VERSION` (cuts off every older daemon for a pictures-only feature); a new `SessionUserMessageV2` message (duplicates the handler for one list); changing `UserSent` in place (breaks every saved `.events` file).

## R9. Browser

**Decision**: `pickFiles` sets no `accept`; classification is by bytes after reading, as today. A file that cannot be read (removed after picking) yields a refusal naming it instead of dropping silently (spec edge case); `read` in `files.ts` reports per-file failures.

**Rejected**: an `accept` list of common types plus a catch-all (Safari honors the list and hides other files); sniffing by extension (spec: bytes decide).

## R10. Take and resend of a queued message with files

**Decision**: `Taken` returns `StoredFile` references; the composer shows them as stored chips; a send carries them as `stored_files`, which the daemon verifies lie inside the session's folder.

**Rejected**: returning bytes (9 MiB back over the frame for nothing); dropping files on take (silent loss, FR-009).
