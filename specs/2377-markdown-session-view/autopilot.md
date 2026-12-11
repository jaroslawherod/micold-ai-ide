# Autopilot ledger — #2377 markdown-session-view

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: Issue #2377: Web client structured session view: render markdown with a proper component (full text in the issue). labels: enhancement
- **Kind**: feature
- **Supervised**: yes
- **Effort**: default
- **Issue**: #2377
- **Worktree branch**: feat/2377_web-client-structured-session-view-render-markdown
- **Started**: 2026-12-11
- **Phase**: spec
- **Next step**: clarify unit: apply user's answers to FR-012, FR-013, FR-014 (escalated)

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
| D1 | clarify | … | … | agent-resolved / user | <path#section, or "AskUserQuestion YYYY-MM-DD"> |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec | 1 | spec | - | (r1) | CHANGES: 3 MAJOR, fixed |
| Spec | 2 | spec fixes | - | 2fca1621e6d529907359c022f5e29b5ee7df5780:4edac63be7510cd92dabd9d5fb48394292644c4f | CLEAN (1 MINOR fixed) |
| Spec | 2 | spec | c7eb10bfd1bd839468b1685dfd2e32f3186d60d7 | 9f22918a9f5682411e690897425951d21e73f8c2:c7eb10bfd1bd839468b1685dfd2e32f3186d60d7 | CLEAN |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

- **Category**: 1 Product or scope decision the repo does not settle
- **Banner**: sent 2026-12-11

### Q1
- **Question**: FR-012: should fenced code blocks offer a copy button?
- **Options**:
  1. Yes (Recommended) — small button on every fenced block, using `apps/client/src/platform/clipboard.ts` `copyText` (already handles insecure-origin fallback); visible failure feedback if it returns false.
  2. No — out of scope.
- **Recommended**: Yes — the helper exists, cost is small, the spec's default is yes.
- **Evidence**: issue #2377 lists it as open; `apps/client/src/platform/clipboard.ts`, `apps/client/src/components/CopyField.tsx`.

### Q2
- **Question**: FR-013: syntax-highlight code blocks?
- **Options**:
  1. No (Recommended) — plain mono text on the code surface; no bundle weight, no per-chunk cost while streaming.
  2. Yes — adds a highlighter dependency and per-chunk work, against SC-004/SC-005 and #2370.
- **Recommended**: No — no highlighter in `apps/client/package.json` today; highlighting can follow as its own issue.
- **Evidence**: grep of package.json files finds no prism/shiki/hljs; spec SC-005.

### Q3
- **Question**: FR-014: render the user's own messages as markdown?
- **Options**:
  1. No, plain text unchanged (Recommended) — users type literal text (code, `*`, `<`); avoids surprising reformatting of their input.
  2. Yes — same renderer as assistant text.
- **Recommended**: No — keeps user input verbatim; easy to add later.
- **Evidence**: `TranscriptView.tsx` Group renders user role in a bubble; issue #2377 leaves it open.

## Follow-ups not done

None.
