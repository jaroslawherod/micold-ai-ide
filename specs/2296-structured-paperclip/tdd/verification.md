---
feature: 2296-structured-paperclip
verdict: FAIL
standard: .specify/extensions/tdd/templates/tdd-test-quality-rubric.md # rubric graded against
verified_at: c9cffc92f # short SHA audited (main after M4 merge)
behaviors: 14 # no test-list.md: the 14 acceptance scenarios of spec.md stand in
proven: 0
likely: 0
test_after: 14 # no red recorded anywhere, history squashed: fail closed
no_test: 0
high_smells: 2
criteria_total: 14
criteria_covered: 14 # 12 fully, 2 partly (US4.1, SC-004 themes); see Traceability
mutation_score: 67 # deliberate mutants only, 12 sampled, 8 caught (jest only), no tool (StrykerJS absent)
mutants_survived: 4 # 3 survived all jest, 1 survives jest and is pinned only by unrun Playwright
suite: jest scoped (transcript, components, i18n, protocol) 686 passed, 0 failed, 22s; Playwright not run
---

# TDD Verification: Structured mode, Paperclip-style (#2296)

**Verdict: FAIL.** There is no test list, no cycle log and no red recorded for any behavior, and each milestone landed as one squashed commit, so test-first discipline cannot be shown for anything (every behavior is `TEST_AFTER` by the fail-closed rule). On top of that, two HIGH smells and a surviving mutant inside a shipped behavior (US5 failed-run group line).

Independence: this audit was not run by the session that wrote the tests; every file cited was re-read cold. No subagent was used for the smell pass. Stage failed per the rubric's order: question 1 (tests first), then question 3 (strength) in part. Questions 2 and 4 are mostly satisfied: the tests that exist assert real behavior and every acceptance scenario reaches a test.

Strictly, the rubric lists "feature has no test list" as `BLOCKED`. The audit ran anyway (the command allows it) because the tests and spec were available; the missing list only removes the ordering evidence, which already makes the verdict `FAIL`.

## Test-first evidence

No `tdd/test-list.md` and no `tdd/cycle-log.md` existed. The only recorded process evidence is `autopilot.md` (reviews and local check results, no reds). History: one squashed commit per milestone (`f0a80ed27` M1, `9638fc15a` M2, `9dd7c8a47` M3, `c9cffc92f` M4), each adding tests and source together, so ordering is unverifiable.

| Behavior (acceptance scenario) | Class | Evidence |
| --- | --- | --- |
| US1.1 bubble / avatar / role name | TEST_AFTER | tests and source in `f0a80ed27`, no red logged |
| US1.2 one avatar per assistant run | TEST_AFTER | same |
| US1.3 RTL mirror | TEST_AFTER | same (`e2e/rtl.spec.ts`) |
| US2.1 running, done, failed card | TEST_AFTER | same |
| US2.2 open card, monospace, truncation note | TEST_AFTER | same |
| US2.3 orphan result is a card | TEST_AFTER | same |
| US3.1 sticky header, pill, figures | TEST_AFTER | `9638fc15a` |
| US3.2 "Needs your answer" | TEST_AFTER | same |
| US3.3 disconnected / refused | TEST_AFTER | same |
| US4.1 composer order, hint on focus | TEST_AFTER | `9dd7c8a47` |
| US4.2 Raw events toggle | TEST_AFTER | `9638fc15a` |
| US4.3 chevron hidden with one option | TEST_AFTER | `9dd7c8a47` |
| US5.1 group line, prompts visible folded | TEST_AFTER | `c9cffc92f` |
| US5.2 attention card, same buttons | TEST_AFTER | same |

Where the squash hides ordering, `LIKELY` would need a recorded red; none exists, so none is claimed.

### Tests that already existed

Diff of `f0a80ed27^1..c9cffc92f` over `apps/`, `packages/`: no `.skip`, `.only`, `xit`, `fixme`, `testPathIgnore` or coverage threshold added or lowered. No assertion removed or loosened into a truthiness check. Changes read, each judged:

- `apps/client/tests/transcript/largeTranscript.test.tsx:66,74,77`: expected row counts 40 to 30, 201 to 151, 402 to 302; `spawnTree.test.tsx:180,204`: 4 to 3. Values stay exact. They drop because a call and its result are now one card. Justified, but it changes what "the 200-entry window" draws (FR-011 says the window is unchanged); no test pins that the window still counts 200 underlying entries. Reported as Finding 9, not as weakening.
- `attachments.test.tsx` "shows no header before any usage" inverted to "shows the header ... before any usage": a deliberate behavior change (FR-004), assertions are specific.
- `rawEvents.test.tsx`: `/Raw event/` regexes tightened to the exact string; strengthened.
- `e2e/terminal.spec.ts:166`: the session-id regex lost its `(?=Assistant)` anchor and now matches the mock id shape (Finding 12).
- `tests/i18n/catalog.test.ts:140`: key regex loosened from `[a-z]+` to `[a-z][a-zA-Z]*` to admit `toolCard.*` and `runStatus.*`. A rule loosened to fit new keys; harmless but it widens an existing gate, noted.

`tasks.md` against evidence: every task is `[x]`. Tasks ticked with no matching artifact: see Finding 4.

## Findings

| # | Sev | Finding | Evidence |
| --- | --- | --- | --- |
| 1 | HIGH | No test list, cycle log or red recorded; milestones squashed. No behavior can be classed above `TEST_AFTER`. | `specs/2296-structured-paperclip/` has no `tdd/`; commits `f0a80ed27`, `9638fc15a`, `9dd7c8a47`, `c9cffc92f` |
| 2 | HIGH | Vacuous assertion and surviving mutant. The test named "names a failed and an untyped run" accepts `failed` or `finished`, so it cannot tell a failed run from a finished one. Mutant M9 (`TranscriptView.tsx:176`, `"spawn.state.failed"` replaced by `"spawn.state.finished"`) survived all 136 transcript tests. No e2e covers the failed state. Behavior US5.1 is shipped. Should assert exactly `"subagent · 1 entry · failed"` (and the untyped label). | `apps/client/tests/transcript/TranscriptView.test.tsx:431`, `apps/client/src/features/transcript/TranscriptView.tsx:176` |
| 3 | HIGH | Conditional logic in the test: `if (!fs.existsSync(full)) return;` makes a renamed or moved component pass with zero assertions. Every listed file exists today, so the guard has no use now; it should assert existence. The scan also omits `Composer.tsx` and `PermissionCard.tsx`, which M3 and M4 restyled (FR-009). | `apps/client/tests/components/noColourLiterals.test.ts:26`, list at `:11` |
| 4 | HIGH | Completion claims without evidence (tasks ticked, artifact missing): T015 names `TranscriptHeader.test.tsx`, which does not exist (header covered only indirectly in `attachments.test.tsx:70-93`, `rawEvents.test.tsx`); T022 "pseudo and rtl coverage of the header" has no such test in `e2e/pseudo.spec.ts` or `e2e/rtl.spec.ts`; T028 says rtl and screenshots for the composer but `autopilot.md:90` records that none were added; T011 lists `e2e/long-transcript.spec.ts`, unchanged in the range. | `specs/2296-structured-paperclip/tasks.md:26,33,42,19`; `autopilot.md:90` |
| 5 | MED | Mutant M7 survived: removing the `<AppIcon>` from `StatusPill` leaves 140 tests green, yet the test is titled for "an icon and a word" and FR-009 says status is never colour alone. The word is asserted, the icon is not. | `apps/client/tests/components/StatusPill.test.tsx:9-20`, `apps/client/src/components/StatusPill.tsx:19` |
| 6 | MED | Mutant M10 survived jest: attention edge `borderStartWidth: 4 : 1` replaced by `1`. Only Playwright (`background-subagent.spec.ts:70`, `rtl.spec.ts:155`) pins it; Playwright was not run here, so M10 is unmeasured at e2e level. Jest asserts the attention text only. | `apps/client/src/features/transcript/PermissionCard.tsx:150` |
| 7 | MED | Theme and accessibility criteria (FR-009, SC-004, SC-002) are thinly pinned. `screenshots.spec.ts` writes PNGs to `e2e/screenshots-out/` and compares nothing (only a visibility check each); no high-contrast case; no header or composer shot; axe runs once, in rtl, only on the group line and permission card, light scheme only, not on tool cards, header, pill or composer. | `apps/client/e2e/screenshots.spec.ts:104-131`, `apps/client/e2e/rtl.spec.ts:142-165` |
| 8 | MED | US4.1 / FR-005 layout is not pinned: no test checks the order "+" button, pill, in-pill icons, Send; no test of the pill shape; the one new jest assertion is that `composer-send` sits inside `composer-bar`. `Composer.tsx:329` uses the literal `borderRadius: 999` instead of the `shape.full` token (FR-009). | `apps/client/tests/transcript/composerLayout.test.tsx:56`, `apps/client/src/features/transcript/Composer.tsx:329` |
| 9 | MED | Re-baselined counts (see above): no test pins that the 200-entry window still means 200 underlying entries after cards merge calls and results (FR-011). | `largeTranscript.test.tsx:66,74,77`, `spawnTree.test.tsx:180,204` |
| 10 | LOW | Mutant M5 survived: reordering `SUMMARY_KEYS` (`description` before `command`) passes all 238 tests. Which field summarizes a call with several is unpinned. | `apps/client/src/features/transcript/toolCards.ts:60`, `tests/transcript/toolCards.test.ts:52` |
| 11 | LOW | Loose seed filter joined by `\|\|` (id prefix, prompt text, `Check \d`); passes with the wrong 30 entries if another seed matches. | `packages/protocol/tests/mock.test.ts:202` |
| 12 | LOW | Existing e2e regex now depends on the mock id shape `((?:[a-z]\d+-?)+)`, not on a caption boundary. | `apps/client/e2e/terminal.spec.ts:166` |
| 13 | LOW | `.specify/memory/tdd-profile.md` describes the Rust workspace only (`stacks.rust`); there is no profile for the TypeScript client, so no exemplar or helper list exists for these tests. Graded against sibling tests (`tests/support/renderWithApi`, `tests/support/composerMenu.ts`, RNTL queries by role) instead; no Foreign style or Bypassed utility finding resulted. | `.specify/memory/tdd-profile.md` |

Smell pass, other items checked and clear: no assertion-free test; no `setTimeout` or sleep in the new jest tests; `localeStore` reset in `beforeEach` where locale changes; shared helpers reused (`renderWithApi`, `composerMenu.ts`, `openSeeded`, `pickFromComposerMenu`). `act(async ...)` wrappers are the repo norm. `TranscriptView.test.tsx` is 459 lines with several multi-assertion tests (Assertion roulette risk, not a finding on its own).

Properties: scoped jest is deterministic and fast (22s for 77 suites). e2e determinism not measured.

## Mutation results

No mutation tool in the Node profile and `@stryker-mutator` is not installed; deliberate mutants only. 12 sampled across the highest-risk behaviors (card status, role grouping, run status precedence, send options, usage counts, header, group line, attention card). Each was applied alone, tested against `apps/client/tests/transcript` and `components` (jest only), restored from a byte copy, and `git diff --quiet` confirmed the file clean; the scoped suite was re-run green afterwards (686 passed). Score: 8 of 12 caught (67 %), scope: deliberate sample, not exhaustive, jest only.

| Mutant | Behavior | Survived | Judgment |
| --- | --- | --- | --- |
| M1 `toolCards.ts:31` failed status forced off | US2.1 | No | caught by `toolCards.test.ts` |
| M2 `runStatus.ts:120` `> 0` to `> 1` | US3.2 | No | caught |
| M3 `groups.ts:108` same-role test forced true | US1.2 | No | caught (2 suites) |
| M4 `SplitSendButton.tsx:208` `> 1` to `> 0` | US4.3 | No | caught |
| M5 `toolCards.ts:60` key priority reordered | US2 summary | Yes | real, LOW: Finding 10 |
| M6 `usage.ts:161` tool call count +1 | US3.1 | No | caught |
| M7 `StatusPill.tsx:19` icon removed | US3 / FR-009 | Yes | real, MED: Finding 5 |
| M8 `ToolCard.tsx` truncated notice off | US2.2 | No | caught |
| M9 `TranscriptView.tsx:176` failed state shown as finished | US5.1 | Yes | real, HIGH: Finding 2 |
| M10 `PermissionCard.tsx:150` attention edge 4 to 1 | US5.2 | Yes (jest) | e2e only, unmeasured: Finding 6 |
| M11 `TranscriptHeader.tsx` Raw events switch label removed | US4.2 | No | caught (4 tests) |
| M12 `usage.ts:162` subagent count drops the run itself | US3.1 | No | caught |

Coverage was not run (the profile's `coverage` is Rust `mise run coverage-diff`; no `mise`).

## Traceability

No list `traces` column exists, so tests were traced from the spec by reading.

| Criterion | Tests | End to end |
| --- | --- | --- |
| US1.1 | `TranscriptView.test.tsx` (role names), `AvatarMark.test.tsx`, e2e `transcript-state.spec.ts:53` | Yes |
| US1.2 | `groups.test.ts`, `TranscriptView.test.tsx` "one avatar per run", e2e `transcript-state.spec.ts:53` | Yes |
| US1.3 | `rtl.spec.ts:126,138` | Yes |
| US2.1 | `toolCards.test.ts`, `ToolCard.test.tsx`, `TranscriptView.test.tsx`, e2e edge-case spec | Yes |
| US2.2 | `ToolCard.test.tsx`, e2e card-opens and truncation specs | Yes |
| US2.3 | `toolCards.test.ts`, `TranscriptView.test.tsx`, e2e edge-case spec | Yes |
| US3.1 | `usage.test.ts`, `attachments.test.tsx`, e2e header spec | Yes |
| US3.2 | `runStatus.test.ts`, e2e `transcript-state.spec.ts` pill spec | Yes |
| US3.3 | `runStatus.test.ts`, `StatusPill.test.tsx`, e2e Disconnected/Ended spec (the "existing notice" is not asserted) | Yes |
| US4.1 | `composerLayout.test.tsx`, `composer-enter.spec.ts` hint | Partly: order, pill, tooltips unpinned (Finding 8) |
| US4.2 | `rawEvents.test.tsx`, e2e header spec | Yes |
| US4.3 | `SplitSendButton.test.tsx`, e2e `composer.spec.ts:72` | Yes |
| US5.1 | `TranscriptView.test.tsx` group line, `background-subagent.spec.ts:57` | Yes, but failed state vacuous (Finding 2) |
| US5.2 | `TranscriptView.test.tsx`, `background-subagent.spec.ts`, rtl axe spec | Yes (edge style e2e only, Finding 6) |

Success criteria: SC-001 covered (`transcript-state.spec.ts:53`). SC-003 relies on the unchanged `long-transcript.spec.ts` (not run here). SC-004 partly (Finding 7). SC-006: `catalog.test.ts` plus `pseudo.spec.ts`. Tests tracing to nothing: none found (`noColourLiterals.test.ts` serves FR-009).

## What was not audited

- Playwright e2e (all `apps/client/e2e`, Chromium, Firefox, WebKit) was not run: the audit environment has no installed Playwright browsers. Assertions in those specs were read, not executed. The ledger says Firefox and WebKit were never run locally either.
- Mutation was a 12-mutant sample by hand against jest only, not a tool run; PermissionCard styling, Composer layout and Markdown paths were not mutated.
- Coverage: unavailable (Rust-only profile, no `mise`).
- The full jest suite outside `transcript`, `components`, `i18n` and `packages/protocol/tests` was not run (about 1562 tests per the ledger).
- `e2e/stack/structured.spec.ts` (needs a kind stack), `docs/user-guide/web-client.md`, mockups and i18n catalog content were out of scope.
- Performance (SC-003 budget) and cross-browser layout were not assessed.
- Rust crates: untouched by this feature (FR-012), not audited.
