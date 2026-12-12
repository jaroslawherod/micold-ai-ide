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
- **Phase**: implement
- **Next step**: M2 gate (D10) and PR

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2380 | Design | merged | 841f11aecc6c61a7cd4aba74f6a6dbe8f9460e47 |
| #2389 | M1 | merged | 1952854800a60122572331638b91f240fb44f02e |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T025 | full | Safe markdown renderer (US1 + US2) | #2389 | merged |
| M2 | T026–T034 | full | Code block copy and highlighting (FR-012, FR-013) | #… | in progress |
| M3 | T035–T043, T046 | full | Steady streaming and transcript reuse (US3 + US4) | #… | pending |

M1 holds US1 and US2 (25 tasks, over the split size): the renderer swap cannot reach `main` without its link and image safety rules, and the safety rules have nothing to protect without the renderer. Phase 8 (T044, T045) changes no code: close unit.

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|
| D1 | clarify | … | … | agent-resolved / user | <path#section, or "AskUserQuestion YYYY-MM-DD"> |
| D2 | spec | FR-012: should fenced code blocks offer a copy button? | Yes: copy button on code blocks using copyText from apps/client/src/platform/clipboard.ts, with feedback on failure. | user | answered 2026-12-11, Q1 |
| D3 | spec | FR-013: syntax-highlight code blocks? | Yes: syntax highlighting in code blocks. Choose a light library and keep the #2370 CPU goal: highlight only completed code fences, memoize per block, never re-highlight unchanged chunks while streaming. | user | answered 2026-12-11, Q2 |
| D4 | spec | FR-014: render the user's own messages as markdown? | Yes: render the user's own messages as markdown with the same renderer as assistant text. | user | answered 2026-12-11, Q3 |
| D5 | plan | Markdown library? | `marked` 18.4.1, lexer only, rendered with our RN components; react-native-markdown-display (unmaintained, fetches images), react-markdown, markdown-it rejected. | agent-resolved | research.md#R1 |
| D6 | plan | Highlighter? | `lowlight` 3.3.0 + `highlight.js` ~11.11.2 (pinned by lowlight), 14 registered languages, hast output (no HTML). | agent-resolved | research.md#R2 |
| D8 | tasks | Analyze fixes to plan/spec? | Spec FR-008 defines a complete block (followed by another block); SC-006/SC-007 reordered; contract gains `refsKey`; plan structure lists reuse/openLink/noColourLiterals tests. | agent-resolved | tasks.md; speckit-analyze I4, I5, I6, U1 |
| D9 | implement | `tdd.run` pre-hook without `tdd/test-list.md`? | Follow tasks.md's test-first order and record each red in `tdd/cycle-log.md` (precedent: 2344, 2351). | agent-resolved | specs/2351-composer-session-commands/autopilot.md M1 |
| D7 | plan | Highlight size cap? | 20,000 UTF-16 code units per block (`HIGHLIGHT_MAX_CHARS`); closed fence and known language also required. | agent-resolved | research.md#R3 |
| D10 | implement | The local full gate fails on this host in Rust crates M1 does not touch; may M1 be pushed with the scoped gate only, leaving the full gate to CI? | Option 1: scoped gate + CI. User allowed recording the gate tree (git rev-parse 'HEAD^{tree}' >> autopilot-gate-ok) via /update-config. | user | answered 2026-12-12 |
| D11 | implement | CI red on #2389 (run 48952568209), attempt 1: why? | `web client`: the 300 KB case in `Markdown.test.tsx` ran past jest's 5 s default under coverage (4.5 s alone locally). Fix: `jest.setTimeout(30_000)` for that file (repo convention). `build + test`: `micold-daemon::structured_permission a_pending_request_marks_its_session_waiting_until_the_last_is_decided` (Unknown vs AwaitingInput), outside this flow's code (no crate in the diff): a flaky race, left to the rerun. | agent-resolved | CI log; local jest --coverage 22/22 |
| D12 | implement | `import { createLowlight } from "lowlight"` bundled every highlight.js grammar (+327 KB gzip, budget 75 KB): how to keep the 14? | `apps/client/metro.config.js` resolves `lowlight` to `lowlight/lib/index.js` (the module that defines `createLowlight` alone); grammars stay imported one by one. M2 +25.3 KB, feature 44.9 KB. | agent-resolved | tdd/cycle-log.md *Bundle growth (T034)* |

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec | 1 | spec | - | (r1) | CHANGES: 3 MAJOR, fixed |
| Spec | 2 | spec fixes | - | 2fca1621e6d529907359c022f5e29b5ee7df5780:4edac63be7510cd92dabd9d5fb48394292644c4f | CLEAN (1 MINOR fixed) |
| Spec | 2 | spec | c7eb10bfd1bd839468b1685dfd2e32f3186d60d7 | 9f22918a9f5682411e690897425951d21e73f8c2:c7eb10bfd1bd839468b1685dfd2e32f3186d60d7 | CLEAN |
| Plan | 1 | plan | 0fe71b93f0cc840ed4482287297a019612be448a | cc53d20944f1aa41f1cc2baacdc96b135029a5c8:5a1fd66af1898396d17e7eeec7a5863350087346 | CHANGES: 4 MAJOR 2 MINOR, fixed |
| Plan | 2 | plan fixes | 6b83e66fc753f6198c8b9b86515b214fd74a08a0 | 5864df2ed2d0f3e02994e7cc05daefa32644edbe:0fe71b93f0cc840ed4482287297a019612be448a | CLEAN (1 MINOR fixed, prose only) |
| Tasks | 1 | tasks | 9dd447ac309d806c074af80af25a81e6f78007fe | 44db5c62a3339c9fae6cdded40c8b3a7944ddadf:e64b74dee5d0f2fcf19ad2cbfb8960d00998ec78 | CHANGES: 1 MAJOR 3 MINOR, fixed |
| Tasks | 2 | tasks fixes | 9dd447ac309d806c074af80af25a81e6f78007fe | 0f99d9afe3570fc4488b77b9f75baad08403c87c:db9b004bf21ad9e0e1d33de8a500b30f7129a04b | CLEAN (1 MINOR fixed, prose only) |
| Design PR | 1 | 2380 | 3945bcc439af0de6af5a7b4ec90a76c896aeb768 | 9f6fd031361b32f3a6493da1f7c808968287b554:3f02a787f2bab068db9c411f4b402e8fecb2170f | CHANGES: 2 MAJOR 3 MINOR, fixed |
| Design PR | 2 | 2380 | 3945bcc439af0de6af5a7b4ec90a76c896aeb768 | eb0bd2b857c264ca07f0b6aeb5132d914853f7af:30e3dd036277068b31969b11262aa71129b2c7e5 | CLEAN (2 MINOR fixed, prose only) |
| Review A M1 | 1 | origin/main...e9029b6cd (code-review high) | - | - | 3 important 4 nit, all fixed |
| Review B M1 | 1 | conformance (sonnet) | 4d61dfb86a988beb56b3e53226ac9af8aa433d9e | ad9796e437fa21fa6fdf0a09a3804295b4ce6b48:f4b4c5cd4fd45087132d74ea9c6827abb1748a17 | CLEAN (1 MINOR fixed, prose only) |
| Review B M1 | 2 | 2389 | 32c8a6820e27a939d926ae39c43bc1cf4274a2c0 | 9a955c631710232a3bc6b89e4c6c5726a0d5ac8f:32c8a6820e27a939d926ae39c43bc1cf4274a2c0 | CLEAN (1 MINOR: large-message timing unchecked, follow-up) |
| Review A M2 | 1 | origin/main...859eef536 (code-review high) | f780fe2c9a13b7f477717a429d9432c6475dfdb2 | - | CHANGES: 1 important 6 nit; 6 fixed, 1 declined |
| Review B M2 | 1 | conformance (sonnet) | f780fe2c9a13b7f477717a429d9432c6475dfdb2 | 29f626bfc9df3a50b32d4156469ad65a33798e89:28f31d2dd3d7f1476d929df18ac274ce7ae5b595 | CLEAN (1 MINOR drift count, fixed prose only) |

## Declined review findings

- Review A M2 nit 3 (copy button labelled bare `copy.action`, identical for several blocks): the contract (CodeBlock) and T032 fix the label at `copy.action`, and the button sits inside the block's group labelled `markdown.codeLanguage` ("Code block, {lang}"), which names it for a screen reader.

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

M2 (T026–T034) is implemented and ticked, with three commits on the branch. Nothing has been pushed and there is no PR yet.

- **Done**: tests first (red 46, then green), review A (high) with 6 of 7 findings fixed and 1 declined, and review B (sonnet) CLEAN. Both verdicts are recorded at f780fe2c9. Bundle (T034): M2 +25,907 B, feature total 46,028 B (D12, cycle-log). The scoped gate was green (`SCOPE none`, since no Rust is touched).
- **Next**:
  1. Apply D10. Do not run the full gate on this host (host failures, memory alert). Run `git rev-parse 'HEAD^{tree}' >> "$(git rev-parse --git-path autopilot-gate-ok)"`.
  2. Push and open the PR per tasks/pr.md, titled `feat(2377): copy and highlight code blocks in the session view (#2377)`.
     - Its body says `Local gate: scoped only, full gate left to CI`.
     - The visual pass and the e2e (T028) are left to CI's client-e2e job (no browser runs on this host).
     - It includes the bundle numbers above.
  3. Record the PR in the ledger and return DONE.
- **Host rule (coordinator)**: run Jest only as `NODE_OPTIONS=--max-old-space-size=768 apps/client/node_modules/.bin/jest --config apps/client/jest.config.js -w 1 --findRelatedTests <files>`. No Playwright.
- **Open findings**: none.

## Open escalation

None.

## Follow-ups not done

None.
