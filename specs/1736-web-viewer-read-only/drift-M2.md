# Plan drift — M2 (T016–T024)

Paths `scripts/autopilot/plan-drift.sh specs/1736-web-viewer-read-only M2` reports, each with its reason.

## UNPLANNED (changed, named by no M2 task line)

The script's extension list has no `ts`/`tsx`/`json`, so it matches none of the client paths below
even where a task line names them. Each is listed with the task that names or needs it.

| Path | Reason |
|---|---|
| `packages/protocol/src/api.ts` | T020 (`CallerRole`, `caller`, `mayChange`); also exports `callerRoleOf`, the one mapping of a wire role string to `CallerRole` that `RealOrchestratorApi` uses |
| `packages/protocol/src/real/RealOrchestratorApi.ts` | T020; review A M2 F1 also resets the role on sign-out and stop (FR-002) |
| `packages/protocol/src/mock/index.ts` | T021 |
| `packages/protocol/tests/api.test.ts` | T020 (`caller` on the hand-built literal) |
| `packages/protocol/tests/mock.test.ts` | T017 |
| `packages/protocol/tests/real/caller.test.ts` | T016 |
| `apps/client/src/api/useMayChange.ts` | T022 |
| `apps/client/src/components/WhenMayChange.tsx`, `ReadOnlyNotice.tsx` | T022 |
| `apps/client/src/i18n/en.json`, `pl.json` | T022: the notice's `readOnly.terminal` string, through the client's i18n |
| `apps/client/src/features/transcript/TranscriptView.tsx`, `PermissionCard.tsx` | T023 |
| `apps/client/src/features/session/SessionContent.tsx`, `TerminalPanes.tsx` | T023 |
| `apps/client/src/features/session/ConfirmationHost.tsx`, `apps/client/tests/session/ConfirmationHost.test.tsx` | Review A M2 F2: the agent confirmation's Allow/Deny is an FR-004 control (`answer_confirmation` is a write) no task named; gated with `WhenMayChange` |
| `apps/client/tests/transcript/readOnly.test.tsx` | T018 |
| `apps/client/e2e/stack/viewer.spec.ts` | T019 |
| `docs/user-guide/web-client.md`, `orchestrator-mode.md` | T024 |

## MISSING (planned, not touched)

| Path | Reason |
|---|---|
| `ws_viewer.rs` | M1's test; T019 only says the refusal stays covered there |

## Full paths the script reports (close unit)

The tables above name these by basename or in a group; the script matches the full path.

- `apps/client/src/components/ReadOnlyNotice.tsx`: T022.
- `apps/client/src/features/session/TerminalPanes.tsx`: T023 (terminal pane shows the read-only notice).
- `apps/client/src/features/transcript/PermissionCard.tsx`: T023 (no Allow/Deny for a viewer).
- `apps/client/src/i18n/pl.json`: T022 (the `readOnly.terminal` string).
