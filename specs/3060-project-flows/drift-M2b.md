# Plan drift, M2b

`plan-drift.sh specs/3060-project-flows M2b origin/main` also lists all of M2a, which is on the same branch (drift-M2a.md). What M2b adds and no task of it names:

| Path | Reason |
|---|---|
| `crates/micold-daemon/src/trackers/github_http.rs` | The two minor findings of the third review round of M2a. |
| `orch-tests/worker_pods.rs` in place of `main.rs` | The end-to-end test needs its stand, so it is listed there, as `worker_tuning_e2e.rs` and `flow_start.rs` are. The start of the browser moved there too, for both. |
| `orch-tests/worker_tuning_e2e.rs`, `apps/client/e2e/worker-tuning.spec.ts`, `helpers.ts` | How the page reaches the real orchestrator is shared and not copied; `worker_tuning_e2e.rs` names its spec, because the config has two now. |
| `mise.toml`, `docs/development/client.md` | `client-e2e-real` runs both cases, one after the other: they share a port. |
| `packages/protocol/src/api.ts` | It exports the generated types that the card needs. |
| `apps/client/src/features/coordination/board.ts`, `src/platform/docs.ts`, `src/i18n/{en,pl}.json` | The reasons' texts and the links, where those of the refusal for access are. |
| `apps/client/tests/**` | Unit tests of the card: each reason, both languages. |
| `apps/client/eslint-suppressions.json` | `StartRefusal.tsx` no longer imports Paper's `Text`. |
| `specs/3060-project-flows/design/card.md` | T046: the notes of the milestone. The pictures are not committed. |
