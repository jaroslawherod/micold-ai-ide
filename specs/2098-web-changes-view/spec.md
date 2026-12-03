# Feature Specification: Web client: check a repository's git changes

**Feature Branch**: `claude/project-thread-az58fd`

**Created**: 2026-12-03

**Status**: Shipped 2026-12-03 in PRs #2103, #2109, #2110, #2116, #2119 — TDD remediation pending (`tdd/verification.md` FAIL: F1 needs back-filled reds, T045; F2 T038 declined; T046–T051 open)

**Input**: Issue #2098. "The web client can add a repository by URL (#2081), list branches, create worktrees and show PR/CI/issue badges (#2061 M4), but it cannot show what changed in a repository: no changed-file list, no diff. The desktop Changes view (#482) ran git on the user's machine; `micold-core::review` still holds the git and diff parsing, but no daemon or WS endpoint uses it. Goal: from the web client, check a worktree's (or the project root's) git changes."

## Background

The removed desktop app showed, per worktree and for the project root ("Default"), the files changed against the entry's base branch and a diff per file (spec 482). The web client replaces the desktop app (spec 2061) but has no such view. The git and diff parsing survives in `micold-core::review`; nothing serves it to the web. Git runs on the daemon that owns the checkout; the web client reaches it through the orchestrator's client API (specs 1732, 2061 M4c1: read requests relayed to the owning daemon). This feature delivers the changed-file list and per-file diff that #2061 M5 names as "diff/changes review" (decided by jaro, 2026-12-03: a new issue rather than inside M5); M5's comments and marks build on this view and its two requests. Reading a repository's changes needs no credential beyond access to the checkout.

## Clarifications

### Session 2026-12-03

- Q: Should the web view offer the desktop's committed / uncommitted toggles, or always show both? → A: Always show both, no toggles; one list of changes since the base, a file changed in both appearing once. _(agent-resolved: specs/2098-web-changes-view/spec.md#Requirements FR-003)_

## User Scenarios & Testing *(mandatory)*

### User Story 1 - See which files a worktree changed (Priority: P1, milestones M1-M2)

A signed-in user opens a worktree (or the project root) in the web client and opens its Changes view. A header shows the branch, the base branch it is compared with, how many commits it is ahead of and behind that base, and the existing PR/CI badge. Below it is the list of changed files: each with its status (added, modified, deleted, renamed), added and removed line counts, and untracked files marked as such.

**Why this priority**: The file list answers "what did this agent change" without a terminal; every other part of the feature hangs off it.

**Independent Test**: Against a real daemon, in a worktree with one committed edit, one uncommitted edit and one untracked file, open the Changes view and see three rows with the right statuses and counts, and a header showing the branch, base and ahead/behind.

**Acceptance Scenarios**:

1. **Given** a worktree with committed, uncommitted and untracked changes, **When** the user opens its Changes view, **Then** one row per changed path is listed, sorted by path, each with status, added and removed line counts, and untracked files marked untracked.
2. **Given** the header, **When** the view loads, **Then** it shows the branch, the base branch, the ahead and behind counts against the base, and the PR/CI badge exactly as the project view shows it for that branch, including "PR status off" and the refusal state when the status read fails.
3. **Given** the project root ("Default"), **When** the user opens its Changes view, **Then** it lists the uncommitted and untracked changes against `HEAD` and the header says so, with no base or ahead/behind.
4. **Given** a worktree with no changes, **When** the view opens, **Then** it says there are no changes rather than showing an empty list.

---

### User Story 2 - Read one file's diff (Priority: P1, milestones M1-M2)

The user selects a file in the list and reads its unified diff: hunks with line numbers for both sides, added and removed lines marked.

**Why this priority**: A file list without the diff does not let the user judge the change.

**Independent Test**: Select a modified text file and see its hunks with the changed lines marked; select a binary file and see it marked as binary with no content.

**Acceptance Scenarios**:

1. **Given** a modified text file, **When** the user selects it, **Then** its diff appears as unified hunks, each with a header, context lines, and added and removed lines marked, with old and new line numbers.
2. **Given** an untracked text file, **When** selected, **Then** its whole content is shown as added lines.
3. **Given** a binary or non-UTF-8 file, **When** selected, **Then** it is marked as such and no content is shown.
4. **Given** a file whose diff is over the size limits (spec 482 R8), **When** selected, **Then** the diff is not rendered until the user asks for it.
5. **Given** a renamed file, **When** selected, **Then** its diff is shown against the old path and the row shows both paths.

---

### User Story 3 - Refresh, and understand failures (Priority: P2, milestone M2)

The user presses Refresh to re-read the list and the open diff after the agent has worked. When the daemon is offline, the location is gone or git fails, the view says why instead of showing stale or empty data.

**Why this priority**: Changes move while an agent works; failures are the normal state of a remote daemon.

**Independent Test**: Edit a file in the worktree, press Refresh, see the new counts; stop the daemon and see an offline message.

**Acceptance Scenarios**:

1. **Given** an open Changes view, **When** the user presses Refresh, **Then** the list, header and the open diff are re-read and show the current state; a selected file that no longer changed is deselected with a note.
2. **Given** the owning daemon is offline, **When** the view is opened or refreshed, **Then** it shows an offline message and keeps the last list marked as stale.
3. **Given** a location that does not exist or is not a git repository, **When** the view is opened, **Then** it shows a specific message for that case.
4. **Given** a user without access to the project, **When** they request its changes, **Then** the request is refused like the other project reads.

### Edge Cases

- Empty: no changes; a repository with no commits; a worktree whose branch equals its base (zero ahead, zero behind).
- Failure: daemon offline; location removed or not a git repository; git missing or failing; base branch not found (the view says the base is unknown and compares against `HEAD`).
- Concurrency (Principle II): two browser tabs or sessions reading the same location while an agent writes; the header and the list of one answer come from the same read, a diff requested after the file changed shows the file's current state, and two tabs or locations read independently without affecting each other.
- Large: more files than the cap in FR-004a, a diff over the size limits, a very long line.
- Paths: renames, paths with spaces or non-ASCII characters, symlinks, submodules.
- Browser differences (Principle VI): the view works in current Chromium, Firefox and Safari, with keyboard selection of files and a layout that works at narrow width.
- Not in scope on the wire: a read never modifies the repository (no `git add`, no index refresh that writes).

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The client API MUST accept a read request for the changes of one location (a worktree or the project root) and answer the changed files with, per file, path (and the old path for a rename), status, added and removed line counts, whether it is untracked, and whether its diff is large or binary.
- **FR-002**: The same answer MUST carry the location's branch, its base branch, and its ahead and behind commit counts against the base; for the project root the base and counts are absent. When the base branch cannot be found the answer says the base is unknown and the list is against `HEAD`; a repository with no commits lists its files as untracked or added with no base.
- **FR-003**: A worktree's base MUST be chosen as the desktop chose it (spec 482 FR-003: merge-base with the default branch, via the existing review base logic); the committed and uncommitted changes since that point are both listed, a file changed in both appearing once.
- **FR-004**: The client API MUST accept a read request for one file's diff in a location and answer unified hunks (header, old and new line numbers, kind of each line), or a marker that the file is binary, non-UTF-8 or too large.
- **FR-004a**: The change list MUST carry at most 1000 files; when more changed, the answer carries the total count and the number omitted, and the view shows the total and omitted counts (SC-001 covers up to 500).
- **FR-005**: A too-large diff MUST be sent only when the request explicitly asks for it.
- **FR-006**: Both requests MUST need the same access as the other project reads, be relayed to the daemon that owns the location, and be refused with a typed reason when the daemon is offline, the location is unknown, it is not a git repository, or git fails. They MUST NOT modify the repository.
- **FR-007**: The web client MUST offer a Changes view for each worktree and for the project root, showing the header (branch, base, ahead/behind, the existing PR/CI badge, shown as the project view shows it, including PR status off and the refusal state), the file list, and the selected file's unified diff.
- **FR-008**: The view MUST have a Refresh action that re-reads the list, header and open diff, and MUST show loading, empty, offline and error states.
- **FR-009**: All text in the view MUST be available in English and Polish and the view MUST be keyboard operable.
- **FR-010**: Review comments, reviewed marks, sending comments to the agent and pull request diffs MUST NOT be part of this feature (they stay in #2061 M5).

### Key Entities

- **Change list**: for one location, its branch, base, ahead/behind and the changed files.
- **Changed file**: path (and old path for a rename), status, line counts, untracked, large/binary flags.
- **File diff**: unified hunks of one file, each hunk a header and typed numbered lines, or a binary/too-large marker.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A user opens a worktree's Changes view and sees the correct file list and header within 3 s for a repository of up to 500 changed files on a connected daemon.
- **SC-002**: Selecting a text file shows its diff within 2 s for a diff under the size limits.
- **SC-003**: For a fixture repository with committed, uncommitted, untracked, renamed, deleted and binary files, the list matches `git status` and `git diff --numstat` against the base in every row.
- **SC-004**: Every string of the view exists in English and Polish; no view string is hard-coded.
- **SC-005**: Reading changes leaves the repository byte-for-byte unchanged (tested on a fixture).

## Assumptions

- Git runs on the daemon owning the checkout; the web never runs git or receives repository contents beyond the requested diff.
- Refresh is manual in this feature; live updates on file change are not included.
- The size limits are those of spec 482 (R8).
- The PR/CI badge reuses `review_status` (#2061 M4c1); no new GitHub call is added.

## Out of Scope

Review comments, reviewed marks, sending comments to the agent, and the pull request diff (all remain in #2061 M5); side-by-side diff layout; syntax colouring; live auto-refresh; staging, committing or reverting from the web.
