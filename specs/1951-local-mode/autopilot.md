# Autopilot ledger — #1951 local-mode

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: `/speckit-autopilot #1951` — feat: local mode. `micold-daemon orchestrator --serve-web` binds 127.0.0.1, serves the web bundle from the API's origin, prints a one-time access link, and exchanges it for an owner session cookie. A systemd user unit starts it on login. Stores on SQLite through #1948's traits. labels: flow:feature, effort:low
- **Kind**: feature
- **Effort**: low
- **Supervised**: no
- **Issue**: #1951
- **Worktree branch**: feat/1951_triage-local-mode
- **Started**: 2026-12-07
- **Phase**: plan
- **Next step**: tasks unit.

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | spec | What does #1951 own vs #1733 (open)? | #1951: --serve-web, loopback bind, same-origin bundle, one-time link, owner session, unit, SQLite. #1733: providers, invites, bootstrap code, token model, network bind rule. | agent-resolved | spec.md#context-and-ownership; #1733 body "local access link (#1951 serves it)" |
| D2 | clarify | FR-008: may the link go to the systemd user journal, or an owner-only file? | Neither: print the link at start only when stdout is a terminal; otherwise print a line naming the link command (no link created at start, never written to a file). Round 2: no critical ambiguities. | agent-resolved | spec.md#FR-009, #SC-004 (no secret in logs or stored records) |
| D3 | plan | #1733 merged: what does #1951 still build? | Reuse #1733's link create/redeem (10-min TTL), `/auth/local`, loopback cookie rule, WS auth, client `?link=` redemption. #1951 adds --serve-web/bind/default port, same-origin static serving, link at start (TTY) + `local link`/`reset` over the Unix socket, supersede/restart discard of pending links, per-origin refresh binding (FR-013), unit install, strings. Spec FR-010 aligned to 10 min. | agent-resolved | research.md#R1; crates/micold-core/src/orchestrator/signin.rs LOCAL_LINK_TTL_SECS |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec | 1 | design | 176efcd998968e6b956d90dccbce6efdc80e22d9 | 403dc26b1a9ff79ad774bef80ed7187a496a3e93:0ca13089368ed9ab80c5d19953e5ee51ccc3956a | CHANGES: 6 MAJOR 2 MINOR, all fixed |
| Spec | 2 | design | c126e01906b604dd06a64335c57303e9200ceb89 | 7f5506eea1c5c41326c0400da62f2abb8992e7bc:176efcd998968e6b956d90dccbce6efdc80e22d9 | MINOR-ONLY: 2 MINOR fixed, prose only |
| Plan | 1 | design | ba60a33892a6be6ce8cb6f4258402a4cddcf8090 | a144f545a06c939cfef390dcd5efafd70168b053:1c8e42b9c00b51979cd25f0abe01cfaababc7993 | CHANGES: 5 MAJOR 3 MINOR, all fixed |
| Plan | 2 | design | 9a05ca0078038ec17b0bcecf12a31a79bebb6264 | 3df8cf54665ad1826f0e909e012530a13c43efa7:ba60a33892a6be6ce8cb6f4258402a4cddcf8090 | MINOR-ONLY: 3 MINOR fixed, prose only |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

None.

## Follow-ups not done

None.
