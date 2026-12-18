# TDD cycle log: 2344 M1 (T001-T021)

There is no `tdd/test-list.md` for this feature: tasks.md orders each layer test-first (T001-T005
before T006-T013, T015-T016 before T017-T020). Each entry is one layer's cycle, recorded from the
runs as they happened.

## Client API model (T001-T003, T006-T008)

- **Tests**: `client_api::messages::tests::set_model_parses_a_name_or_the_default`,
  `a_sessions_model_is_absent_for_the_default`; `client_api::classify::tests::set_model_takes_the_same_write_access_as_effort_and_mode`
  (+ the `set_model` sample); `client_api::diff::tests::a_model_change_alone_upserts_the_row`.
- **Red** (`cargo test -p micold-core --lib client_api`): compile, `error[E0599]: no variant named SetModel found for enum RequestBody`,
  `error[E0609]: no field model on type Session`. After the declarations (T006, plus the classify arm the match needs):
  `set_model_takes_the_same_write_access…` panicked `set_model is a known request kind`; `kinds_match_the_schema` left/right differ by `"set_model"`.
- **Green**: `"set_model"` in `KINDS` (T007); 74 passed, 0 failed.
- **Notes**: T003 passed on its first run after T006: the diff compares whole rows, so a model change is an upsert with no new code; it guards against a future small-kind shortcut.

## Orchestrator `set_model` (T004, T009, T010)

- **Test**: `crates/micold-daemon/tests/orchestrator/ws_structured.rs` `a_sessions_model_is_set_and_carried_on_its_row`.
- **Red** (`cargo test -p micold-daemon --test orchestrator a_sessions_model`, ws arm dispatching to the trait default):
  `assertion left == right failed: {"code":"refused",…,"reason":"unsupported","type":"error"}`.
- **Green**: `Directory::model()` (ModelName::parse, `invalid_model`, `SetSessionModel` via `operate`) and the row mapping; `a_sessions_` 2 passed.
- **Refactor**: none needed (mirrors `effort()`).

## Protocol `setModel` (T005, T011-T013)

- **Red** (`npx jest --selectProjects protocol wire.test real/transcript.test api.test`): `TypeError: api.setModel is not a function`; wire `Received: undefined`. 2 failed, 321 passed.
- **Green**: `mise run api-types`, `setModel` in api/real/mock, `Session.model` in types/wire; protocol 323 passed; `npm run typecheck` clean.

## Model chip (T015, T017-T020)

- **Tests**: `apps/client/tests/transcript/modelChip.test.tsx` (10 tests), `composerLayout.test.tsx` "shows the model chip first under the bar with no menu opened".
- **Red** (`npx jest tests/transcript/modelChip.test.tsx tests/transcript/composerLayout.test.tsx`): 11 failed, 8 passed — `Unable to find an element with testID: model-chip`.
- **Green**: `SessionChoiceChips.tsx` (chips moved from Composer.tsx, `ModelChip` added), catalog keys, `invalid_model` mapping, `model` prop through SessionContent/TranscriptView/Composer; 19 passed.
- **Notes**: the first-child test checked with a mutant (ModelChip moved after the spacer): `Received: null`, then restored.

## Playwright specs, US3-1 and the 360 px check (T016, T026, M1 follow-ups)

- **Tests**: `e2e/composer.spec.ts` (model-chip under the bar, no menu), `e2e/pseudo.spec.ts` (model-chip label localised), `e2e/stack/structured.spec.ts` "FR-003: the model is switched and the session keeps it" (pick Opus, reload, still Opus), `e2e/phone.spec.ts` "at 360 px the model chip is visible and leaves the prompt field whole", `modelChip.test.tsx` "follows a model changed elsewhere, sending nothing (US3-1, T026)".
- **Red**: not observed. T017-T020 had already shipped the chip and the row path, so these are characterisation tests written after the code; the US3-1 jest test passed on first run (11 passed).
- **Green**: jest 11 passed; `npm run typecheck` and eslint clean; Playwright runs in verify (`mise run client-e2e`).

## Effort and Mode chips always visible, "+" menu trimmed (T022-T025, M2)

- **Tests**: `composerLayout.test.tsx` "shows the model, effort and mode chips in that order…" and "lists only attach, slash commands and expand…"; `revealChips` removed from the chip tests; Playwright specs updated (composer, phone, pseudo, stack/structured).
- **Red** (new tests against `origin/main`'s Composer.tsx, `npx jest tests/transcript/composerLayout.test.tsx`): 5 failed, 5 passed — `Unable to find an element with testID: effort-chip` (chips hidden behind the menu), and `composer-menu-mode` still present in the menu.
- **Green**: `Composer.tsx` renders Model, Effort, Mode unconditionally and drops the two menu items and `settings` state; `npx jest tests/transcript` 17 suites, 153 passed; tsc and eslint clean. Playwright left to CI (no browser on this host).
- **Refactor**: none needed.
