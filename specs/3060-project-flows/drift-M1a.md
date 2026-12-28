# Plan drift, M1a

`plan-drift.sh specs/3060-project-flows M1a`.

`UNPLANNED`, files that the check finds in no task:

| Path | Reason |
|---|---|
| `.gitattributes`, `packaging/orchestrator/Dockerfile`, `packaging/sandbox/Containerfile` | T011, T006 and T007 name them; the check does not read a name without a suffix, or `Dockerfile` and `Containerfile`. |
| `.specify/feature.json` | spec-kit's pointer to the feature directory, written by its skills. |
| `flow/seed.sh` | T006 and T007: the seed layout is written once, because the two images are built from two contexts (D30). |
| `crates/micold-e2e/src/sessions/fake_model.rs`, `crates/micold-e2e/src/sessions/mod.rs` | T004: the server is a module, so that its tests run with the crate's; the binary only reads its arguments. |
| `packaging/sandbox/.gitignore` | T008 says `.gitignore`: the folder has its own, where the copied daemon is already ignored. |
| `scripts/checks/flow-plugin-smoke.py` | T005: the sessions and the checks of the recorded requests, mounted into the image; the shell script starts the containers. |
| `scripts/tests/ci-plan.test.sh`, `scripts/tests/classify-change.test.sh`, `scripts/tests/documentation-set.test.sh` | T011: "the cases in their `scripts/tests/` suites". |
| `deploy/helm/micold/values.yaml` | T006: its comment named the old base of the orchestrator's image. |
| `docs/development/kube-e2e.md` | T009 and T010: the page lists what the job `e2e-images` builds and checks. |
| `crates/micold-core/src/sessions/session_env.rs`, `crates/micold-daemon/tests/session_env.rs`, `docs/user-guide/daemon-configuration.md` | T006 sets `CLAUDE_CODE_PLUGIN_SEED_DIR` in the images, but a session gets only named variables of the daemon's environment, so a person's session never had it (review A, F3). |

`MISSING`, names in a task that are no file to change:

| Path | Reason |
|---|---|
| `.claude/settings.json` | T005: the branch's file inside the smoke run, not this repository's. |
| `micold-fake-github.rs` | T004 names it as the model to follow. |
| `quickstart.md`, `research.md` | T005 cites this feature's own. |
