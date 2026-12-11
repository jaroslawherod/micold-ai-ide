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
- **Phase**: tasks
- **Next step**: wait for design PR merge, then milestone M1

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2374 | Design | open | … |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T015, T008a | full | backend: files judged, stored, delivered to the agent; composer unchanged | #… | pending |
| M2 | T016–T021, T019a, T019b | full | queued files survive restart; history and ContentEntry carry file name and size | #… | pending |
| M3 | T022–T030, T023a | full | composer attaches any file, chips, refusals, user guide | #… | pending |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | clarify | FR-005 where attachments are stored | per-session folder under the daemon data directory (`<data_local_dir>/attachments/<session uuid>/`) | agent-resolved | specs/041-terminal-scrollback-persistence/contracts/saved-history-file.md#1-location; crates/micold-core/src/sandbox/mod.rs StateMount |
| D3 | clarify | FR-006 limits | one frame, about 9 MiB per message, at most 10 files; chunked upload is a follow-up issue | user | supervised answer 2026-12-11 |
| D2 | clarify | FR-010 unpack archives | no, left to the session | agent-resolved | spec.md Assumptions (out of scope); issue #2371 |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec | 1 | spec.md | (see commit) | 0e98a6e2d3617cbf77fd36a9eb9cc2dcedb86225:11ac7dc2ab6c82e43c357f0e7600fb42b8652d97 | CHANGES: 3 MAJOR (frame cap vs limits, sandbox, SC-005), all fixed; MINORs fixed; fixes checked against the findings, no round 2 (wording and clarify options only) |
| Spec | 1 | spec.md | 06a51e5c9c57a85b97664fb9334490f308d0bf6d | 13a9d6b844cfec365c643678c30beccd200b338e:11ac7dc2ab6c82e43c357f0e7600fb42b8652d97 | CHANGES fixed |
| Plan | 1 | plan.md, research.md, data-model.md, contracts/wire.md, quickstart.md | (see commit) | d6594270bacb846601c6b61d5301b33a3d78c8d5:433dba264b7b1cdf889d21fca744d3cba0bc3276 | CHANGES: 4 MAJOR (saved events format, saved queue format, capability gate, take/resend), all fixed |
| Plan | 2 | fix diff | (see commit) | 6e6beea03219c072c36356c459d6471601af32fc:433dba264b7b1cdf889d21fca744d3cba0bc3276 | CLEAN; 2 MINOR fixed, prose only |
| Plan | 2 | fix diff | af0a15924b65034931924b66fdf8746a91e61028 | 6e6beea03219c072c36356c459d6471601af32fc:433dba264b7b1cdf889d21fca744d3cba0bc3276 | CLEAN |
| Tasks | 1 | tasks.md, milestones | (see commit) | c0df461b9e81e1c276382a7c6b9d279445257ed6:47ae7e785c7c3c6b2aecb599942fc55acc9a7c62 | CHANGES: 1 BLOCKER (ContentEntry carries no files), 2 MAJOR (client API has no queue or take; wrong capability paths), 3 MINOR; all fixed, plus speckit-analyze findings (e2e task, api-types in M1, limits merged into M3, queue refusal in M1); fixes checked against the findings, no round 2 |
| Tasks | 1 | tasks.md | 456167854e67e93bd8bd64c606903ffbeb7f3b35 | c0df461b9e81e1c276382a7c6b9d279445257ed6:47ae7e785c7c3c6b2aecb599942fc55acc9a7c62 | CLEAN |
| Tasks | 2 | 2374 | 44b08da4f86985fd877fe49542258b33f2ab5a67 | fdad03654c5c2ad99c56193a517f6d6efe78aaad:44b08da4f86985fd877fe49542258b33f2ab5a67 | CLEAN |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None. <or, when a unit handed over: what is done, the next step, open findings with their review
snapshots. The next unit sets it back to None.>

## Open escalation

None.

## Follow-ups not done

<Defects found outside this flow's work, scope deliberately cut, etc. Copied into the handoff.>
