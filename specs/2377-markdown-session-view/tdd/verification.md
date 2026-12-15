---
feature: 2377-markdown-session-view
verdict: FAIL
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md # rubric graded against
verified_at: 77c90c7d2 # short SHA audited
behaviors: 10 # cycle-log entries; there is no tdd/test-list.md
proven: 0
likely: 7
test_after: 3
no_test: 0
high_smells: 1 # a surviving deliberate mutant inside a DONE behavior (FR-005), no HIGH smell in the files read
criteria_total: 17 # US1 x5, US2 x4, US3 x6, US4 x2 acceptance scenarios; FR/SC mapped below
criteria_covered: 17
mutation_score: unmeasured # no mutation tool for the TS client; 8 deliberate mutants, 6 caught, 1 survived, 1 equivalent
mutants_survived: 2 # 1 real (safeLinkTarget control check), 1 equivalent (React.memo on Markdown)
suite: 315 passed, 0 failed, about 24s (9 markdown/openLink files at 768 MB heap, Markdown.test.tsx alone at 2 GB); e2e not run
---

# TDD Verification: Full markdown in the structured session view

**Verdict: FAIL.** A deliberate mutant that drops the control-character check of `safeLinkTarget`
(FR-005) survives the whole suite, and the SC-005 timing tests were written after the code they
measure. This audit ran in a fresh context and re-read every file it cites.

Two preconditions are weak, and the verdict is read against them. There is no `tdd/test-list.md` (the
rubric lists that as `BLOCKED`; the audit ran against `spec.md` and `tasks.md` as the skill allows), and
`.specify/memory/tdd-profile.md` describes only the Rust stack, so the four repository-relative smells
(`Redundant test`, `Foreign style`, `Bypassed test utility`, `Framework under test`) could not be graded
for these TypeScript tests. Also, `FEATURE_DIR` was given by the caller: spec-kit's resolver returned
`specs/2383-daemon-memory-pressure` (from `.specify/feature.json`), which is not this branch's feature.

## Test-first evidence

Behaviors are the cycle log's entries. Every feature commit changes test and source files together
(`84bb6e24a`, `4c002b971`, `b20e885c5`, `7ab4cdad4`, `a55a740b4`), so history cannot show the order;
`PROVEN` is out of reach and `LIKELY` is the ceiling.

| Behavior | Class | Evidence |
| -------- | ----- | -------- |
| Link policy and lexing (T004-T007) | LIKELY | red recorded (10 failed); `84bb6e24a` adds test and source together |
| openExternalLink (T008-T009) | LIKELY | red recorded (3 failed); same commit as its source |
| Renderer (T003, T010-T016) | LIKELY | red recorded (31 failed); `4c002b971` together |
| Safety, links, images (T017-T023) | LIKELY | red recorded (4 failed); the hostile-corpus cases passed first, as tasks.md allows (mutation red promised, none recorded) |
| Code block copy and highlighting (T026-T034) | LIKELY | red recorded (46 failed); `b20e885c5` together |
| Review A M1 fixes (keyboard links, decoded destinations, badge images, alt text) | TEST_AFTER | `0112be3f2` has no cycle-log entry and no red |
| Review A M2 fixes (highlighter throw, copy outcome, `isFenceClosed` closers) | TEST_AFTER | log lists tests added, records no red; `7ab4cdad4` together |
| Streaming and reuse (T035-T043, T046), Review A M3 F1 | LIKELY | reds recorded per file (F1: Expected "~", Received ""); `a55a740b4`, `fe18e3a5b` together |
| SC-005 steady-state timing (T042) | TEST_AFTER | log: "written after the code they measure, so they passed on their first run (characterization, not test-first)"; no mutation red |

Counts: 7 LIKELY, 3 TEST_AFTER.

Existing tests: no weakened test found. Removed lines in `tests/` across the range are an import line and
a header comment (`lex.test.ts`), the `PaperProvider` theme line (`renderWithApi.tsx`, now built once)
and two imports (`openLink.test.ts`, `TranscriptView.test.tsx`). The three kept TranscriptView markdown
cases are unchanged. No jest/config exclusion or threshold change; `jest.config.js` only adds
`marked|lowlight|devlop` to the transform allow-list.

`tasks.md`: T044 and T045 are unticked and say the close unit does them; every other box is ticked and
backed by a cycle-log entry. No behavioral task is ticked without evidence or left unticked with it done.

## Findings

| #   | Severity | Finding | Evidence |
| --- | -------- | ------- | -------- |
| 1   | HIGH | Mutant survives: removing `CONTROL.test(target) ||` from `safeLinkTarget` leaves 47 of 47 link and safety tests green. Every case in `linkPolicy.test.ts` puts the control character before or inside the scheme, which `SAFE` already rejects, so no test pins "any control character rejects" (research R5, FR-005) for `https://e.x/\u0001a` or `mailto:a@b.c\u0000`. | `src/components/markdown/linkPolicy.ts:12`; `tests/markdown/linkPolicy.test.ts:33-34` |
| 2   | HIGH | SC-005 tests are test-after: `perf.test.tsx` and `perfLarge.test.tsx` passed on first run and no mutation red was recorded (T042's own rule for characterization tests). A `FAIL` condition (`TEST_AFTER`). | `cycle-log.md:106-108`; `tests/markdown/perf.test.tsx:19` |
| 3   | MED | Review A fixes of M1 and M2 have no recorded red (`0112be3f2`, `7ab4cdad4`). | `cycle-log.md:83-89`; no M1 review entry |
| 4   | MED | Mutant survives, judged equivalent for observable output: dropping `React.memo` on `Markdown` leaves `reuse.test.tsx` green, because `useMemo([source])` and the memo `Block` still stop lexing and block rendering. But tasks.md line 20 names exactly this mutation as T041's red proof, so that proof does not hold; either the task text or the test is wrong. | `src/components/markdown/Markdown.tsx:47`; `tests/markdown/reuse.test.tsx:42-51`; `tasks.md:20` |
| 5   | MED | Implementation coupled: FR-008/FR-009 are asserted through spies on the internal `blocks.renderBlock` and `lex.lexSafely` (call arguments, `call[3]` is the block index), not on what the user sees (a node surviving the update). A refactor that keeps the behavior but renames or inlines either function fails these tests. | `tests/markdown/streaming.test.tsx:29,36-39`; `tests/markdown/reuse.test.tsx:32-39` |
| 6   | MED | Non-deterministic: SC-005 asserts a wall-clock ratio (`performance.now()`, median of 5, `<= 1.2`). The log records the first version failing reproducibly and the task says a non-reproducing failure is "noise" to keep. Not run in this audit. | `tests/support/updateCost.tsx:45-47`; `tasks.md:167` |
| 7   | MED | `Markdown.test.tsx` crashes ("Jest worker ran out of memory") at the 768 MB heap the log uses for the M3 files; it passes at 2 GB. The 300 KB case needs its own file, as `perfLarge` has. | `tests/markdown/Markdown.test.tsx` (300 KB case); `/tmp/tdd2377-suite.log` |
| 8   | MED | Sleepy test: a fixed 300 ms wait before asserting no image request. | `e2e/markdown.spec.ts:44` |
| 9   | MED | Conditional skip in the committed state: the `Copied.` case is skipped off Chromium (`test.skip(browserName !== "chromium")`); the "some feedback on every engine" case compensates but asserts an either-or regex (`Copied.` or the failure text), so it passes on both outcomes. | `e2e/markdown.spec.ts:55,73-79` |
| 10  | MED | None of the 8 e2e cases ran here (browsers cannot start on this host); T019, T028, T046 evidence exists only as CI's client-e2e job, which this audit did not read. | `cycle-log.md:48,73,109` |
| 11  | LOW | Eager test: the SC-003 case folds block-stability and fence-visibility into one test and two accumulators. Missing blank line between two `it` blocks. | `tests/markdown/streaming.test.tsx:74-91,157` |
| 12  | MED | The profile holds no TypeScript stack (commands, exemplar, helpers), so the repository-relative smells cannot be graded for `apps/client/tests`. | `.specify/memory/tdd-profile.md` |

No assertion-free, tautological, re-implemented-expectation, doubled-subject, vacuous or self-approving
snapshot test was found in the files read (`streaming`, `reuse`, `perf`, `perfLarge`, `updateCost`,
`lex`, the e2e spec). `Markdown.test.tsx`, `safety.test.tsx`, `CodeBlock.test.tsx`, `highlight.test.ts`
and `linkPolicy.test.ts` were exercised by the mutants and run, but not read line by line.

## Mutation results

No mutation tool covers `apps/client` (the profile's `mutants-diff` is Rust). Deliberate mutants, one at
a time, each restored with `git checkout -- <file>` and checked clean (`git status`: only the unrelated
`autopilot.md` change, which predates this audit). 8 mutants over 7 behaviors; not exhaustive.

| Mutant | Behavior | Survived | Judgment |
| ------ | -------- | -------- | -------- |
| `lex.ts` `trimStreamingTail`: `run.length < 3` to `<= 3` | streaming tail (T035) | No (2 failed) | caught |
| `lex.ts` `isFenceClosed`: `>=` to `>` | closed fence (T026) | No (4 failed) | caught |
| `linkPolicy.ts:12` drop `CONTROL.test(target) \|\|` | FR-005 link policy (T004) | **Yes** (47 passed) | finding 1, real gap |
| `Markdown.tsx` drop `a.refs === b.refs &&` in the `Block` comparator | reference links (T036) | No (1 failed) | caught |
| `Markdown.tsx` `lexSafely(source)` without `trimStreamingTail`/`final` | streaming outcome, F1 | No (1 failed) | caught |
| `inline.tsx` `isPartialDestination` always false | US3 scenario 4 (T038) | No (4 failed) | caught |
| `Markdown.tsx` comparator `blockKey(a)===blockKey(b)` to `a.token === b.token` | FR-008, SC-004 | No (1 failed) | caught |
| `Markdown.tsx` drop `React.memo` on `Markdown` | FR-009 (T041) | Yes (3 passed) | equivalent for output, finding 4 |

Coverage: not run (the profile's coverage command is Rust-only).

## Traceability

There is no test list, so the map is built from `tasks.md`'s test tasks and the files' own headers.

| Criterion | Tests | End to end |
| --------- | ----- | ---------- |
| US1-1..3, SC-001, FR-001/002 | `Markdown.test.tsx` (T010), `lex.test.ts` | Component through the real `Markdown`; no e2e |
| US1-4, FR-003, FR-011 | `Markdown.test.tsx` (T011), `noColourLiterals.test.ts` | Component |
| US1-5, FR-010, FR-014 | `TranscriptView.test.tsx` (T012, T013) | Component through `TranscriptView` and the permission card |
| US2-1..4, FR-004..006, SC-002 | `safety.test.tsx` (12-input corpus, user path), `linkPolicy.test.ts`, `openLink.test.ts`, e2e T019 | Yes (e2e, unrun here); control-character rule has a gap (finding 1) |
| FR-012, FR-013, SC-007 | `CodeBlock.test.tsx`, `highlight.test.ts`, `reuse.test.tsx`, e2e T028 | Yes (e2e, unrun here) |
| US3-1..6, FR-007, FR-008, SC-003 | `streaming.test.tsx`, `lex.test.ts` fuzz case, e2e T046 | Yes for the last-chunk state only (e2e, unrun here) |
| US4-1..2, FR-009, SC-004 | `reuse.test.tsx` | Component |
| SC-005 | `perf.test.tsx`, `perfLarge.test.tsx` | Component, timing, unrun here, test-after |
| SC-006, FR-015 | the three kept `TranscriptView` cases | Component |

Untested criteria: none found. Tests tracing to nothing: none found. The e2e column rests on CI, not
on anything run here.

## What was not audited

- The e2e specs (8 cases, 3 engines): no browser starts on this host; CI's result was not read.
- `perf.test.tsx` and `perfLarge.test.tsx` were read but not run (timing, heavy); SC-005's ratio is unverified here.
- The rest of the 17 jest files under `tests/markdown`, `tests/transcript`, `tests/platform`, `tests/i18n`, `tests/components`: the run covered `tests/markdown` (all but perf) and `openLink`; `TranscriptView.test.tsx` and `noColourLiterals.test.ts` were not run.
- `Markdown.test.tsx`, `safety.test.tsx`, `CodeBlock.test.tsx`, `highlight.test.ts`: smell pass limited to mutant outcomes and the cycle log.
- Mutation: 8 hand-picked mutants in 4 source files; `blocks.tsx`, `CodeBlock.tsx`, `highlight.ts`, `useCopyOutcome.ts` were not mutated.
- Coverage: unavailable for this stack. Full-workspace suite and the Rust crates: unrelated to this feature, not run.
- The four repository-relative smells, for the reason in finding 12.
- Git order for M1 and M2 was read from the merged commits on `main`; squashing there hides the original order.
