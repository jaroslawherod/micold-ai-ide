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
- **Next step**: M3: answer the SC-005 escalation, then finish T040, T042, T043 per *M3 state*, verify, PR

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2380 | Design | merged | 841f11aecc6c61a7cd4aba74f6a6dbe8f9460e47 |
| #2389 | M1 | merged | 1952854800a60122572331638b91f240fb44f02e |
| #2398 | M2 | merged | 2eaa89b80fc5928bc3f1d309ebf569468c7621ac |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T025 | full | Safe markdown renderer (US1 + US2) | #2389 | merged |
| M2 | T026–T034 | full | Code block copy and highlighting (FR-012, FR-013) | #2398 | merged |
| M3 | T035–T043, T046 | full | Steady streaming and transcript reuse (US3 + US4) | #… | in progress |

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
| Review A M2 | 2 | 2398 | 09dca1d6f6b2680d0cb0c0c4b77ed9ff984b6295 | a2cc9e41965033ec909f7065866e686ef67111ab:09dca1d6f6b2680d0cb0c0c4b77ed9ff984b6295 | CLEAN (fix diff f73defb69..b6e792eaa, sonnet; 1 MINOR pending-copy race, follow-up) |
| Review B M2 | 1 | 2398 | 09dca1d6f6b2680d0cb0c0c4b77ed9ff984b6295 | 29f626bfc9df3a50b32d4156469ad65a33798e89:28f31d2dd3d7f1476d929df18ac274ce7ae5b595 | CLEAN (reviewed at f780fe2c9; rebased onto origin/main 32ae86555, same patches, no apps/client change in main) |

## Declined review findings

- Review A M2 nit 3 (copy button labelled bare `copy.action`, identical for several blocks): the contract (CodeBlock) and T032 fix the label at `copy.action`, and the button sits inside the block's group labelled `markdown.codeLanguage` ("Code block, {lang}"), which names it for a screen reader.

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

### M3 state

M3 unit 1 handed over at the 150k cap; unit 2 (2026-12-12) rebased the work onto origin/main (969b5b4ec; M2 merge 2eaa89b80 recorded), ran the steady-state probes and escalated SC-005. Nothing pushed, no PR.

**Done** (committed, ticked): T035 `lex.test.ts` (trimStreamingTail cases + prefix fuzz/invariant), T036 `streaming.test.tsx`, T037 `trimStreamingTail` in `lex.ts` + called in `Markdown.tsx`, T038 autolink-after-`](` / `](<` rule in `inline.tsx`, T039 memo `Block` (in `Markdown.tsx`, not `blocks.tsx`: it must call `blocks.renderBlock` across the module boundary so tests can spy on it; record in `drift-M3.md`), T041 `reuse.test.tsx`, T046 two e2e cases in `e2e/markdown.spec.ts` (not run: no browsers on this host). Carry-in (1) done: `useCopyOutcome` drops a pending copy via a per-press token; test in `CodeBlock.test.tsx`. `tests/support/renderWithApi.tsx` now builds the theme once per call (a new theme on each rerender re-rendered every block and made SC-007 count 39 highlights). Red/green: lex, streaming, reuse, CodeBlock reds were "trimStreamingTail is not a function", 1 md-link for `[text](http://ex`, renderBlock calls `[]`, 39 highlight calls, stale "Copied."; then lex+streaming+reuse 39/39 green. Not yet recorded in `tdd/cycle-log.md`.

**Uncommitted-then-committed WIP to check first**: `CodeBlock.tsx` now defers the highlight (`useHighlighted`: plain text, then `setTimeout(…,0)` after mount, cleared on change/unmount) per T043's fallback. `CodeBlock.test.tsx`, `Markdown.test.tsx`, `safety.test.tsx` were NOT re-run after it: highlighted-span cases likely need `await act(() => new Promise((r) => setTimeout(r, 0)))` or fake timers. Revert the deferral if the escalation below drops it.

**Open: T040 (docs), T042 (`perf.test.tsx` written, failing), T043.** SC-005 cannot be met; the plan's fallback proved false:
- 500-message mount, new vs legacy (median of 5, `-w 1`, 768 MB): ratio 3.85 before the deferral, 6.60 after (noise on a loaded host).
- RNTL 14 `render` is async (`await act`), which runs the `setTimeout(…,0)` inside the measurement, so R7's fallback moves nothing out. With fake timers (`doNotFake: ["performance"]`) and the copy `IconAction` mocked away, best case is still **3.08** (302 vs 98 ms).
- Per kind, 100 messages each, real timers: paragraphs 38/16, lists 102/44, tables 58/12, ts code 191/10, rust code 150/10. The copy `IconAction` (with Tooltip) costs ~1.4 ms per code block (~140 of 190 ms); lexing the corpus costs 35 ms alone (legacy total ~90-115 ms).
- The 300 KB case (carry-in 2) in `perf.test.tsx` runs out of the 768 MB heap at 6+ mounts; a steady-state probe (update one of 500 / append to 300 KB, `/tmp/autopilot-2377-m3/zz_probe.test.tsx` probe4) also OOMed: run each scenario in its own jest process.

**Next step after the answer**: deferred-highlight decision (revert unless the answer keeps it), T040, T042/T043 per the answer, cycle-log entries for the reds above, verify.md (scoped gate per D10, review A high, review B), pr.md.

## Open escalation

- **Category**: 6 The plan proved false, and the fix changes requirements
- **Question**: SC-005 (500-message transcript within 20% of the legacy renderer) cannot be met on first mount; what should SC-005 measure?
- **Options**:
  1. Restate SC-005 as steady state (Recommended) — An update (one message of 500 changed, or a chunk appended to a large message) costs at most 1.2x the legacy renderer for the same update; T042 tests that. First-mount numbers go in the PR as information, and a follow-up issue covers first mount of large messages. Revert the deferred highlight (it does not help under RNTL and measured worse).
  2. Option 1 plus a size budget now — Above a per-message threshold (e.g. 50 KB or N fences), render fences as plain mono text without highlight or copy action. Adds a task and an FR-013 change to M3.
  3. Keep first mount with a looser bound (<= 5x) — Fake timers, deferred highlight. Flaky: 3.08-6.60x measured on the 500 corpus, and a 100 KB message is 6.2x.
  4. Drop SC-005 and the perf test — No performance guard at all.
- **Recommended**: Restate SC-005 as steady state — the issue (#2370 streaming) is about updates, where the memo design is 4-7x faster than legacy; no first-mount design reaches 1.2x (best case 3.08x with highlight and copy action removed).
- **Evidence**: Jest, one scenario per process, `-w 1`, 768 MB heap, probes in /tmp/autopilot-2377-m3/p5 (run.sh, run2.sh, *.log). Update one of 500: new 10.0 ms, legacy 74.0 ms (median of 5). Append to 100 KB message: new ~60 ms, legacy ~230 ms. First mount 500 messages: 3.85x (no deferral), 6.60x (deferral), 3.08x best case (fake timers, copy action mocked). First mount 100 KB message: new 2138 ms / 448 MB heap, legacy 343 ms / 163 MB. 300 KB message: new renderer runs out of the 768 MB heap on first mount (both mount-only and append runs); legacy mounts in 851 ms / 292 MB, appends in ~690 ms. Cost per fence: copy IconAction ~1.4 ms, highlight the rest.
- **Banner**: sent 2026-12-12

## Follow-ups not done

- Review A M2 round 2 MINOR: `useCopyOutcome` does not drop a pending `copyText` result when the text changes during the press, so a streaming block can show feedback for the new text. Guard with a per-press token (M3 touches streaming).
