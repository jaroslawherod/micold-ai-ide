# Drift of M1 from its task list

Changed, and `plan-drift.sh` finds no task that names it. The first rows are named in a task, but in a short form (`{en,pl}.json`, a bare file name) that the script does not read.

| Path | Why |
|---|---|
| `apps/client/{src,tests,e2e}` files, `packages/protocol/src/generated/client-api.ts`, `crates/micold-core/src/platform/client_api/{messages,worker_tuning}.rs`, `crates/micold-orchestrator/migrations/*/0043_memory_request.sql`, `crates/micold-orchestrator/tests/fixtures/orchestrator/*/v0043.sql`, `packages/protocol/src/mock/index.ts` | T015, T016, T023, T026 to T028 |
| `apps/client/tests/features/coordination/questionNotifier.test.tsx` | asserted the title of a proposal for memory, which is "memory limit" now (T028) |
| `packages/protocol/schema/client-api.schema.json` | made by `scripts/dev/api-types.sh` (T023) |
| `packages/protocol/tests/workerTuning.test.ts` | holds the mock of T028: the request follows, is cut and changes an open proposal |
| `crates/micold-orchestrator/src/coordination/worker_resize.rs` | says which size the project confirmed, now also for the request (T011, T021) |
| `crates/micold-orchestrator/src/platform/runtime.rs`, `crates/micold-orchestrator/tests/{crd_provisioner,pod_home,provisioned_store,provisioning_edit,provisioning_failure,provisioning_pod,provisioning_secret_scan,provisioning_stop_remove,provisioning_supervisor,provisioning_version}.rs`, `crates/micold-orchestrator/tests/orchestrator/upkeep.rs` | the new field `memory_limit_bytes: None` of a literal (T003) |
| `crates/micold-orchestrator/tests/orchestrator/{worker_news,worker_tuning_choice}.rs` | found a setting by its position, which moved by one (T021) |
| `crates/micold-orchestrator/tests/orchestrator/worker_pod_store.rs` | has the tests of the evidence store (T015) |
| `deploy/environments/e2e/tokens.yaml` | its comment said that a template's memory limit must equal its request (T003) |
| `scripts/ci/ci-kube-shards.json`, `scripts/e2e/e2e-kind-workers.sh` | say that the shard `workers2` runs T1 to T8 (T030, T031) |
| `.specify/feature.json` | the feature under work |

Named and not changed: `contracts/interfaces.md` and `quickstart.md` (references), the scripts that T023 and T032 run, and `store_migrations.rs`, which takes the new fixtures by itself.
