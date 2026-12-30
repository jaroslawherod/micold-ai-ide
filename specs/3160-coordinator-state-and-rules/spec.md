# Feature Specification: the coordinator's state area in the client, and implementation rules

**Created**: 2026-12-29 · **Issue**: #3160

**Input**: the user views and edits the coordinator's memory, decisions and general state in the client, and
defines the rules for how tasks are implemented.

## Decisions (owner, 2026-12-29)

- Implementation rules are per project.
- The runtime gives them to workers directly (role prompt) and to the coordinator.
- `ledger.md` is read-only.
- A viewer reads; only the owner and operators edit. Agents have no tool for either.

## User stories

1. **Read** (P1): the user opens a coordinator and reads `memory.md`, `decisions.md`, `notes/`, `ledger.md`
   and `coordinator.toml`, on a phone and a wide window.
2. **Edit** (P1): the user edits `memory.md`, `decisions.md` or a note; the coordinator is told.
3. **Rules** (P1): the user writes a project's implementation rules; workers and coordinator get them.

## Requirements

- **FR-001** The client lists the files of the area of one coordinator, from the daemon that holds it.
- **FR-002** Only `memory.md`, `decisions.md` and files under `notes/` are editable. Hidden files, symlinks and
  paths that leave the area are neither listed nor served.
- **FR-003** A file over 256 KiB, or that is not UTF-8 text, is listed and neither shown nor edited.
- **FR-004** A write names the version it was made from. When the file is not that version, nothing is written
  and the current text comes back; the client keeps the user's draft and offers to reload or overwrite.
- **FR-005** Before comparing, the daemon commits what the coordinator changed; the user's write is its own
  commit, `User edits <path>`, so history keeps both sides.
- **FR-006** After a user's write the coordinator gets a `state_changed` event naming the file.
- **FR-007** With no daemon holding the area online, reads and writes are refused and the view says why. A daemon
  that cannot serve files is refused `daemon_too_old`.
- **FR-008** A project has one text of implementation rules, at most 16 KiB, kept by the orchestrator. A save
  names the version it was made from, as FR-004.
- **FR-009** A worker session of a task of the project starts with the rules in its instructions, also when the
  project's own prompt or flow replaces the template. The rules allow nothing the runtime forbids.
- **FR-010** When rules change, the coordinators that select the project and the running workers of its tasks get
  a `rules_changed` event with the new text; a coordinator's briefing carries the rules of its projects.
- **FR-011** Rules are separate from the worker setting `instructions`: no agent proposes or changes them.

## Out of scope

Editing the ledger; deleting or renaming files; browsing history; editing a backup while the daemon is offline.

## Known limit

The coordinator writes its files without the daemon's lock. An append that lands between the daemon's compare
and its rename (milliseconds) is replaced by the user's text.

## Success criteria

- SC-001 No save by the user replaces a version the user did not see (FR-004).
- SC-002 A saved rule is in the next worker session's instructions.
