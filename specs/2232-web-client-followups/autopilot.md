# Autopilot ledger — #2232 web-client-followups

Kept by the `speckit-autopilot` skill. Records what this flow owns and how far it got. `resume`
finds this file by its **Worktree branch** line. Keep it true.

- **Input**: jaro (2026-12-07): "do web client follow ups" (issue #2232; labels: enhancement, flow:feature, effort:low, in-progress)
- **Kind**: feature
- **Effort**: low
- **Supervised**: no
- **Issue**: #2232
- **Worktree branch**: claude/project-thread-npl3k7
- **Started**: 2026-12-07
- **Phase**: done
- **Next step**: handoff

## Pull requests

| PR | Purpose | Status | Merge SHA |
|---|---|---|---|
| #2233 | design (spec, plan, tasks) | merged 2026-12-07 | a601815 |
| #2241 | M1 | merged 2026-12-07 | f82e71f |
| #2242 | M2 | merged | d9fe098 |
| #2243 | M3 | merged | 3a0f280 |
| #2244 | M4 | merged | 8645d4d |

## Milestones

| ID | Tasks | Tier | Deliverable | PR | Status |
|---|---|---|---|---|---|
| M1 | T001–T011 | full | Background subagent ends exited/error | #2241 | merged |
| M2 | T012–T021 | full | Terminal opening input, phone pick, Settings drawer | #2242 | merged |
| M3 | T022–T028 | full | Alt+N/xterm/RTL pins | | merged #2243 (3a0f280) |
| M4 | T029–T036 | full | Test debt, #2206 SC-002 steps | #2244 | merged (8645d4d) |
| Close | — | docs | Close-out, follow-ups recorded | close PR | open |

## Decisions

| # | Phase | Question | Answer | By | Evidence |
|---|---|---|---|---|---|

## Review rounds

| Review | Round | Scope | Head | Snapshot | Verdict |
| --- | --- | --- | --- | --- | --- |
| Spec | 1 | spec.md | 59d286cce5c0 | 59d286cce5c01e2bee17f9da15cab1d38d493a3f:a2265901a0101f6929868c21b5734eb189be5dc2 | CHANGES (F1,F2 MAJOR fixed; F3-F5 MINOR fixed) |
| Spec | 2 | spec.md | 8db0d96dd282d481f0ed9bdcf84bb72611c37fa6 | 8db0d96 | CLEAN (Sonnet; F1,F2 MINOR fixed) |
| Plan | 1 | plan.md, research.md, data-model.md, contracts/client-api.md, quickstart.md | 19095ae | 2eb47b48d58c69fb933e4e5bafae50d8cbe15db6:02662c7f450503681c7c52d99925faed35e350dd | CHANGES (F1 MAJOR fixed in research.md R1, plan M1; F2-F4 MINOR fixed) |
| Plan | 2 | plan.md | cf2c56f4396c90d9b4937aa138563e0547a63603 | 9978fbd7422deb3bb009234c6af901bfa4cdbd76:19095ae191b31b5a41a3167c4e0cbb2e0d78fccb | CLEAN (Sonnet; MINOR folded) |
| Tasks | 1 | tasks.md | c2c994fa504a554ab67e73770f57947d949ede9e | 95e276c169f0bded30af022bf4f21b84638036b4:cf2c56f4396c90d9b4937aa138563e0547a63603 | CHANGES (fixed in c2c994f) |
| Tasks | 2 | tasks.md | 1532583ef3dd97d539d5f800e38b4c2500af1c3a | bfd6de5ef60fbe145b0c958e7ee8d3d40fafd92d:51d42854b75792bca7f8b1cb905f43962473c06f | CLEAN (Sonnet; MINOR folded, prose only) |
| Diff M1 | 1 | a601815..2d1485bd4 | 2d1485bd4 | a601815:2d1485bd4 | CHANGES (Opus; F1 drift-M1.md, F2 tdd/cycle-log.md, F3 shutdown-kill test, F4 spawnTree foreground exit fixed) |
| Diff M1 | 2 | a601815..3af2f00a7 | 3af2f00a7 | a601815:3af2f00a7 | CHANGES (Sonnet; F1-F3 clean; MEDIUM nested-foreground closedFirst fixed + jest) |

## Declined review findings

| Milestone | Review | Finding | Why declined |
|---|---|---|---|
| M1-M4 | analyze | F3 (T014 pin allowed) | Plan R4 decision: if the 390 px e2e passes, FR-004 closes as a pin and is recorded; spec FR-009 covers fixes that exist |

P26-12-07: M1 PR #2241 squash-merged (f82e71f) after Opus r1 + Sonnet r2 diff reviews and a diff-coverage fix (mock cases jest-tested). Next: M2 (T012-T021) in a fresh thread via `/speckit-autopilot resume` on this branch. Merge-on-green approval still stands.

2026-12-07 M1 unit (claude/project-thread-iif936, base a601815 #2233): T001-T011 done and ticked; local gate (scripts/gate.sh) fmt+clippy green, nextest missing: cargo test core+daemon green except 5 env-only (root permission tests, no ssh-keygen); e2e/background-subagent.spec.ts red before the client fix (3/4; scenario 3 is a pin) and green after, on system Chrome (PW_CHROMIUM_CHANNEL=chrome; playwright CDN blocked). Code-review A and Review B not run in the unit (no Agent tool): REVIEW-NEEDED. Next: reviews, then PR.

2026-12-07 M1 round-1 fixes: drift-M1.md (plan-drift clean vs a601815), tdd/cycle-log.md (red at a601815), shutdown-kill test, spawnTree foreground-exit fix + jest. Next: diff review round 2 (Sonnet), then PR.
2026-12-07 M1 round-2 fix: spawnTree closedFirst skips detached runs; jest transcript 109/109, eslint+tsc clean. Next: PR.

2026-12-07 M2 unit (claude/project-thread-flcm6f, base f82e71f #2241): T012-T021 done. US2: mock `holdTerminalOpen`/`releaseTerminalOpen`, pending-input queue (stream.ts `queueInput`/`settleInput`, 64 KiB cap) and `terminal.inputUnsent` (en, pl); e2e terminal-opening red before, green after. US3 (T014/T018): PIN, not a bug: the 390 px e2e (Escape, scrim, Back) passes on main; the pick already lives in `usePickedWorktree` (2198 FR-003), so FR-004 closes as a pin per plan R4 and no src change was made. US5: `useShellDrawer` extracted from index.tsx, Settings passes it to AppShell (modal state local, New session dialog local); e2e settings-drawer, jest SettingsDrawer(+Narrow). Gate (cloud, no mise): client jest 1313/1313, eslint, tsc clean; e2e terminal-opening, phone, drawer, settings, settings-drawer, terminal, sidebar, navigation, worktree-session, shortcuts green on chromium. Reviews (code-review A, Review B) not run in the unit (no Agent tool): REVIEW-NEEDED. M2 review (fresh-context Opus): DONE-WITH-FIXES: refused open now disconnects and drops the held input (typing shows inputRefused); hide and effect cleanup settle pending input with a note; Settings modal drawer uses useSessionHistory("/settings") so Back closes it; e2e Back at 390 px and New session on the picked worktree added.

2026-12-07 M3 unit (claude/project-thread-o61dfo, base d9fe098 #2242): T022-T028 done. T022 (Alt+N, no daemon) and T023 (`?`/Alt+N in xterm) are pins moved from settings-shortcuts.spec.ts into shortcuts.spec.ts / terminal.spec.ts (pass at base; T022 mutation `newSessionShortcut = newSession` fails it). T024 rtl.spec.ts (7 tests) red at base for 6 of 7 (breadcrumb order is a CSS pin). Product bugs found and fixed with tests: react-native-web resolves `start`/`end` from its locale context, so under `dir=rtl` the resize handle sat on the outer edge: `app/_layout.tsx` wraps the tree in `View dir="rtl"` (set after mount); the four `I18nManager.isRTL` defaults now read `src/platform/direction.ts` `isRtl()`; `IconAction` `mirrored` never flipped on web (Paper `direction: "auto"` reads I18nManager): now `isRtl()`. Jest: direction.test.ts, Direction.test.tsx, layout.test.tsx; client jest 1328/1328, eslint, tsc clean; full chromium e2e 197/198: `worktree-session.spec.ts:51` (session ended while its entry was behind) fails identically at base (not M3). Firefox/WebKit not run (cloud). Docs: web-client.md Right-to-left section. Code-review A / Review B not run in the unit (no Agent tool): REVIEW-NEEDED. PR title/body in /tmp/scratchpad/pr-title.md, pr-body.md.

2026-12-07 M4 unit (claude/project-thread-npl3k7, base 3a0f280 #2243): T030 md3.spec waits on each view's root (3x repeat green, 72/72); T031 toBeTruthy -> toBeOnTheScreen in AppShell/sessionHeader/SettingsPage (renamed testIDs settings-page, session-title, sidebar-pane: 4 tests fail); T032 latency.test without wall bound: fake timers, change shown once flushed with 0 timers pending. T035: contracts/e2e.md had no hand-over case; added daemon test `in_auto_routine_calls_raise_no_card_and_a_handed_over_call_raises_one` (stand-in CLI, no account, runs in cargo test). T036: quickstart B step 6 numbered SC-002 steps. M3 follow-ups folded: `useIsRtl` (useSyncExternalStore over dir/lang) replaces render-time isRtl() in TreeView, ResizeHandle, ModalDrawer, NavigationRail, IconAction, _layout; rtl.spec session-back unconditional, tree-key both directions, new e2e "a direction set after the app has rendered mirrors the rail's expand chevron" (red at base, green after). Not done: T029 (old-commit worktree runs, needs two full exports), T033 (fresh reviewer, no Agent tool in unit), T034 (needs CI links). Gate (cloud, no mise): client jest 1330 green, tsc, eslint clean; cargo fmt; clippy/nextest not run. Reviews not run: REVIEW-NEEDED.

## Open escalation

None.

## Follow-ups not done

- T029: DONE 2026-12-09 (jest only; e2e specs not replayed). At 40c0eec1c with M4a's tree.test.ts, TreeView.test.tsx, Sidebar.test.tsx from 4e241b222: 3/3 suites fail, 7/7 Sidebar tests fail, tree and TreeView fail on missing modules. At 4e241b222 with M4b's shortcuts, ResizeHandle, NavigationRail, ShortcutSheet tests from a40d7223b: 4/4 suites fail on missing modules. Red confirmed; verification.md TEST_AFTER rows stay (order of writing is unchanged).
- T033: fresh-reviewer M4a conformance record for #2174 (still open 2026-12-09: needs a subagent review of already-merged code; not run).
- T034: DONE 2026-12-09. The `web client e2e` job installs and runs Chromium, Firefox and WebKit (ci.yml). Green at M4a 4e241b222: https://github.com/jaroslawherod/micold-ai-ide/actions/runs/47625743349/job/146006786641 ; at M4b a40d7223b: https://github.com/jaroslawherod/micold-ai-ide/actions/runs/47631832028/job/146026011840 ; at M3b 40c0eec1c: https://github.com/jaroslawherod/micold-ai-ide/actions/runs/47617569594/job/145981158279
- Close checks not run in cloud: speckit-tdd-verify, speckit-converge, plan-drift.sh per milestone; clippy/nextest locally (CI ran them).
- worktree-session.spec.ts:51 fails identically at base (pre-existing, seen in M3).

P26-12-07: M2 PR #2242 squash-merged (d9fe098) after Opus diff review (4 findings fixed) and CI re-run of two unrelated timing flakes (sidebar latency jest, orchestrator_resume two_clients_each_resume::tls). Next: M3 (T022-T028) in a fresh thread via `/speckit-autopilot resume` on this branch.

P26-12-07: M3 PR #2243 squash-merged (3a0f280) after Opus diff review APPROVE; web e2e hit its 20 min timeout once with no failing test, passed on re-run. Follow-ups: RTL read during render is not reactive (useIsRtl hook), rtl.spec session-back check conditional, tree-key test one direction.

2026-12-07 close unit (claude/project-thread-npl3k7, base 8645d4d #2244): M4 recorded merged. T035 confirmed: PR #2244 CI `build + test` green runs the stand-in hand-over daemon test with no account. T029/T033/T034 moved to Follow-ups. Phase done, next step handoff. Docs/specs-only diff; gate not needed beyond specs.
