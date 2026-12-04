# Plan drift, M6c2

The design (plan.md *M6c2 design*) holds. The paths below are named by T255-T258 in prose only, or
are generated.

## Unplanned paths

- `plan-drift.sh` does not match `ts`/`tsx`, so these are recorded here; all are named by T256-T258 in tasks.md: `packages/protocol/src/api.ts`, `packages/protocol/src/real/RealOrchestratorApi.ts`, `packages/protocol/src/mock/index.ts`, `packages/protocol/src/generated/client-api.ts` (regenerated), `packages/protocol/tests/real/planUsage.test.ts`, `packages/protocol/tests/api.test.ts` (the stub API gains the method), `apps/client/src/features/navigation/PlanUsageStatus.tsx`, `apps/client/src/features/navigation/StatusBar.tsx`, `apps/client/tests/navigation/planUsage.test.tsx`.
- `crates/micold-daemon/src/orchestrator/directory.rs` also holds the unit test `plan_usage_keeps_the_current_windows_and_remaps_the_headline` (T255).
