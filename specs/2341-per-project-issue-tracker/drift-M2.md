# Plan drift, M2

| Path | Reason |
|---|---|
| `apps/client/src/features/session/errors.ts` | T022's refusal map (named by T022; the drift script matched it by its directory only). |
| `apps/client/tests/projects/issues.test.tsx`, `apps/client/tests/projects/tickets.test.tsx` | T017's tests (named by T017). |
| `apps/client/tests/support/trackerRefusals.ts` | T017: the four codes and their English and Polish texts, shared by both picker tests. |
| `apps/client/tests/i18n/refusal-reasons.test.ts` | T022: its "lists exactly the known reasons" test lists every refusal code, so the four new ones join it. |
| `crates/micold-daemon/src/orchestrator/mod.rs`, `crates/micold-daemon/src/orchestrator/ws.rs` | T019: declare `jira_api` and hand its `JiraReader` to the directory (`ApiOptions.jira`, Jira Cloud by default, `FakeJiraSource` in tests). |
| `crates/micold-e2e/src/fake_github.rs`, `crates/micold-e2e/src/lib.rs` | T013: the fake Jira is served by the fake GitHub's server and logged in its request log; `lib.rs` declares the module. |
| `deploy/helm/micold/ci/local-fakes.yaml`, `scripts/tests/chart-local.test.sh` | T018: the kind stack's orchestrator gets its fake URLs from the chart's CI values, not from `cluster.rs` (as `MICOLD_GITHUB_API_URL` does); the chart test asserts the value is set only with the fakes on. |
| `crates/micold-e2e/src/cluster.rs` (MISSING) | T018 named it, but the orchestrator's env is set by the chart values above; nothing in it needed a change. |
| `contracts/client-api.md` (MISSING) | T020 cites it for the refusal codes; it is read, not changed. |
