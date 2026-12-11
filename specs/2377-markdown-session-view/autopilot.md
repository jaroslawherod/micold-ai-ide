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
- **Next step**: M1 verify: review B (conformance) and visual pass, full gate, PR (see Handover)

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2380 | Design | merged | 841f11aecc6c61a7cd4aba74f6a6dbe8f9460e47 |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T025 | full | Safe markdown renderer (US1 + US2) | #… | in progress |
| M2 | T026–T034 | full | Code block copy and highlighting (FR-012, FR-013) | #… | pending |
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

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

M1 unit 1 (context cap). Done: branch rebased on origin/main (2380 merged, 841f11aec); T001-T025 all
ticked and committed (renderer `apps/client/src/components/markdown/{Markdown,blocks,inline}.tsx`,
safety and component tests, `e2e/markdown.spec.ts`, i18n, user guide, bundle +19.6 KB gzip in
`tdd/cycle-log.md`). Scoped gate green (SCOPE none: client-only diff). Review A (code-review high) run
once: 7 findings (keyboard Enter on links, decode href entities before the policy, image inside a link,
alt from tokens, checkbox focusable/variant, more named entities, column width from plain text), all
fixed with tests; client typecheck, lint and `tests/markdown tests/transcript` green (230 passed).
Next: verify.md step 2: review B (conformance, sonnet) and the visual pass. Playwright browsers cannot
start on this host (missing libglib-2.0), so `markdown.spec.ts` and screenshots run only in CI: say so
in the PR body. Then full gate (`mise run gate`, or scoped-only + CI per gate.md: client-only diff),
PR per pr.md (title `feat(2377): render markdown safely in the session view (#2377)`).
Open: T010's per-instance copy-feedback clause deferred to M2 T027 (no copy action in M1).
No PR opened yet.

## Open escalation

None.

## Follow-ups not done

None.
