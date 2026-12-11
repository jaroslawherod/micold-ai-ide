# Feature Specification: Attach any file in the web client composer

**Feature Branch**: `feat/2371_web-client-composer-allow-attaching-files-other`

**Created**: 2026-12-11

**Status**: Draft

**Input**: User description: "Web client composer: allow attaching files other than images (#2371). The composer only accepts PNG, JPEG, GIF and WebP pictures; any other file is refused with '<file> was not attached: it is not a PNG, JPEG, GIF or WebP picture.' Logs, traces, archives, CSV, PDF and text files are common things to give a session. Text-like files go to the session as text or as a file it can read; binary files as a file the session can read from disk. A clear size limit with a refusal message that names it. Pictures keep working as now."

## Clarifications

### Session 2026-12-11

- Q: Where is a non-picture attachment stored and who can read it (FR-005)? → A: Per-session folder `<data_local_dir>/attachments/<session uuid>/` in the daemon's data directory; sandbox mounts it already, outside worktrees, removed with the session. _(agent-resolved: specs/041-terminal-scrollback-persistence/contracts/saved-history-file.md#1-location; crates/micold-core/src/sandbox/mod.rs StateMount)_
- Q: Are archives unpacked (FR-010)? → A: No, the session unpacks them. _(agent-resolved: specs/2371-attach-any-file/spec.md#assumptions, out of scope; issue #2371 expected behaviour)_
- Q: What are the limits for non-picture files (FR-006)? → A: One frame: about 9 MiB per message, at most 10 non-picture files (pictures keep their own cap), no new upload path; the refusal names the limit. _(decided by user)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Hand a session a log, trace or document (Priority: P1)

A user working in a session wants the agent to look at a file that is not a picture: a Chrome DevTools trace (`Trace-….json.gz`), a `.log`, a `.pdf`, a CSV, a `.zip`. They attach it from the composer's attach control and send the prompt. The agent can read the file.

**Why this priority**: This is the whole feature. Today the user has to find another way to hand such files over (see #2370).

**Independent Test**: In the web client, attach a `.json.gz` trace, a `.log` and a `.pdf` to one prompt, send it, and ask the session to report each file's size or first bytes. The session reads all three.

**Acceptance Scenarios**:

1. **Given** a session and a composer, **When** the user picks a `.log` file with the attach control and sends, **Then** the file appears as an attachment chip before sending, and the session can read the file's content.
2. **Given** a binary file (`.json.gz`, `.pdf`, `.zip`), **When** the user attaches and sends it, **Then** the session can read the file's exact bytes from a location it can access, and the prompt tells the session where.
3. **Given** a file dropped on the composer instead of picked, **When** it is sent, **Then** it behaves exactly as a picked file.
4. **Given** a message with a picture and a non-picture file, **When** it is sent, **Then** the picture reaches the session as a picture as today and the file as a readable file.

---

### User Story 2 - A refused file says why (Priority: P1)

A user attaches a file that is too large (or otherwise cannot be attached). The composer refuses it at once with a sentence that names the file and the limit that was passed, so the user knows what to change.

**Why this priority**: The issue asks for a clear limit and a clear refusal; without it users cannot tell why a file was dropped.

**Independent Test**: Attach a file one byte over the limit and a file at the limit: the first is refused with a message naming the limit, the second is accepted.

**Acceptance Scenarios**:

1. **Given** a file larger than the per-file limit, **When** the user attaches it, **Then** it is not attached and the composer shows "<file> was not attached: …" naming the limit in human units (for example "at most 9 MiB").
2. **Given** several files whose total passes the per-message limit, **When** the user attaches them, **Then** the file that would pass the limit is refused with a message naming the per-message limit, and the files within it stay attached.
3. **Given** the refusal for a non-picture file, **Then** the old sentence "it is not a PNG, JPEG, GIF or WebP picture" is never shown for a file that is not a picture.

---

### User Story 3 - Pictures and existing composer behaviour stay as they are (Priority: P2)

Users who attach pictures see no change: same chips, same limits, same refusals for oversize pictures, same queueing and restart behaviour.

**Why this priority**: Regression guard; the pictures path is in daily use.

**Independent Test**: The existing picture attachment tests pass unchanged.

**Acceptance Scenarios**:

1. **Given** a PNG, **When** attached and sent, **Then** it reaches the session as a picture exactly as before.
2. **Given** a file named `photo.png` whose bytes are not a picture, **When** attached, **Then** it is treated by its bytes, never its name: it is attached as a plain file, not refused as a bad picture.

---

### Edge Cases

- Empty (zero-byte) file: attached as a 0-byte file and readable by the session.
- The daemon cannot store a file after send (disk full, folder not writable): the message is not delivered half-attached, and the user sees which file failed and why.
- A session in a sandboxed daemon (which mounts only the projects, at their host paths): the attachment is still readable by the agent there.
- A real picture over the picture limit stays refused as a picture, with today's message (kept on purpose: pictures are sent inline to the model, and a file's bytes decide whether it is a picture).
- Two attached files with the same name: both reach the session, readable, and neither overwrites the other.
- A file name with path separators, `..`, control characters, or a very long name: the session still receives the file under a safe name; it can never be written outside the session's attachment folder.
- Several files at once, mixed with pictures: each is judged on its own; one refusal does not drop the others.
- A message queued while a turn is open, then the daemon restarts before delivery: the files are still delivered, as pictures are today.
- Two sessions on the same worktree or project: one session's attachments are not visible to, listed in, or overwritten by the other (Principle II).
- A file that cannot be read in the browser (permission, removed after picking): refused with the file's name and a reason.
- Chromium, Firefox and Safari: the attach control accepts any file type and the drop works the same on all three (Principle VI); Safari does not drop its file-type filter.
- Removing an attachment chip before sending leaves nothing behind for the session. A file already stored (a taken message, or a queue entry edited away) stays in the session folder until the session is deleted.
- Attachments of a session that is deleted are deleted with it.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The attach control (picker and drop) MUST accept files of any type, not only PNG, JPEG, GIF and WebP pictures.
- **FR-002**: A file whose bytes are a PNG, JPEG, GIF or WebP picture MUST keep reaching the session as a picture, with today's picture limits and refusals unchanged. A file is a picture by its bytes, never its name.
- **FR-003**: Every other file MUST reach the session as a file the session can read from disk, byte for byte, at a location the session can access, and the prompt MUST tell the session the file's name and location.
- **FR-004**: (satisfied by the path form only, plan R4) Small text-like files (logs, CSV, JSON, plain text) MAY also be handed over inline as text; whichever form is used, the session MUST be able to read the full content.
- **FR-005**: The location of a non-picture attachment MUST be private to the session it was sent in: another session MUST NOT be able to see, list or overwrite it through Micold (this is Micold-level isolation, not OS-level: sessions of one daemon run as the same user), and it MUST NOT be inside a place that git would commit by accident. It MUST be readable by the session's agent also when the daemon is sandboxed. The folder is `<data_local_dir>/attachments/<session uuid>/`, owned by that one session, in the daemon's per-user data directory (the same place as the saved terminal history); a sandboxed daemon already mounts that directory at its own path, and it is outside every worktree, so git never sees it. Its files are created owner-only.
- **FR-006**: The system MUST enforce a per-file size limit and a per-message total limit for non-picture files. Today a prompt, pictures included, travels as base64 in one control frame capped at 16 MiB, which is why pictures are capped at 9 MiB per message in all. The limits are one control frame: about 9 MiB of non-picture files per message in all (counted with any pictures, as today) and at most 10 non-picture files (pictures keep their own cap), with no new upload path. Pictures keep their current limits.
- **FR-007**: A refused file MUST produce a message that names the file and the specific limit passed (file size, file count or message total) in human units, before anything is sent. The composer MUST NOT send a message that omits a refused file without showing the refusal.
- **FR-008**: A file's name MUST be made safe before it is used on disk (no path separators, no `..`, no control characters, bounded length) while keeping its extension; two files with the same name in one message or one session MUST NOT overwrite each other.
- **FR-009**: Attachments MUST survive what messages survive today: a queued message keeps its files across a daemon restart, and a file is delivered once.
- **FR-010**: Archives (`.zip`, `.gz`, `.tar`) MUST be handed over as they are; the system MUST NOT unpack them. Unpacking is left to the session, which can run `gunzip` or `unzip`; the prompt only names the file (archives are out of scope for unpacking, see Assumptions).
- **FR-011**: The transcript MUST show each attached file as a chip (name, size) on the sent message, like pictures, and the session's later view of history MUST keep showing them.
- **FR-012**: The attachment's storage MUST be removed when its session is deleted.
- **FR-013**: Attached file content MUST NOT be written to logs; logs may name the file and its size.

### Key Entities

- **Attachment**: a file the user adds to a prompt: a name, a size, the kind (picture or file) and the bytes.
- **Attachment folder**: the place where a session keeps the non-picture files it was sent; owned by one session.
- **Attachment limits**: per-file size, per-message total and per-message count, each with the sentence that names it.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A `.json.gz` trace, a `.log` and a `.pdf` attached together in the web client are all readable by the session, byte for byte, in 100% of runs on Chromium, Firefox and Safari.
- **SC-002**: A file over the limit is refused before sending in 100% of cases, and the message names the file and the limit.
- **SC-003**: Every picture attachment test that passes today still passes without edits.
- **SC-004**: A user can attach and send a non-picture file in no more steps than a picture today (pick or drop, send).
- **SC-005**: No Micold surface (transcript, history, API, another session's attachment folder) shows, lists or overwrites another session's attachments in any test that tries; OS-level isolation is not promised.

## Assumptions

- Applies to the web client and every client of the same prompt path; the daemon and protocol are changed as needed. Spec 2296 (structured paperclip) FR-005 only requires the composer's existing behaviour, including pictures, drop and refusals, to stay unchanged in its new layout; its FR-012 forbade protocol or daemon changes for that feature only and does not constrain this one.
- The session runs on the same machine as its daemon, so a file on disk is readable by the agent; a sandboxed daemon sees only the mounted projects (see FR-005).
- Text-like files need no special decoding by the user; the session reads them from disk or inline.
- Out of scope: a chunked upload for larger files (a separate follow-up issue), previewing non-picture files in the transcript, virus scanning, unpacking archives, attaching folders, and an attachment library across sessions.
- The user guide documents the new attach behaviour and the limits (Principle VII).
