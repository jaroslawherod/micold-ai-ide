# Autopilot ledger — #2247 session-environment

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Issue #2247 "Sessions started in worktrees have no gh credentials, git identity, or autopilot tools"; labels: bug, in-progress, flow:feature
- **Kind**: feature
- **Effort**: default
- **Supervised**: no
- **Issue**: #2247
- **Worktree branch**: claude/project-thread-sdbhwh
- **Started**: 2026-12-07
- **Phase**: done (close PR pending)
- **Next step**: re-review the close fix diff (round 2, sonnet), then open the close PR `docs(2247): close the spec (#2247)` and merge it; nothing else remains

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2252 | design | merged | b9095932459b6d17af44322194ef0b0dc8569650 |
| #2254 | M1 | merged | d8361354e2aabc33e79fc37c689c463ec5e60ffa |
| #2257 | M2 | merged | 8c1e8411cde82471e72e4fa77c11741503cf5a9a |
| #2258 | close | open | |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T006, T006a, T007, T008 | full | daemon image carries jq python3 mise uptime; shared session tool list smoke- and drift-tested | #2254 | merged; A clean, B clean |
| M2 | T009, T009a, T009b, T010–T012 | full | preflight names every missing tool once | #2257 | merged (kind e2e green); A minor-only (fixed), B CLEAN (round 2) |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | spec | Scope of #2247 | "Git identity + tools only"; token and issue reads stay with #2126 (US4 deferred P3) | jaro, confirmed on a decision card 2026-12-07 17:23Z | spec.md#Out of Scope |
| D2 | spec | Repo-level user.name/email vs project identity | Project identity always wins in the session (env overrides config), all four values, no config writes; no half-applied mix | unit (review F2, option a) | spec.md FR-002, Edge Cases |
| D3 | plan | Git identity part of #2247 | Moves to #2248 (another thread owns it, incl. preflight.sh identity check / FR-009 and a MICOLD_GIT_IDENTITY_MISSING hint); #2247 keeps only image toolchain + missing-tool message | jaro, decision card 2026-12-07 17:34Z | spec.md#Out of Scope |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec | 1 | spec.md | f278c0954e624b7d732bfb804e2267bc0064d947 | 6d3bc21b927c411ad1a1bb171ac929f77ab7a01f:471a1837de14edc0de2bca1cd993d527585c7975 | CHANGES (5 findings: 2 MAJOR fixed, 3 MINOR fixed) |
| Spec | 2 | spec.md | 5a6b572da7f2d3f757193466e29a40f2c6fd9f8e | 6e7a2c6dff8d96bf65b8955f36e1a20029d3c08b:f278c0954e624b7d732bfb804e2267bc0064d947 | CLEAN (2 MINOR fixed) |
| Plan | 1 | plan.md, research.md, contracts/, quickstart.md | 167544e6869594238f94e9061fd6d957aa52f499 | 576d0ab934456c9a59650730eca882342f0ea374:2e55c2fb908108325dfde41bfe7b662d75ec9229 | CHANGES (5: F1-F4 moved to #2248 (D3), F5 fixed) |
| Spec + Plan | 2 | spec.md, plan.md, research.md, contracts/, quickstart.md | 167544e6869594238f94e9061fd6d957aa52f499 | 96c5f2376eb85051157b83fb965530100b0aa0ee:167544e6869594238f94e9061fd6d957aa52f499 | CHANGES (5: F1, F2 MAJOR fixed; F3-F5 MINOR fixed) |
| Spec + Plan | 3 | r2 fix diff (spec.md, research.md R5, contracts/tool-list.md, checklists) | 9353142399811f8e570745dcab3a83cc99197262 | 35caf67493f9d8c036ca77288d4c76309acff61a:9353142399811f8e570745dcab3a83cc99197262 | CHANGES (3: F1 MAJOR fixed (grep -w, no regex); F2, F3 MINOR fixed) |
| Spec + Plan | 4 | r3 fix diff (research.md R5, contracts/tool-list.md, spec.md edge case, plan.md M1 tests) | 3651acdec90c0c48ef9876e93452f41660fa8996 | d1dc8160d26e56b8805177ad69375a4d1f06d9a0:3651acdec90c0c48ef9876e93452f41660fa8996 | CHANGES (1 MINOR: plan.md malformed-row claim fixed; FR-006 wording aligned; no round 5, single MINOR) |
| Tasks | 1 | tasks.md | e0f9426b7881ba7ab73672a15d003a1d6dd8473a | e451c472a5de62e8ad647f5ed7c9a75a57f9be7a:dce4feeab1b22efbf9fbaa300a945ee5cae139ec | CHANGES (7: F1-F4 MAJOR fixed; F5-F7 MINOR fixed) |
| Tasks | 2 | tasks.md | e0f9426b7881ba7ab73672a15d003a1d6dd8473a | c46887f2ac6c124de42fe1744bfca56175bca58e:e0f9426b7881ba7ab73672a15d003a1d6dd8473a | CLEAN |
| A (code-review high) | 1 | M1 | b44e0be601bee2322f33b4114df243c43cd5d7c4 | 4e15a8d59..b44e0be60 | CLEAN (2 MINOR: A-F1 verify target named, A-F2 shared install-mise.sh; A-F1 fixed, A-F2 declined) |
| B (conformance) | 1 | M1 | b44e0be601bee2322f33b4114df243c43cd5d7c4 | 4e15a8d59..b44e0be60 | CHANGES (B-F1 MAJOR kube-e2e.md named on T007 + drift-M1.md; B-F2..F4 MINOR fixed) |
| B (conformance) | 2 | M1 | 882640ee273e35796745cfc9fb189c5ace114c2e | b44e0be60..882640ee2 | CLEAN (1 MINOR: Dockerfile.orchestrator:42 comment line ~120 cols; left as is) |
| A (code-review high) | 1 | M2 | pending | fda1a896be3fa21491f352355c36413d27e17785:5b6e670c0c97438128d1d9ad2faa87f2c1df5314 (snapshot before review; base 882640ee2) | pending |
| B (conformance) | 1 | M2 | pending | fda1a896be3fa21491f352355c36413d27e17785:5b6e670c0c97438128d1d9ad2faa87f2c1df5314 | pending |
| A (code-review high) | 1 | M2 | 3d0e1f88976dd93091aacc20584c4279b3731b3e | fda1a896be3fa21491f352355c36413d27e17785:5b6e670c0c97438128d1d9ad2faa87f2c1df5314 | MINOR-ONLY (A-F1, A-F2 fixed in 3d0e1f88976dd93091aacc20584c4279b3731b3e) |
| B (conformance) | 1 | M2 | 5b6e670c0c97438128d1d9ad2faa87f2c1df5314 | fda1a896be3fa21491f352355c36413d27e17785:5b6e670c0c97438128d1d9ad2faa87f2c1df5314 | CHANGES (B-F1 drift-M2.md, B-F2 parser, B-F3 ticks: fixed in 3d0e1f88976dd93091aacc20584c4279b3731b3e) |
| B (conformance) | 2 | M2 | 3d0e1f88976dd93091aacc20584c4279b3731b3e | ab5853c355f2dacf30c845ef4dd447d9b4265e0a:3d0e1f88976dd93091aacc20584c4279b3731b3e | CLEAN |
| Close (diff) | 1 | tdd/verification.md, spec.md Status, ledger | 0d72a49af9826aff8b3cbb6fb35f637481a04368 | 59a70ed58501b6087aabb1edc690c68d5369fce7:ce293d17b105e4110409bb00dfe2131e36f72c04 (base ce293d17b) | CHANGES (F1 MAJOR #2257 status and e2e claim: now true, #2257 merged with kind e2e green; F2 MINOR row values filled; F3 MINOR red-on-base wording: fixed, prose only) |
| Close (diff) | 2 | fix diff 0d72a49af..00801bbe3 | 00801bbe33e3fa5aa90b2fa1a54a3785e6f8c4e2 | 0d72a49af..00801bbe3 | MINOR-ONLY (F1 #2254 SHA typo in ledger, fixed) |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|
| Plan | Plan r1 | F1 BLOCKER: app/resume routes miss begin_task without token | moved to #2248 (D3) |
| Plan | Plan r1 | F2 BLOCKER: MCP create_session / local daemon never reach identity | moved to #2248 (D3) |
| Plan | Plan r1 | F3 MAJOR: no-identity message surface missing | moved to #2248 (D3) |
| Plan | Plan r1 | F4 MAJOR: route-audit test not red-first | moved to #2248 (D3) |
| M1 | A r1 | A-F2 MINOR: mise install block near-copied from packaging/basic/Containerfile; share one install-mise.sh | Any file change under packaging/basic/ changes BASIC_IMAGE_CONTENT_HASH, forcing a basic-image republish and a second pin PR (project rule: packaging/basic changes ship in two PRs); out of proportion for a MINOR dedup and outside #2247. Dockerfile.orchestrator keeps an inline block that mirrors the Containerfile and reads the same mise.sha256 pin. |

## Handover

None.

## Open escalation

None.

## Follow-ups not done

Token and issue-read part of #2247: epic #2126. Git identity part: #2248. Both stay open and are out of scope here; nothing else deferred.
