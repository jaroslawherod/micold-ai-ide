# Cycle log: 3247

`T` below is `scripts/dev/build-lock.sh cargo test -p micold-core --test main coordination_settings`.

## 1. Resolver and coordinator settings (T001, T002)

- Red: `T` -> `error[E0432]: unresolved import micold_core::coordination::settings` (and `no method named own found for enum AutoFix`).
- Green: `T` -> `test result: ok. 7 passed; 0 failed`.

## 2. Approval per task and preview (T001 `mod approval`, T007)

- Red: `T` -> `error[E0432]: unresolved import micold_core::coordination::settings::approval`.
- Green: `T` -> `test result: ok. 16 passed; 0 failed`.

## 3. API (T008)

- Red: `T` -> `error[E0432]: unresolved imports ...messages::ApprovalChange, ...CoordinatorSettingChange, ...` and `no variant named SetCoordinatorSetting`.
- Green: `T` -> `test result: ok. 23 passed; 0 failed`.
- `mise run api-types` -> schema, TypeScript and vectors written.
- `mise run check` -> failed in `micold-orchestrator` (two matches over `RequestBody`). Both fixed; **not re-run**: free disk fell under 3 GB.
