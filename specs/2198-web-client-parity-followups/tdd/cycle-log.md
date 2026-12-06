# TDD cycle log, #2198

## M1

| Behaviour | Red (before the code) | Green |
|---|---|---|
| Worktree to session flow, 5 e2e tests (`e2e/worktree-session.spec.ts`) | Failed on the pre-change code: default label missing, collapse state lost on remount, ended session left in the address on Back, picked worktree lost (`tdd/logs/red-m1-e2e.txt`) | 5 passed, Chromium mock e2e |
| Review round 1 fixes: default label in the filter, switcher, breadcrumb, Changes title and button, setup notification; stores reset on a lost session | With `src/` stashed, 9 new or changed tests fail (`tdd/logs/red-m1-r1-fixes.txt`): `tree.test.ts` (label found by filter), `matches.test.ts` (given worktree name), `NewSessionDialog.test.tsx` (search "DEFAULT worktree"), `Sidebar.test.tsx` (Changes label), `setupTag.test.tsx` (notification names "default worktree"), `home.test.tsx` x3 (breadcrumb, Changes title, switcher query), `AuthGate.test.tsx` (lost session resets the stores) | Full client Jest 1181 passed; Chromium mock e2e 144 passed after updating selectors that named the default row "main" |
| Review round 2 fix: Setup dialog rows name the default worktree by the label | With `ProjectSetupDialog.tsx` stashed, `setupTag.test.tsx` "names the default worktree by its label in the Setup dialog rows" fails: no element with text "default worktree" (`tdd/logs/red-m1-r2-setup-dialog.txt`) | `setupTag.test.tsx` passes with the fix |

## M2

| Behaviour | Red (before the code) | Green |
|---|---|---|
| Terminal kept across a real `?session=` switch: same xterm element, shown once, typing still works (`e2e/terminal.spec.ts`) | Failed on the pre-change code: the xterm element carried no `data-kept` mark on return, a new terminal was made (`tdd/logs/red-m2-e2e.txt`) | Passed, Chromium mock e2e |
| Needs-update note on a terminal of a needs-update daemon, "Connection lost" for an offline one | Failed on the pre-change code: showed "Connection lost" (`tdd/logs/red-m2-e2e.txt`) | Passed |
| Dialog hit-test (FR-006) and two-transcript isolation guard (FR-007, D4) | Passed before the change, as the plan's Risks expected: no defect found (D10, D4) | Passed |
| Registry, store, refusal mapping, needs-update view, keep-across-unmount (Jest) | New tests written with the code: `tests/terminal/terminalRegistry.test.ts`, `tests/session/keptTerminals.test.ts`, `tests/session/errors.test.ts`, `tests/session/TerminalView.test.tsx` | Full client Jest 1203 passed |

## M4

| Behaviour | Red (before the code) | Green |
|---|---|---|
| CLI exit mid-turn: a note, no subagent running (`e2e/transcript-state.spec.ts`) | Failed: no `transcript-cli-exited` note (`tdd/logs/red-m4-e2e.txt`) | Passed, Chromium mock e2e |
| Background subagent runs past its turn until its second result | Failed: shown "finished" at its launch answer (`tdd/logs/red-m4-e2e.txt`, `tdd/logs/red-m4-jest.txt`) | Passed (e2e and `spawnTree.test.tsx`) |
| Exit note rendered from `cli_exited` (`TranscriptView.test.tsx`) | Failed (`tdd/logs/red-m4-jest.txt`) | Passed |
| First prompt shown once | Passed with the T029 fixture: a regression guard (drift-M4.md, T033) | Passed |
| Rust: `TurnEndedWithoutResult` maps to a `cli_exited` outcome (`content.rs`) | Written with the code | `cargo test -p micold-core client_api::content` passed |
