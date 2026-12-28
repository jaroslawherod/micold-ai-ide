# Drift of M2 from its task list

One branch holds M1 and M2 (D23), so `plan-drift.sh` also lists M1's files: see [drift-M1.md](drift-M1.md). It lists the
files that T026 to T031 name by directory or with braces too; those are planned.

Changed, and no task names it:

| Path | Why |
|---|---|
| `apps/client/app/(app)/sessions.tsx` | passes the state to the shell's hooks (T026) |
| `apps/client/src/features/fleet/DaemonSettingsSection.tsx` | what Integrations keeps of it (T029) |
| `apps/client/src/features/sessions/NewSessionDetails.tsx`, `apps/client/src/features/sessions/NewSessionPicker.tsx` | the parts of the New session dialog that show the message (T026) |
| `apps/client/tests/app/index.test.tsx`, `apps/client/tests/features/platform/overview/layout.test.tsx`, `apps/client/tests/features/platform/shell/useShellDrawer.test.tsx`, `apps/client/tests/features/platform/sidebar/components.test.tsx`, `apps/client/tests/features/platform/sidebar/readOnly.test.tsx`, `apps/client/tests/features/sessions/NewSessionDialog.test.tsx`, `apps/client/tests/support/settings.tsx` | asserted the "Start one" texts or named the section |
| `apps/client/e2e/helpers.ts` | the helpers of the removed specs go |
| `packages/protocol/src/mock/index.ts` | T023's states; the controls of the removed specs go |
| `docs/development/ui-design-rules.md` | named the removed Add daemon dialog |
| `crates/micold-core/src/fleet/daemons.rs`, `crates/micold-core/src/platform/daemon_config/mod.rs` | one comment each named the section |

Named, and not changed:

| Path | Why |
|---|---|
| `contracts/client-api.md`, `contracts/ui.md` | read, not changed |
| `apps/client/e2e/rtl.spec.ts`, `apps/client/e2e/desk-bottom.spec.ts` | hold nothing of the section |
| `docs/user-guide/orchestrator-mode.md` | never sent a reader to the section |
| screenshot baselines | CI makes them (`visual-update`); this session has only one browser |
