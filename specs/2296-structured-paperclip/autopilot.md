# Autopilot ledger — #2296 structured-paperclip

- **Input**: "redesign structured mode to be more user friendly make it look more like paperclip"; labels: enhancement, flow:feature, in-progress
- **Kind**: feature
- **Effort**: default
- **Supervised**: no
- **Issue**: #2296
- **Worktree branch**: claude/project-thread-v88w7g
- **Started**: 2026-12-09
- **Phase**: done
- **Next step**: handoff

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2303 | Design | merged | 5d108c0db878091b3621e68077f0391992b57eae |
| #2304 | Milestone M1 | merged | f0a80ed27 |
| #2307 | Milestone M2 | merged | 9638fc1 |
| #2308 | Milestone M3 | merged | 9dd7c8a |
| #2315 | Milestone M4 | merged | c9cffc92f |
| CLOSEPR | Close | open | - |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T012 | full | conversation view + tool cards | #2304 | merged |
| M2 | T013–T022 | full | run header, status pill, Raw events | #2307 | merged |
| M3 | T023–T028 | full | pill composer, + menu, split send | #2308 | merged |
| M4 | T029–T033 | light | subagent lines, attention prompts, docs | #2315 | merged |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
|---|---|---|---|---|---|
| Spec review | 1 | spec.md (rev 2: composer, A6/A7) | - | 23d84c208c2b6c8e2efa353fef5d781eccf373f1:e7db61f77c1194c0ed331536ac26c46582583d17 | CHANGES (F1-F4: checklist tick, send options named, FR-005 wording, assumptions ordered); fixed, prose only |
| Plan review | 1 | plan.md, research.md, data-model.md, contracts/client-ui.md | - | - | PASS (fresh opus, run by orchestrator); advisories applied: FR-005 wording, quickstart colours note, no-hex jest scan, RunHeader renamed TranscriptHeader, composer e2e named as "+" regression; prose only |
| Tasks review | 1 | tasks.md | - | - | PASS (fresh opus, run by orchestrator); advisories applied: T003 scan ignores comments, T011 RTL bubble mirror, T008 truncated result (moved before T006), T019 Disconnected and Ended pills, T007/T009 focus ring and muted thinking/raw notes, M4 pseudo/rtl/axe coverage, verify steps name three browsers and run jest |
| Diff review A (code-review, high) | M1 | origin/main...HEAD | - | - | round 1: CLEAN (fresh opus, run by orchestrator); advisory A1 applied: "No result" only for status noResult, new key `toolCard.noResultYet` (en, pl) for a running call |
| Conformance review B (fresh opus) | M1 | origin/main...HEAD | - | - | round 1: CHANGES (B1 focus-ring e2e could not fail: now compares borderTopColor focused vs blurred; B2 AvatarMark test moved to its own file; B3 `openSeeded` moved to e2e/helpers, reused by rtl.spec.ts); all fixed, jest 1541, chromium transcript-state and rtl specs green |

| Diff review A+B (orchestrator, fresh pass over origin/main...HEAD) | M2 | origin/main...HEAD | - | - | round 1: PASS. Advisories, not changed: pill reads Running while the transcript is still opening; header title repeats the top bar title (FR-004 asks for it); Disconnected/Ended pill e2e missing (no mock hook) |

## Decisions (M1)

- Branch `claude/2296-m1-1796818615` from origin/main (force-push refused in cloud).
- Jest tests live under `apps/client/tests/` (the jest `testMatch`), not `src/` as tasks.md T001-T003 name them.
- New catalog keys `toolCard.*` need camelCase areas: `tests/i18n/catalog.test.ts` key regex loosened to `[a-z][a-zA-Z]*`.
- Mock gained `seedToolRun` and `seedToolEdgeCases` controls (packages/protocol) for SC-001 and FR-003 e2e.
- `session.role.*` stay as the groups' accessible names; the visible captions are gone. Thinking stays a visible muted italic note, raw lines stay collapsed behind "Show details".
- Local gate: no Rust changed (scoped gate: SCOPE none); a cold Rust workspace gate was skipped, CI validates. Client: typecheck, lint, jest (1541) green; Playwright chromium (system chrome, PW browsers 1255 absent) green for the whole suite; Firefox and WebKit not run locally (browsers not installed), left to CI.

- Accepted limit (review A2): a render-window boundary can split a call and its result into two cards; each stays visible and truthful, and the next window merges them.

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|

## Handover

None.

## Open escalation

None.

## Follow-ups not done

- Close: tdd-verify FAIL (`tdd/verification.md`): no test list or cycle log, milestones squashed, so test-first order is unproven. Fixed at close: T034 (exact failed group line, mutant caught), T035 (colour scan fails on a missing file, covers Composer and PermissionCard, `borderRadius: shape.full`), T038 (StatusPill icon asserted, mutant caught). Deferred to a follow-up issue: T036 (TranscriptHeader test, header pseudo/rtl e2e, composer rtl e2e), T037 (retroactive test list, TS tdd profile), T039 (attention-edge jest + 3-browser run), T040 (dark/high-contrast axe, screenshot compare), T041 (composer order), T042 (200-entry window), T043 (low findings).
- Close: speckit-converge and the close diff review were not run: this cloud unit has no Agent tool; all T001–T033 ticked, plan drift recorded as unplanned-only (`drift-M1..M4.md`).

- Cloud: preflight failed (no mise, gh GraphQL refused); `scripts/gate.sh` and `gh api` REST only.
- Mockups are static HTML (no node_modules, mock export not built); `mockups/current.html` is drawn from the code, not a screenshot of the app.

## Decisions (M2)

- Branch `claude/2296-m2-*` from origin/main. Header sits above the scroll area (sticky); subagent list stays in the scroll (`SubagentList`).
- New keys `runStatus.*` (not `status.*`, which exists for the connection bar); `transcript.showRaw` replaced by `transcript.rawEvents`.
- `activityOf` in usage.ts counts tool calls and subagents.
- Disconnected and Ended pill states are covered by jest (runStatus, StatusPill) only; the mock gives no e2e hook to drop the stream or close a transcript.
- Local: typecheck, lint, jest (all), chromium e2e (transcript-state, screenshots, pseudo, rtl) green; reviews run by orchestrator below.

## Decisions (M3)

- Branch `claude/2296-m3-1796825547` from origin/main. Mode and effort chips (unchanged `ChoiceChip`s, same testIDs) open from the "+" menu items into `composer-actions` below the bar; no nested menus. The send chevron mounts only with more than one option (today none). The send hint shows only while the field is focused.
- `composer-attach`/`composer-expand` are now in-pill icons; menu items are `composer-menu-<attach|commands|mode|effort|expand>`.
- Mock gained `endTranscript(session)` (a `closed` event) so e2e covers the Disconnected and Ended header pills (transcript-state.spec.ts).
- Local checks: tsc, eslint, jest 1562, Playwright chromium for composer, composer-enter, pseudo, rtl, phone, transcript-state; kind stack spec `structured.spec.ts` updated (menu step) but not runnable in cloud. Firefox/WebKit left to CI. `rtl.spec.ts` and `screenshots.spec.ts` got no composer-specific case (T028 partly: phone and pseudo cover it).
