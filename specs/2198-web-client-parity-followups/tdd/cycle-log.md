# TDD cycle log, #2198

## M1

| Behaviour | Red (before the code) | Green |
|---|---|---|
| Worktree to session flow, 5 e2e tests (`e2e/worktree-session.spec.ts`) | Failed on the pre-change code: default label missing, collapse state lost on remount, ended session left in the address on Back, picked worktree lost (`tdd/logs/red-m1-e2e.log`) | 5 passed, Chromium mock e2e |
| Review round 1 fixes: default label in the filter, switcher, breadcrumb, Changes title and button, setup notification; stores reset on a lost session | With `src/` stashed, 9 new or changed tests fail (`tdd/logs/red-m1-r1-fixes.log`): `tree.test.ts` (label found by filter), `matches.test.ts` (given worktree name), `NewSessionDialog.test.tsx` (search "DEFAULT worktree"), `Sidebar.test.tsx` (Changes label), `setupTag.test.tsx` (notification names "default worktree"), `home.test.tsx` x3 (breadcrumb, Changes title, switcher query), `AuthGate.test.tsx` (lost session resets the stores) | Full client Jest 1181 passed; Chromium mock e2e 144 passed after updating selectors that named the default row "main" |
| Review round 2 fix: Setup dialog rows name the default worktree by the label | With `ProjectSetupDialog.tsx` stashed, `setupTag.test.tsx` "names the default worktree by its label in the Setup dialog rows" fails: no element with text "default worktree" (`tdd/logs/red-m1-r2-setup-dialog.log`) | `setupTag.test.tsx` passes with the fix |
