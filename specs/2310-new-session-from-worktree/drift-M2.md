# Plan drift, M2 (2310)

Tasks name paths relative to `apps/client/` (plan.md: "all paths under apps/client/"), so `plan-drift.sh` lists every `apps/client/...` file as UNPLANNED and the docs/catalog paths as MISSING: a path-prefix artefact, not drift.

Paths the diff touches that no task names, and why:

- `src/features/session/NewSessionHost.tsx` and `tests/session/NewSessionHost.test.tsx` (new): T027 says the hosts open `NewWorktreeDialog` from `onNewWorktree`. `index.tsx` and `settings.tsx` needed the same dialog swap and the same return to Details, so the flow lives in one shared host (research R6) rather than two copies (CLAUDE.md duplication rule). The sidebar keeps its own flow.
- `tests/sidebar/Sidebar.test.tsx`: the sidebar's Change / "+ New worktree…" path is covered there (2310 FR-009), a test T027 does not list.
- `e2e/phone.spec.ts`: its radio names changed with the grouped picker (the old flat list's names); cycle-log.md records the run.
- `specs/2310-new-session-from-worktree/data-model.md` and `contracts/client-ui.md`: spec docs updated to the built shape (pinned `sessions?`, `no-usable`, `selectedMatches`, catalog keys).

Task differences from what was built:

- T028 named `session.new.sessionCount`: the existing `session.count` plural is reused instead; `session.new.noUsable` was added (no usable worktree), and `pickerRow` carries `project` and a `withStatus` select. contracts/client-ui.md is updated.
- T029 named `e2e/dialogs.spec.ts`: its location-search test passes unchanged (it asserts the checked location stays listed, which holds); only its stale comment ("listed first") was updated. `e2e/worktree-session.spec.ts` was edited as named.
