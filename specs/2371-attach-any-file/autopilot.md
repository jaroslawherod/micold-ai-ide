# Autopilot ledger — #2371 attach-any-file

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Spec 2371 (issue #2371 "Web client composer: allow attaching files other than images", scope verbatim in the GitHub issue); labels: enhancement, in-progress, flow:feature
- **Kind**: feature
- **Supervised**: yes
- **Effort**: default
- **Issue**: #2371
- **Worktree branch**: feat/2371_web-client-composer-allow-attaching-files-other
- **Started**: 2026-12-11
- **Phase**: spec
- **Next step**: clarify unit continues after the user answers FR-006 (limits); then plan

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #… | Design | open / merged | … |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T018 | full | … | #… | pending / in-progress / in-review / ci / merged |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | clarify | FR-005 where attachments are stored | per-session folder under the daemon data directory (`<data_local_dir>/attachments/<session uuid>/`) | agent-resolved | specs/041-terminal-scrollback-persistence/contracts/saved-history-file.md#1-location; crates/micold-core/src/sandbox/mod.rs StateMount |
| D2 | clarify | FR-010 unpack archives | no, left to the session | agent-resolved | spec.md Assumptions (out of scope); issue #2371 |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec | 1 | spec.md | (see commit) | 0e98a6e2d3617cbf77fd36a9eb9cc2dcedb86225:11ac7dc2ab6c82e43c357f0e7600fb42b8652d97 | CHANGES: 3 MAJOR (frame cap vs limits, sandbox, SC-005), all fixed; MINORs fixed; fixes checked against the findings, no round 2 (wording and clarify options only) |
| Spec | 1 | spec.md | 06a51e5c9c57a85b97664fb9334490f308d0bf6d | 13a9d6b844cfec365c643678c30beccd200b338e:11ac7dc2ab6c82e43c357f0e7600fb42b8652d97 | CHANGES fixed |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None. <or, when a unit handed over: what is done, the next step, open findings with their review
snapshots. The next unit sets it back to None.>

## Open escalation

- **Category**: 1 Product or scope decision the repo does not settle
- **Question**: What are the size and count limits for non-picture files (FR-006)?
- **Options**:
  1. One frame (Recommended) — about 9 MiB of files per message, at most 10 files, no new upload path; reuses the 16 MiB control frame like pictures.
  2. Chunked upload — larger files, for example 25 MiB per file and 50 MiB per message, via a new transfer path (protocol, daemon and client work).
- **Recommended**: One frame — cheapest, consistent with pictures; a larger limit can follow as its own issue. Risk: a DevTools `.json.gz` trace over 9 MiB is refused with a message naming the limit.
- **Evidence**: crates/micold-core/src/structured/attachment.rs (MAX_MESSAGE_IMAGE_BYTES 9 MiB under MAX_FRAME_LENGTH 16 MiB); crates/micold-core/src/protocol/envelope.rs (no request chunking, only response chunking); issue #2371 names "a clear size limit" but no number.
- **Banner**: sent 2026-12-11

## Follow-ups not done

<Defects found outside this flow's work, scope deliberately cut, etc. Copied into the handoff.>
