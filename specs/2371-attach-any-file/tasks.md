---

description: "Task list for attach any file in the web client composer (#2371)"
---

# Tasks: Attach any file in the web client composer

**Input**: `specs/2371-attach-any-file/` (spec.md, plan.md, research.md, data-model.md, contracts/wire.md, quickstart.md)

**Tests**: mandatory (Constitution I). Each test task comes before the code it covers and must fail first.

**Documentation**: `docs/user-guide/web-client.md` is updated in the milestone that ships the behaviour (Constitution VII).

## Format: `[ID] [P?] [Story] Description`

## Phase 1: Setup and Foundational (shared types, limits, store)

- [ ] T001 [US1] Test first: `safe_name` (separators, `..`, control characters, length bound, extension kept, empty name) and `admit_files` (per-message 9 MiB with pictures, 10 files, refusal sentences name file and limit, never the "not a picture" sentence for a file) in `crates/micold-core/src/structured/attachment.rs` (tests module)
- [ ] T002 [US1] Add `FileAttachment` (Debug shows name and size only), `MAX_FILES_PER_MESSAGE`, new `AttachmentRefusal` variants, `safe_name`, `admit_files` in `crates/micold-core/src/structured/attachment.rs`
- [ ] T003 [P] [US1] Test first: `AttachmentStore` write/remove/sweep/`contains`, 0600 files and 0700 folders, same-name files in one message, cleanup on failure, path outside the session folder rejected, in `crates/micold-core/src/structured/file_store.rs` (tests module)
- [ ] T004 [US1] Implement `AttachmentStore` and `StoredFile` in `crates/micold-core/src/structured/file_store.rs`; register the module in `crates/micold-core/src/structured/mod.rs`
- [ ] T005 [P] [US1] Test first: `encode_user_message` with files adds the "Attached files (read them from disk)" block after the text block; a picture-only or text-only message is byte-identical to today (SC-003); in `crates/micold-core/src/structured/user_message.rs` (tests module)
- [ ] T006 [US1] `Message` gains `files: Vec<StoredFile>` and `Message::is_empty` counts files in `crates/micold-core/src/structured/input.rs`; `encode_user_message(text, images, files)` in `crates/micold-core/src/structured/user_message.rs`; fix every caller

## Phase 2: User Story 1, backend: a prompt with files reaches the agent (P1) MVP

**Goal**: a `SendPrompt` carrying files is judged, stored under the session's attachment folder and delivered with the path in the user message; pictures unchanged.

**Independent Test**: daemon integration test in `structured_input.rs`: a file reaches the CLI line with its path and the bytes on disk match.

- [ ] T007 [P] [US1] Test first: old frames without `files` still decode, new frames round-trip, `SendPrompt.files` and `SessionUserMessage.files`/`stored_files` in `crates/micold-core/tests/structured_wire.rs`
- [ ] T008 [US1] Add `PromptFile` and `SendPrompt.files` in `crates/micold-core/src/client_api/messages.rs`; `prompt_files()` (decode and judge) in `crates/micold-core/src/client_api/attach.rs` with a unit test beside it; `SessionUserMessage.files`/`stored_files` in `crates/micold-core/src/protocol/messages.rs`; `PROTOCOL_VERSION` bump 109 to 110 with its bump-log note in `crates/micold-core/src/protocol/version.rs`
- [ ] T008a [US1] Regenerate API types: `mise run api-types`, commit `packages/protocol/src/generated/client-api.ts` and the JSON schema; `mise run api-types -- --check` passes (the gate checks it from M1 on)
- [ ] T009 [P] [US1] Test first: orchestrator sends files only to a daemon that announces `attach-files/1`, else answers `attachment_refused` with "this daemon is too old to receive files" in `crates/micold-daemon/src/orchestrator/directory.rs` (tests module)
- [ ] T010 [US1] Add `CAP_ATTACH_FILES` beside `CAP_PERMISSION_AUTO` in `crates/micold-core/src/work_order.rs`, announce it in `crates/micold-daemon/src/orchestrator_link/mod.rs`; gate and pass files in `crates/micold-daemon/src/orchestrator/ws.rs` and `crates/micold-daemon/src/orchestrator/directory.rs`
- [ ] T011 [P] [US1] Test first, daemon integration in `crates/micold-daemon/tests/structured_input.rs`: file (and a picture with it) reaches the CLI line with its path and matching bytes; refusal leaves nothing on disk and nothing queued; store failure refuses the whole message; empty file attached; two sessions do not see each other's folder (SC-005); a message with files that would queue behind an open turn is refused (lifted in M2)
- [ ] T012 [US1] `SessionUserMessage` in `crates/micold-daemon/src/server.rs`: judge, store off the connection loop (`spawn_blocking`), check `stored_files` with `AttachmentStore::contains`, then submit; a message with files that would be queued behind an open turn is refused until M2 persists queued files (T017); wire the store root in `crates/micold-daemon/src/state.rs`; never log file content (FR-013)
- [ ] T013 [US1] Test first: deleting a session removes `attachments/<session>`, and the start-up sweep removes an orphan folder, in `crates/micold-daemon/tests/structured_input.rs`
- [ ] T014 [US1] `delete_session` and the start-up sweep call `AttachmentStore::remove` and `sweep` in `crates/micold-daemon/src/state.rs`
- [ ] T015 [P] [US1] Sandbox real-runtime test: a file sent to a sandboxed daemon is readable at its path inside the container, in a new `crates/micold-daemon/tests/sandbox_real_attachments.rs` (test function names start with `sandbox_real_`; run by `mise run test-sandbox`)

## Phase 3: User Story 1, persistence: queue, history, take (P1)

**Goal**: files survive a restart, show as chips in history, and a taken message keeps them.

**Independent Test**: `structured_input_saved.rs`: a queued message with a file survives a restart and is delivered once.

- [ ] T016 [P] [US1] Test first in `crates/micold-core/src/structured/saved_queue.rs` (tests module): a v1 queue file decodes, a v2 file round-trips, an entry whose path is outside the session folder is damaged
- [ ] T017 [US1] Queue format v2 with `Vec<StoredFile>`, header-peek decode of v1, existence and `contains` check on load (and lift the M1 refusal of a queued message with files in `crates/micold-daemon/src/server.rs`) in `crates/micold-core/src/structured/saved_queue.rs`
- [ ] T018 [P] [US1] Test first: a version-1 `.events` fixture holding `UserSent` decodes with no files; `UserSentV2` round-trips, in `crates/micold-core/src/structured/saved.rs` (tests module)
- [ ] T019 [US1] `StructuredEvent::UserSent.files` and `QueuedSummary.files` (`AttachedFileMeta`, never path or bytes) in `crates/micold-core/src/structured/event.rs`, `crates/micold-core/src/structured/input.rs` and `crates/micold-core/src/protocol/messages.rs`; appended `SavedEvent::UserSentV2` in `crates/micold-core/src/structured/saved.rs`
- [ ] T019a [P] [US1] Test first in `crates/micold-core/src/client_api/content.rs` (tests module): a `UserSent` with files yields a `ContentEntry` carrying `files` (name, size, no path); an entry without files serializes as today
- [ ] T019b [US1] Add `files: Vec<AttachedFileMeta>` (`serde(default, skip_serializing_if = "Vec::is_empty")`) to `ContentEntry` in `crates/micold-core/src/client_api/messages.rs`, fill it in `crates/micold-core/src/client_api/content.rs`, then `mise run api-types` and commit the regenerated `packages/protocol/src/generated/client-api.ts` and schema
- [ ] T020 [P] [US1] Test first in `crates/micold-daemon/tests/structured_input_saved.rs`: the queued-with-files refusal of M1 is gone; a queued message with a file survives a restart and is delivered once; take then resend keeps the file (`stored_files`); queue edit `keep_files` keeps queued files by index
- [ ] T021 [US1] `OperationResult::Taken.files` and `QueueEdit.keep_files` in `crates/micold-core/src/protocol/messages.rs`; daemon handling in `crates/micold-daemon/src/server.rs`

## Phase 4: User Story 1, client: attach, drop, chips (P1)

**Goal**: any file attaches from the paperclip or by drop and shows as a chip, before and after sending.

**Independent Test**: `pnpm --filter @micold/client test -- transcript/attachments`; quickstart B1, B2, B4, B5.

- [ ] T022 [US1] Confirm `mise run api-types -- --check` is clean (types were regenerated in M1 and M2)
- [ ] T023 [P] [US1] Test first in `apps/client/tests/transcript/attachments.test.tsx`: any file attaches (`.log`, `.json.gz`, `.pdf`), a PNG named `.txt` is a picture, a text file named `photo.png` is a file, drop equals pick, chip with name and size, chip removal, chips on a sent message from `ContentEntry.files` (also after history replay); existing picture tests untouched
- [ ] T023a [P] [US1] Test first, Playwright stack e2e `apps/client/e2e/stack/attach-file.spec.ts` (pattern: `stack/idle.spec.ts`): attach a `.log` and a `.json.gz` with the paperclip, send, the agent line names both paths and the bytes on disk match; a file over the limit is refused with the limit named and nothing is sent
- [ ] T024 [US1] `RealOrchestratorApi.sendPrompt(ref, text, images, files)` in `packages/protocol/src/`; drop `accept` in `apps/client/src/platform/files.ts`; `classify` by bytes and the file kind in `apps/client/src/features/transcript/attachments.ts`; `attach` accepts any file in `apps/client/src/features/transcript/Composer.tsx`
- [ ] T025 [US1] Sent-message file chips from `ContentEntry.files` in the transcript entry rendering (`apps/client/src/features/transcript/TranscriptView.tsx`, next to the picture chips), strings in `apps/client/src/i18n/en.json` and `apps/client/src/i18n/pl.json`
- [ ] T026 [US1] User guide: attach any file, where the session reads it, archives are not unpacked, in `docs/user-guide/web-client.md`

## Phase 5: User Story 2, refusal names the limit in the composer (P1), same milestone as Phase 4 so a file over the frame never reaches the wire

**Goal**: the composer refuses before sending and says which limit was passed.

**Independent Test**: Jest: a file one byte over 9 MiB is refused with "9 MiB", the 11th file with "10 files", the files within the limits stay attached; quickstart B3.

- [ ] T027 [P] [US2] Test first in `apps/client/tests/transcript/attachments.test.tsx`: per-message total (with pictures) and file count refusal ids and texts, a file at the limit accepted, unreadable file refused with its name, the old "not a PNG, JPEG, GIF or WebP picture" sentence never shown for a file, daemon `attachment_refused` shown
- [ ] T028 [US2] Client mirror of `MAX_MESSAGE_ATTACH_BYTES` and `MAX_FILES_PER_MESSAGE`, refusal ids in `apps/client/src/features/transcript/attachments.ts` and `apps/client/src/features/transcript/Composer.tsx`, strings in `apps/client/src/i18n/en.json` and `apps/client/src/i18n/pl.json`
- [ ] T029 [US2] User guide: the limits (9 MiB per message in all, 10 files) and the refusal sentences in `docs/user-guide/web-client.md`

## Phase 6: User Story 3, pictures unchanged (P2), same milestone as Phase 4

**Goal**: guard that pictures behave exactly as before (SC-003). The code is shared with the phases above; this phase adds the proof.

- [ ] T030 [US3] Verify the existing picture tests in `crates/micold-core/src/structured/attachment.rs`, `crates/micold-daemon/tests/structured_input.rs` and `apps/client/tests/transcript/attachments.test.tsx` pass: no existing test function in them is modified or deleted (compare test names against `origin/main`); record the result in the PR body

## Phase 7: Polish

- [ ] T031 (close unit, not a milestone: changes no code) Run quickstart §A and §B; record the results in `specs/2371-attach-any-file/quickstart.md`

## Dependencies and order

- Phase 1 before everything; T001 < T002, T003 < T004, T005 < T006.
- Phase 2 needs Phase 1; Phase 3 needs Phase 2; Phase 4 needs Phase 2 (wire) and Phase 3 (chips read `files`); Phase 5 needs Phase 4.
- Test tasks precede the code tasks they cover.

## Implementation Strategy

MVP is the backend path (M1): after it, a prompt with files sent through the client API reaches the agent. The composer stays picture-only until M3, so no half-wired UI reaches `main`.

## Milestones

Each milestone merges to `main` on its own, through one PR (speckit-autopilot).

### M1 — Files reach the agent 🎯 MVP

- **Tasks**: T001–T015
- **Deliverable**: a `SendPrompt` or `SessionUserMessage` with files is judged, stored owner-only under the session's attachment folder and delivered to the agent with a line naming each file's path; a refused file stores nothing; deleting the session removes the folder. The composer is unchanged and still picture-only.
- **Satisfies**: US1 acceptance scenarios 2 and 4 (backend); FR-002, FR-003, FR-004, FR-005, FR-006, FR-007, FR-008, FR-010, FR-012, FR-013
- **Verify**: `mise run test-core`; `scripts/build-lock.sh cargo test -p micold-daemon --test structured_input`; `mise run test-sandbox` (T015)
- **Depends on**: —
- **Tier**: full

### M2 — Files survive restart and show in history

- **Tasks**: T016–T021 including T019a, T019b
- **Deliverable**: a queued message with a file survives a daemon restart and is delivered once; the transcript history and the client API content entries carry file name and size; take then resend keeps the file; old queue and event files still load.
- **Satisfies**: FR-009, FR-011 (backend); edge case "queued, then restart"
- **Verify**: `scripts/build-lock.sh cargo test -p micold-daemon --test structured_input_saved`; `mise run test-core`
- **Depends on**: M1
- **Tier**: full

### M3 — Attach any file in the composer, with clear refusals

- **Tasks**: T022–T030
- **Deliverable**: in the web client the paperclip and drop accept any file; chips show before and after sending; the session reads the files; an oversized file or an 11th file is refused before sending with a sentence naming the file and the limit; the user guide describes attaching and the limits.
- **Satisfies**: US1 acceptance scenarios 1 to 4; US2 acceptance scenarios 1 to 3; US3 acceptance scenarios 1 and 2; FR-001, FR-002, FR-006, FR-007, FR-011; SC-001, SC-002, SC-003, SC-004
- **Verify**: `pnpm --filter @micold/client test -- transcript/attachments`; `mise run client-e2e-stack` (attach-file spec); `mise run api-types -- --check`; quickstart §B steps 1 to 5
- **Depends on**: M1, M2
- **Tier**: full
