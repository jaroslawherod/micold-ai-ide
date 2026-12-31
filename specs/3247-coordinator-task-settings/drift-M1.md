# Plan drift, M1

`plan-drift.sh` compares full paths; tasks.md abbreviates them, so most lines are artefacts.

| Paths | Reason |
|---|---|
| MISSING `orch/…`, `core/…`, `contracts/…`, `data-model.md` | abbreviations of `crates/micold-orchestrator/…`, `crates/micold-core/…` and the feature's own documents; the files are in the diff or are not to change |
| MISSING `ws_viewer.rs` | unchanged: its test walks every client API kind, so it covers the new ones |
| `crates/micold-{core,orchestrator}/src/{coordination,platform}/**`, `tests/**`, `migrations/**` | the files T001 to T010 name in short form, their tests and fixtures; `platform/{setting_wire,approval_consent}.rs` hold types that platform code may not import from a domain |
| `apps/client/src/**`, `apps/client/tests/**`, `e2e/**` | T011 to T014; `ui/Choice*.tsx` for the Space fix; `e2e` specs moved with the controls to the settings view |
| `packages/protocol/**` | schema, generated types, client and mock of the API of T008 |
| `.specify/feature.json` | points at the feature being built |
