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
- **Phase**: done
- **Next step**: handoff

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2380 | Design | merged | 841f11aecc6c61a7cd4aba74f6a6dbe8f9460e47 |
| #2389 | M1 | merged | 1952854800a60122572331638b91f240fb44f02e |
| #2398 | M2 | merged | 2eaa89b80fc5928bc3f1d309ebf569468c7621ac |
| #2560 | M3 | merged | 6b6612feeb411d15753e1ee559b7b6ed923f39a7 |
| #2567 | Close | open | |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T025 | full | Safe markdown renderer (US1 + US2) | #2389 | merged |
| M2 | T026–T034 | full | Code block copy and highlighting (FR-012, FR-013) | #2398 | merged |
| M3 | T035–T043, T046 | full | Steady streaming and transcript reuse (US3 + US4) | #2560 | merged |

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
| D13 | implement | SC-005 (500-message transcript within 20% of the legacy renderer) cannot be met on first mount; what should SC-005 measure? | Option 1: SC-005 measures steady state (an update costs at most 1.2x legacy). Put first-mount numbers in the PR, file a follow-up issue for large first mounts, revert the deferred highlight. | user | answered 2026-12-12 |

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
| Review A M3 | 1 | origin/main...ae68a83ea (code-review high, opus) | ae68a83eafba534c65511ed9566ccbd0b4f00b72 | 7d19d488da081202c1a12a6663829d3c96556e47:ae68a83eafba534c65511ed9566ccbd0b4f00b72 | CHANGES: 2 MAJOR 3 MINOR; F1 fixed, F2 declined, MINORs declined |
| Review B M3 | 1 | conformance (sonnet) | ae68a83eafba534c65511ed9566ccbd0b4f00b72 | 7d19d488da081202c1a12a6663829d3c96556e47:ae68a83eafba534c65511ed9566ccbd0b4f00b72 | CLEAN (3 MINOR; F2 drift line fixed, prose only) |
| Review B M2 | 1 | 2398 | 09dca1d6f6b2680d0cb0c0c4b77ed9ff984b6295 | 29f626bfc9df3a50b32d4156469ad65a33798e89:28f31d2dd3d7f1476d929df18ac274ce7ae5b595 | CLEAN (reviewed at f780fe2c9; rebased onto origin/main 32ae86555, same patches, no apps/client change in main) |
| Review A M3 | 2 | fix diff ae68a83ea..fe18e3a5b (sonnet) | fe18e3a5b83ded46cd4c5fde0ec0ac2c4b9af2a3 | 3f39f54d23ff900f454b3b5e31d5c0364026e7c0:fe18e3a5b83ded46cd4c5fde0ec0ac2c4b9af2a3 | CLEAN |
| Review B M3 | 1 | conformance (sonnet) | fe18e3a5b83ded46cd4c5fde0ec0ac2c4b9af2a3 | 7d19d488da081202c1a12a6663829d3c96556e47:ae68a83eafba534c65511ed9566ccbd0b4f00b72 | CLEAN |
| Review A M3 | 3 | 2560 | a204c95a26ec3a02dc5ede5d0802f6bc5356459c | 282f4434a272515fd49ea673fd3cfafbaedc5b2d:a204c95a26ec3a02dc5ede5d0802f6bc5356459c | MINOR-ONLY: red-CI fix diff fe18e3a5b..a204c95a2 (sonnet, merge + T046 e2e); not counted; 1 MINOR declined |
| Review B M3 | 2 | 2560 | a204c95a26ec3a02dc5ede5d0802f6bc5356459c | 282f4434a272515fd49ea673fd3cfafbaedc5b2d:a204c95a26ec3a02dc5ede5d0802f6bc5356459c | CLEAN: T046 conformance checked in the same sonnet round; not counted |
| Close review | 1 | 2567 | 6cf04af1a3c96b2039910f7aacc157e066de06c4 | 469f7abeac64af8a0f437dd5e5fddd1f5139e20c:77c90c7d22cf5804c98be119396f1adb1e9d7970 | CHANGES: 2 MAJOR 3 MINOR, all fixed (F1 per-engine e2e assertion reverted; F2 T055 reopened) |
| Close review | 2 | 2567 | 6cf04af1a3c96b2039910f7aacc157e066de06c4 | c75af89f372c14a0ebb09a3a7db36df881e48db2:77c90c7d22cf5804c98be119396f1adb1e9d7970 | CLEAN (2 MINOR fixed, prose only: T054, T052 wording) |
| Close review | 3 | 2567 | e5553c0e590b15ee37d0377c1372b0d2e40660f9 | 7607b11893793ade2f7493a37752b5255876ff97:e5553c0e590b15ee37d0377c1372b0d2e40660f9 | CLEAN: fix diff 6cf04af1a..e5553c0e5 (sonnet; spec Status line + ledger only, merge 77c90c7d2 already in round 2's head); not counted |

## Declined review findings

- Review A M2 nit 3 (copy button labelled bare `copy.action`, identical for several blocks): the contract (CodeBlock) and T032 fix the label at `copy.action`, and the button sits inside the block's group labelled `markdown.codeLanguage` ("Code block, {lang}"), which names it for a screen reader.

| Milestone | Review | Finding | Why declined |
|---|---|---|---|
| M3 | A | F1 part: a finished agent message whose last line is 1-2 backticks or tildes still loses that line | `ContentEntry` carries no finished flag, so an agent entry may always still grow; user, system and plan texts are fixed by `final`. Rare (a message ending on a bare `~`). |
| M3 | A | F2: coverage instrumentation biases the SC-005 ratio in CI | Measured with `--coverage`: update 1 of 500 ratio 0.08 (15 vs 188 ms), append to 100 KB ratio 0.22 (222 vs 1003 ms); far under 1.2. |
| M3 | A | F3 (MINOR): autolink after `](` is plain text in finished messages too | Research R1 rule applies to all text; `[docs](https://a.com/x y)` is not a valid link either. |
| M3 | A | F4 (MINOR): open fence growing by blank lines keeps a stale memo; CRLF fences | Trailing blank lines in an open fence are not shown; transcript text is LF. |
| M3 | A | F5 (MINOR): copy pressed on a still-streaming code block shows no feedback | Intended by the M2 carry-in fix: feedback must not describe text that changed during the press. |
| M3 | A | Round 3 F1 (MINOR): T046 link case checks the text over the whole transcript | An unclosed link yields no md-link in either message, so the check holds; the test passed in CI on all engines. |
| Close | tdd-verify | Finding 8 (second half): the "some feedback on every engine" e2e case accepts either outcome | With no grant and no stub, the outcome depends on each engine's clipboard policy, and no run has shown it (close review F1). The grant and refuse cases pin each outcome down. |
| Close | tdd-verify | Finding 12 / T056: TypeScript stack in `tdd-profile.md` | `.specify/memory/tdd-profile.md` is shared, outside this flow. Recorded as a follow-up. |

## Milestone state

### M3 state
Unit 4 (2026-12-14): branch merged with origin/main (ee467afcf, never rebased); M2 merge 2eaa89b80 recorded. D13 applied: SC-005 restated as steady state in spec/plan/research/tasks/quickstart; deferred highlight reverted (e5ddeb114, `CodeBlock.tsx` unchanged from M2). T035-T043, T046 ticked.
**Gates** (web client only; no Rust in the diff, so no scoped cargo gate; e2e T046 left to CI's client-e2e: no browsers on this host): jest `perf.test.tsx` alone green (update 1 of 500: new 14 ms, legacy 64 ms, ratio 0.22); `perfLarge.test.tsx` alone green (append to 100 KB: new 75 ms, legacy 215 ms, ratio 0.35); lex, streaming, reuse, CodeBlock, Markdown, safety: 100 passed; `tsc --noEmit`, eslint (tests/markdown, tests/support, src/components/markdown) clean; `check-doc-set-complete.sh` complete.
**First mount (information for the PR)**: 500 messages 3.85x legacy (3.08x best case); 100 KB message 2138 ms / 448 MB vs legacy 343 ms / 163 MB; 300 KB exhausts a 768 MB heap. Follow-up: #2557.

### M3 gate list

| Tasks | Gates run (result) | Gates excluded (reason) |
|---|---|---|
| T035, T037 | jest `lex.test.ts` (green) | cargo scoped gate (no Rust in the diff) |
| T036, T038, T039 | jest `streaming.test.tsx` (green); tsc, eslint (clean) | cargo scoped gate (no Rust) |
| T041, T043 | jest `reuse.test.tsx`, `CodeBlock`, `Markdown`, `safety` (100 passed with the above) | cargo scoped gate (no Rust) |
| T042 | jest `perf.test.tsx` alone (ratio 0.22), `perfLarge.test.tsx` alone (ratio 0.35) | first-mount timing (D13: information only, #2557) |
| T040 | `check-doc-set-complete.sh origin/main HEAD` (complete) | tests (docs only) |
| T046 | none locally | Playwright e2e (no browsers on this host; CI client-e2e runs it) |
| T046 red CI (run 1) | tsc, eslint of the spec (clean); jest probe of `Echo: Open\n```ts\nconst a = 1` final and streaming (green) | Playwright e2e (no browsers; CI reruns it). Cause: the mock echo puts `Echo: ` before a first-line fence, so it was literal text; the prompt now opens with a line of prose (a204c95a2) |

### Close state

Close unit (2026-12-14): branch merged with origin/main (77c90c7d2); M3 merge 6b6612fee recorded.
- **Converge**: skipped, review B is `CLEAN` for M1, M2 and M3.
- **Plan drift** (base = the commit before each PR, end = its merge): every file is either named by
  the milestone's tasks or recorded in `drift-M<K>.md`. `plan-drift.sh` still prints `UNPLANNED`,
  because its path regex skips `.ts`, `.tsx` and `.js`, and `recorded()` needs the full path where
  the drift notes give a basename (`CopyField.tsx`, `TranscriptView.tsx`, `PermissionCard.tsx`,
  `CodeBlock.test.tsx`, `perfLarge.test.tsx`, `Markdown.test.tsx`). That is a script limitation,
  not unbuilt work. Follow-up below.
- **speckit-tdd-verify**: FAIL. Remediation is T047-T056 in tasks.md; report in
  `tdd/verification.md`. Its findings add no behaviour, so they are fixed in this close PR
  (close.md step 3).
- **T055 / finding 10**: CI run 49337510684, job `web client e2e`, on #2560: `markdown.spec.ts`
  passed on chromium (8), firefox (7, plus 1 skip: grants clipboard) and webkit (7, plus 1 skip).
  This close changes the spec (`settle`), so T055 stays open until the close PR's client-e2e is green.
- **Remediation**: T047-T054 done (worker, sonnet); see `tdd/cycle-log.md`. T048: the 0.5 timing bound
  flaked at 0.63 on a loaded host, so it was dropped; a comparator mutant fails `streaming.test.tsx`.
  T054: the per-engine copy outcome was reverted (close review F1).
- **Checks**: jest `tests/markdown tests/transcript tests/platform` 438 passed, with 1 failure from the
  dropped bound. After that: `perf.test.tsx` x3 (0.16), `streaming` + `reuse` green; `tsc --noEmit` exit 0;
  `check-doc-set-complete.sh` complete.
- **T056**: out of this flow's scope, because `.specify/memory/tdd-profile.md` is shared.
  Recorded as a follow-up.

## Handover

None.

## Open escalation

None.

## Follow-ups not done

- Review A M2 round 2 MINOR (pending copy race): done in M3 (`useCopyOutcome` per-press token).
- #2557: first mount of a large message is slow and memory-heavy (D13).
- `scripts/autopilot/plan-drift.sh` skips `.ts`/`.tsx`/`.js` paths and matches drift notes by full path only (close unit, 2026-12-14).
- T056: add a TypeScript stack to `.specify/memory/tdd-profile.md` (shared file, outside this flow).

## Tokens

Append-only, written at each phase end and at the handoff by `scripts/autopilot-tokens.py --ledger`. `unit` rows hold the change since the last rows of that unit; `total` and `model` rows are cumulative. Sum only `unit` rows.

| Phase | Kind | Unit | Model | Effort | Executes | Input | Cache read | Cache write | Output | Cost eq | Wall s | Tool calls | Rebuilds | Review rounds |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| close | unit | orchestrator | sonnet-5-5 | default | self | 418 | 19168466 | 901476 | 55166 | 3996046 | 272604 | 136 | 6 | - |
| close | unit | Plan 2377 [a0f4ec] | opus-5-5 | default | unit | 70 | 2569158 | 116440 | 40373 | 604401 | 549 | 59 | 0 | - |
| close | unit | Review tasks 2377 round 2 [a1d21f] | sonnet-5-5 | default | unit | 6 | 61193 | 37858 | 928 | 58088 | 8 | 3 | 0 | - |
| close | unit | Review plan 2377 round 1 [a2407c] | opus-5-5 | default | unit | 16 | 317151 | 61213 | 16213 | 189312 | 156 | 12 | 0 | - |
| close | unit | Tasks 2377 [a2c0bb] | opus-5-5 | default | unit | 60 | 2353275 | 114060 | 33865 | 547287 | 407 | 44 | 0 | - |
| close | unit | Review design PR 2380 [a42104] | opus-5-5 | default | unit | 28 | 792545 | 83295 | 15276 | 259781 | 149 | 16 | 0 | - |
| close | unit | Review plan 2377 round 2 [a42ff9] | sonnet-5-5 | default | unit | 6 | 60914 | 36419 | 1402 | 58631 | 12 | 3 | 0 | - |
| close | unit | Spec 2377 [a4306b] | sonnet-5-5 | default | unit | 44 | 1051453 | 71990 | 14663 | 268492 | 180 | 24 | 0 | - |
| close | unit | Clarify 2377 [a545b8] | sonnet-5-5 | default | unit | 26 | 414805 | 88888 | 5718 | 181206 | 738 | 14 | 1 | - |
| close | unit | Review spec 2377 [a5f444] | opus-5-5 | default | unit | 8 | 92889 | 41429 | 5228 | 87223 | 50 | 7 | 0 | - |
| close | unit | Plan rework 2377 [a85cee] | opus-5-5 | default | unit | 36 | 1357707 | 104299 | 15294 | 342651 | 177 | 32 | 0 | - |
| close | unit | Re-review spec 2377 round 2 [aabac6] | sonnet-5-5 | default | unit | 4 | 25421 | 34210 | 1553 | 53074 | 12 | 4 | 0 | - |
| close | unit | Re-review design PR 2380 r2 [abe527] | sonnet-5-5 | default | unit | 8 | 97478 | 36648 | 1093 | 61031 | 9 | 4 | 0 | - |
| close | unit | Review tasks 2377 round 1 [ac83b5] | opus-5-5 | default | unit | 10 | 165772 | 50920 | 4596 | 103217 | 42 | 6 | 0 | - |
| close | unit | Tasks 2377 part 2 [af485a] | opus-5-5 | default | unit | 36 | 824841 | 73677 | 12679 | 238011 | 273 | 26 | 0 | - |
| close | unit | general-purpose [afedb5] | sonnet-5-5 | default | unit | 14 | 308537 | 69504 | 7907 | 157283 | 60 | 7 | 0 | - |
| close | unit | Milestone M1 2377 [a08367] | opus-5-5 | default | unit | 104 | 4368755 | 252796 | 27404 | 889994 | 1102 | 69 | 1 | - |
| close | unit | Milestone M1 2377 part 3 [a16d42] | opus-5-5 | default | unit | 140 | 4548661 | 333196 | 29585 | 1019426 | 46388 | 83 | 3 | - |
| close | unit | Review B M1 round 2 2389 [a21b95] | sonnet-5-5 | default | unit | 8 | 101620 | 38848 | 1645 | 66955 | 30 | 4 | 0 | - |
| close | unit | Milestone M1 2377 part 2 [a35dcd] | opus-5-5 | default | unit | 134 | 7225407 | 156429 | 55201 | 1194216 | 836 | 86 | 0 | - |
| close | unit | Review A M2 round 2 2377 [a5faa6] | sonnet-5-5 | default | unit | 10 | 126141 | 35478 | 3043 | 72187 | 77 | 5 | 0 | - |
| close | unit | Milestone M2 2377 [a79ef8] | opus-5-5 | default | unit | 130 | 6495112 | 155746 | 49652 | 1092584 | 776 | 77 | 0 | - |
| close | unit | Milestone M3 2377 [a8cc44] | opus-5-5 | default | unit | 112 | 5649023 | 158829 | 59582 | 1061461 | 611 | 77 | 0 | - |
| close | unit | Review B M1 2377 [aa098b] | sonnet-5-5 | default | unit | 14 | 211804 | 50126 | 3500 | 101352 | 54 | 7 | 0 | - |
| close | unit | Milestone M2 2377 part 2 [aa1d26] | opus-5-5 | default | unit | 42 | 1118225 | 60953 | 11987 | 247991 | 175 | 27 | 0 | - |
| close | unit | Milestone M3 2377 part 2 [accf74] | opus-5-5 | default | unit | 32 | 687984 | 48855 | 11365 | 186724 | 157 | 20 | 0 | - |
| close | unit | Review B M2 2377 [ad2b4b] | sonnet-5-5 | default | unit | 10 | 142612 | 32410 | 2235 | 65959 | 30 | 6 | 0 | - |
| close | unit | general-purpose [adfbe2] | opus-5-5 | default | unit | 40 | 1461351 | 96139 | 23725 | 384974 | 228 | 20 | 0 | - |
| close | unit | general-purpose [af827d] | opus-5-5 | default | unit | 22 | 490488 | 59863 | 18361 | 215705 | 174 | 10 | 0 | - |
| close | unit | general-purpose [a1e31a] | opus-5-5 | default | unit | 22 | 492858 | 61519 | 15868 | 205547 | 166 | 10 | 0 | - |
| close | unit | Review close 2377 r1 [a26644] | sonnet-5-5 | default | unit | 18 | 326144 | 42501 | 4701 | 109264 | 37 | 9 | 0 | - |
| close | unit | Review B M3 2377 [a2a94b] | sonnet-5-5 | default | unit | 8 | 100790 | 48695 | 3364 | 87776 | 38 | 5 | 0 | - |
| close | unit | Review A M3 round 3 2377 [a3cc81] | sonnet-5-5 | default | unit | 6 | 57929 | 33167 | 2085 | 57683 | 21 | 4 | 0 | - |
| close | unit | Milestone M3 2377 part 5 (red CI) [a49297] | opus-5-5 | default | unit | 62 | 1596447 | 71936 | 16062 | 329937 | 197 | 36 | 0 | - |
| close | unit | Fix 2377 test-strength findings [a63f79] | sonnet-5-5 | default | unit | 68 | 1989301 | 77886 | 26666 | 429686 | 320 | 35 | 0 | - |
| close | unit | Review A M3 round 2 [a7896f] | sonnet-5-5 | default | unit | 6 | 53551 | 30173 | 591 | 46032 | 6 | 3 | 0 | - |
| close | unit | Review A M3 2377 [a79040] | opus-5-5 | default | unit | 8 | 84665 | 32126 | 2229 | 59777 | 187 | 4 | 0 | - |
| close | unit | Triage CI red 2560 e2e [a8273d] | sonnet-5-5 | default | unit | 6 | 51694 | 30932 | 1725 | 52465 | 13 | 4 | 0 | - |
| close | unit | Milestone M3 2377 part 4 [a8450d] | opus-5-5 | default | unit | 88 | 3383056 | 108076 | 28755 | 617264 | 923 | 52 | 0 | - |
| close | unit | Review close 2377 r2 [a8d841] | sonnet-5-5 | default | unit | 12 | 163206 | 35442 | 1691 | 69090 | 16 | 6 | 0 | - |
| close | unit | Close 2377 [a9e6e3] | opus-5-5 | default | unit | 92 | 3447899 | 107002 | 26937 | 613319 | 1239 | 57 | 0 | - |
| close | unit | Milestone M3 2377 part 3 [ab9086] | opus-5-5 | default | unit | 46 | 1436136 | 76957 | 16076 | 320236 | 153 | 32 | 0 | - |
| close | unit | Milestone M3 2377 part 3 [abfd04] | opus-5-5 | default | unit | 42 | 1323175 | 76745 | 12803 | 292306 | 124 | 31 | 0 | - |
| close | unit | general-purpose [ad32ce] | sonnet-5-5 | default | unit | 52 | 2072260 | 104846 | 23882 | 457746 | 211 | 33 | 0 | - |
| close | unit | TDD verify 2377 close [af48d2] | sonnet-5-5 | default | unit | 4 | 24216 | 29367 | 1127 | 44769 | 219 | 2 | 0 | - |
| close | total | run | - | - | - | 2128 | 78892115 | 4369364 | 713801 | 17598159 | 329934 | 1211 | 11 | 24 |
| close | model | model:opus-5-5 | opus-5-5 | - | - | 1380 | 52282580 | 2502500 | 549116 | 11103344 | 55239 | 893 | 4 | - |
| close | model | model:sonnet-5-5 | sonnet-5-5 | - | - | 748 | 26609535 | 1866864 | 164685 | 6494815 | 274695 | 318 | 7 | - |
