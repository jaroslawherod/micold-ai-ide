# Plan drift, M1

`plan-drift.sh` (base 14d670d5f^, end 14d670d5f) reports:

- UNPLANNED `migrations/{sqlite,postgres}/0017_units.sql` and `tests/fixtures/orchestrator/{sqlite,postgres}/v0017.sql`: planned. plan.md lists them as a brace group (`migrations/{sqlite,postgres}/0017_units.sql`), tasks T005 and T006 name them; the script does not expand braces.
- MISSING `contracts/unit-store.md`, `data-model.md`: spec artifacts under the feature directory, not in the code diff.
- MISSING `store_migrations.rs`: the existing test file, deliberately unchanged; the new fixtures feed it (T006).

No unrecorded drift.
