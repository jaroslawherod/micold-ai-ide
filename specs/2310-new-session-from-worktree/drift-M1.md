# Plan drift, M1 (2310)

Tasks name paths relative to `apps/client/` (plan.md: "all paths under apps/client/"), so `plan-drift.sh` lists every `apps/client/...` file as UNPLANNED and the docs/catalog paths as MISSING: a path-prefix artefact, not drift. Every changed file is one a task names, except the spec's own `tasks.md` ticks, this file, and four source files below that no task names.

Paths the diff touches that no task names, and why:

- `src/components/useMenuOverlay.ts` (new): the shared open / overlay-push / refocus hook. Review A round 1 (F5) found the same block in ChoiceChip, OverflowMenu and the new SelectField, and that the copy carried the Bypass re-pick and refocus bugs (A-F4); CLAUDE.md's duplication rule says extract it. It is used by `ChoiceChip.tsx`, `OverflowMenu.tsx` and `SelectField.tsx`.
- `src/components/ChoiceChip.tsx` and `src/components/OverflowMenu.tsx`: reduced to call the hook. The OverflowMenu refactor is kept (not reverted) because it removes the third copy of the duplicated block; behaviour is pinned by the existing `OverflowMenu.test.tsx` and `ChoiceChip.test.tsx` plus the new refocus cases in `tests/components/useMenuOverlay.test.tsx`.
- `src/platform/dialogStack.ts`: a `depth()` export the hook uses to tell that a pick pushed an overlay (A-F4: do not steal focus from the Bypass confirmation).

Paths a task of M1 names that the diff does not touch, and why:

- `tests/projects/promptPrefill.test.tsx`, `tests/projects/issues.test.tsx`, `tests/shell/AppShell.test.tsx` (T017): these open the dialog with a `locationId` (it opens on Details, no Next) or only check that it opens; they pass unchanged. `tests/session/dialogsEscape.test.tsx` and `tests/projects/projects.test.tsx` needed edits and have them.
- `e2e/transcript-state.spec.ts`, `e2e/phone.spec.ts`, `e2e/worktree-session.spec.ts`, `e2e/shortcuts.spec.ts`, `e2e/md3.spec.ts`, `e2e/terminal.spec.ts` (T018): they open the dialog on a new worktree (Details) or only look at the Picker list, which M1 keeps; they pass unchanged against the mock. Their Picker assertions (checked radio) change in M2 (T026).
- Cloud run: `e2e/stack/*` edited but not run (cannot run in cloud).
