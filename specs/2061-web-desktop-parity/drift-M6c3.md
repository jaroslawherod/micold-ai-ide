# Plan drift, M6c3

The design (plan.md *M6c3 design*) replaces the T260 wording "no daemon wire change": the web's own
session start carried no prompt and the client cannot tell when a terminal CLI is ready, so
`SessionCreate.first_prompt` was added (`PROTOCOL_VERSION` 101 → 102). Raw events and the spawn tree
build need no daemon wire change and moved to M6c3b (T266) and M6c3c (T268).

## Unplanned paths

- `plan-drift.sh` does not match `ts`/`tsx`; all named by T260: `packages/protocol/src/api.ts`, `packages/protocol/src/real/RealOrchestratorApi.ts`, `packages/protocol/src/mock/index.ts` (also `MOCK_PROTOCOL_VERSION`), `packages/protocol/src/generated/client-api.ts` (regenerated), `packages/protocol/tests/api.test.ts` (stub gains the method), `packages/protocol/tests/real/promptPrefill.test.ts`, `apps/client/src/features/projects/NewWorktreeDialog.tsx`, `apps/client/src/features/session/NewSessionDialog.tsx`, `apps/client/src/features/sidebar/Sidebar.tsx`, `apps/client/tests/projects/promptPrefill.test.tsx`.
- The version bump touches the pins `crates/micold-core/tests/protocol_roundtrip.rs` and `crates/micold-core/tests/schema_hash.rs`, and every `ClientMsg::SessionCreate` literal in tests gains `first_prompt: None` (`crates/micold-core/tests/structured_wire.rs`, `crates/micold-daemon/tests/one_session_per_worktree.rs`, `crates/micold-daemon/tests/structured_permission_mode.rs`, `crates/micold-daemon/tests/structured_resume.rs`, `crates/micold-daemon/tests/structured_session.rs`, `crates/micold-daemon/tests/ssh_real/ssh_real_concurrent.rs`, `crates/micold-daemon/tests/ssh_real/ssh_real_endtoend.rs`, `crates/micold-daemon/tests/ssh_real/ssh_real_mismatch.rs`, `crates/micold-daemon/tests/ssh_real/ssh_real_reconnect.rs`).
- `crates/micold-daemon/src/ops.rs`: `prompt_facts` now starts from the shared `WorktreeFacts::for_worktree`.
