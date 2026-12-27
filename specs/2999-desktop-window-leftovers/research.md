# Research: Remove what desktop windows left in the daemon

Facts were checked in the tree at main 7017fed, message senders with a throwaway parser over the three product crates.

## D1. Removed settings and an existing file

**Decision**: serde ignores the keys on read; a list of 21 names is dropped from the old document at the first save.
**Rationale**: `StoredSettings` ignores unknown fields, so no value or type can break the start. But `merged_with_existing` keeps
unknown top-level keys, so without the list a removed setting would stay for ever and return on a rollback.
**Rejected**: a migration step at start (a write nobody needs, and one more way to fail); leaving the keys (contradicts "not
stored"); dropping all unknown keys (loses what a newer version wrote, a rule of `003`).

## D2. Stateless daemons

**Decision**: nothing special. The old-file test uses a daemon without the migration's record files.
**Rationale**: `fleet/stateless.rs` deletes `settings.json` when an orchestrated daemon has finished its data move and the catalog
runs in memory. Such a daemon only ever sees the constants and what the orchestrator sends.

## D3. Fixed values and older daemons

**Decision**: constants in the daemon. `default_ai_cli`, `plan_usage_enabled` and `plan_usage_warn_percent` stay in the reported
`DaemonSettings`; `ConfirmOperation::SendInput` stays on the wire.
**Rationale**: the web client preselects the reported agent, and the orchestrator hides or colours plan usage by the reported
values; an older daemon may report others. An older daemon on "Confirm each send" asks with `SendInput`; an orchestrator that could
not decode it would drop the question and the agent would wait until it expires.
**Rejected**: constants in the orchestrator too (wrong for older daemons); new orchestrator settings (spec, *Clarifications*).

## D4. Compatibility of removing messages

**Decision**: remove variants outright, protocol 133, minimum 97.
**Rationale**: control frames are JSON tagged by variant name. The orchestrator is never older than a daemon it links. It sends an
older daemon only messages that stay. Notices an older daemon sends and this version does not know are skipped by
`Conversation::recv`. Absent `Option` fields of `SettingsSet` read as `None` on the older side: none has a custom deserialiser.
**Rejected**: keeping dead variants as "deprecated" (the check would need them on the list).

## D5. How the check finds senders

**Decision**: a Rust test that parses the sources with `syn` and counts expressions that build a variant.
**Rationale**: a text search cannot tell `ClientMsg::X { .. }` that builds from one that matches; the issue's own count missed
`Goodbye` for that reason. The parser separates `Expr` from `Pat` by type. Messages built inside `tokio::select!` need the macro's
arms parsed; the probe did this and left no unparsed macro that names a message.
**Rejected**: `grep` in a shell script (above); a proc macro or a registry of senders (every sender would change); the compiler's
`dead_code` lint (public enums of a library do not warn, and a match arm is not a use).

## D6. What the check found beyond the spec's first draft

- `ClientMsg::Goodbye` has no sender. The orchestrator handles it from a direct client. It goes on the allow list (spec, FR-009).
- `SessionTitleChanged`, `SessionBell`, `SessionExited` have no sender: removed (FR-010).
- `PeerHidden` has no sender: it was added for the queued milestone M2 of #1727. Removed (FR-010); that milestone adds it back with
  its sender. No daemon version sends it, so no exception applies.
- `OperationResult` variants are answers. The check covers them as a third enum, so an answer cannot outlive its request.

## D7. Notices that stay

**Decision**: `SettingsChanged`, `ReviewChanged`, `PlanUsageChanged`, `ConfigChanged`, `ClipboardStore`, `OperationProgress`,
`DeferredActionFailed` and `StructuredInput` stay although the orchestrator ignores them.
**Rationale**: each still has a sender after FR-005 and FR-008, so FR-010 does not reach them, and the spec puts sent but unused
messages out of scope. `StructuredInput` and `PermissionInputText` are what #3001's screens need.
`AttentionGranted`, `RevealSession`, `SessionErrorNotice` and `RunGroupsChanged` go: their only senders go.

## D8. Grid frames

**Decision**: remove `Frame::Grid` from the codec, keep the header value reserved, keep `GridFrame` and the framer.
**Rationale**: the only senders are the removed view streams. The agent tools read text through the framer, not over the wire.
**Rejected**: keeping the frame (a wire format nothing sends); reusing the header value later (an old peer could misread it).

## D9. One milestone

**Decision**: one milestone, one pull request with design, code and close work.
**Rationale**: the owner asked for as few as possible. The parts are not independent either: the sender check is only green when
all messages are gone, and settings and `SettingsSet` change together under one protocol number. Commits follow the task groups,
each compiling and green, and no task is larger than a day (constitution, *Task-size gate*), so the review can go commit by commit.
**Rejected**: settings first, messages second (two protocol numbers and two CI runs, correct but not needed).
