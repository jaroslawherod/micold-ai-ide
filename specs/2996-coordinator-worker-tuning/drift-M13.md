# Plan drift, M13

Against `86591e7b4`, the merge of main at the end of M12 (#3086 removed the script-based coordinator, #3083 made one top bar, #3051 and #3070 changed the
kit). Every other path of T094 to T097 is still there.

| Path | Reason |
|---|---|
| `apps/client/e2e/worker-tuning.spec.ts` | T095 names it |
| `apps/client/src/features/coordination/ProposalBody.tsx` | T094 names it by its short path |
| `apps/client/src/features/coordination/SettingText.tsx` | T094: the folded texts that both of its files show |
| `apps/client/src/features/coordination/workerTuning.ts` | T094: the names, values and reasons of the new settings |
| `apps/client/src/features/workspaces/WorkerSettingsGroup.tsx` | T094 names it by its short path |
| `apps/client/src/i18n/{en,pl}.json` | T094: the keys |
| `apps/client/src/ui/FoldToggle.tsx` | T094: a name for screen readers where several of one label are on a page |
| `apps/client/tests/features/coordination/{proposalBody,workerTuning}.test.ts(x)` | T094: its tests |
| `apps/client/tests/features/workspaces/workerSettings.test.tsx` | T094: its tests |
| `packages/protocol/src/{wire,real/RealOrchestratorApi}.ts` | T094: `diffFromWire` is shared, since a proposal in the feed keeps the wire's keys |
| `packages/protocol/src/mock/index.ts`, `packages/protocol/tests/workerTuning.test.ts` | T094, T095: the mock takes a setting that the project had not |
| `crates/micold-core/src/access/credential_shape.rs` | N1 to N3 of review round 2 of M12; A1 and A2 of review round 1 of M13 |
| `crates/micold-core/prompts/coordinator.md`, `crates/micold-core/tests/role_prompt_contract.rs` | T096: `.claude/skills/coordinator/` is not on main any more (#3086, D101) |
| `crates/micold-e2e/tests/workers/tuning.rs` | T097: a constant is shared |
| `scripts/ci/ci-kind-checks.txt`, `scripts/ci/ci-kube-shards.json` | T097: the row and the description of the test; T093 had none |
| `docs/user-guide/{agent-tools,coordinators,kubernetes-install,projects}.md` | T096 names them in one pattern |
| `crates/micold-daemon/src/platform/state.rs` | B3 of review round 1: who only waits for the start-up script (M11) in a removed worktree is not counted |
| `crates/micold-core/src/platform/client_api/messages.rs`, `crates/micold-orchestrator/src/coordination/worker_proposals.rs`, `crates/micold-orchestrator/tests/orchestrator/worker_tuning_proposals.rs`, `packages/protocol/{schema/client-api.schema.json,src/generated/client-api.ts}` | A6 of review round 1: `replaces_removal` tells a replaced removal from the value `default` |
| `scripts/ci/ci-kind-checks.txt` | T097 | found at close: the declaration that every kind test needs |
