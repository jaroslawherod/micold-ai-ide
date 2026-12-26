# Cycle Log: Default models for coordinators and workers in Settings

## Baseline

- Commit 0be06f9. Whole-workspace counts are left to CI (the container's disk limit); the touched crates and suites run per cycle.

## Cycle 1: core resolution, request, change kind (U1 to U7)

- Red: `cargo test -p micold-core --lib default_models` did not compile: no `DefaultModels`, `or_model`,
  `ChangeKind::DefaultModels`, `Snapshot.default_models` (13 errors).
- Green: 5 lib tests and `default_models_frames_print_back_as_written` pass; `client_api` lib tests 120 passed.
- Refactor: none needed.

## Cycle 2: store, service, route, feed (U9 to U15, A6 to A8)

- Red: `cargo check -p micold-orchestrator --tests` failed: the request had no handler, no store and no
  service method. The behaviours were not seen failing one by one: the code they name did not exist.
- Green: 6 tests of `--test orchestrator` (`default_models`, `every_shipped_version`) and 2 of `--lib`
  pass, on SQLite and on PostgreSQL 54329 (`MICOLD_TEST_POSTGRES_URL`).
- Refactor: the store uses `StoreHandle::run` instead of a helper of its own.

## Cycle 3: client package and mock (U16, U26)

- Red: 17 failures (`setDefaultModel is not a function`, the snapshot's pair undefined).
- Green: protocol suite 475 passed.

## Cycle 4: start paths (A1 to A3, A5, A9 to A16, U17 to U21)

- Red: with the request in place and the start paths untouched, 7 tests of `--test orchestrator` and one
  of `--lib` failed on the model a start was given (`left: None, right: "opus"` and the like).
- Green: all of `default_models_` pass. Three tests were corrected on the way for how they set the scene
  (one stand holds one worker at a time, how a session is ended, the name of the auto-start rule).
- Refactor: none needed.

## Cycle 5: tool descriptions (U8)

- Red: `default_models_are_named_by_the_tools_that_start_a_worker` failed. Green: 9 passed.

## Cycle 6: Settings, view and dialog (U22 to U25, A4, A17 to A21)

- Red: 10 of the Jest tests failed. The browser spec was written before its first run but after the code:
  it was first seen failing in cycle 8.
- Green: client Jest 2762 passed; Playwright Chromium 90 passed (`default-models`, `settings-layout`,
  `pseudo`, `coordinator*`, `rtl`). Firefox and WebKit run in CI.

## Cycle 7: the coordinator desk after #2990 (U25, A4, A17 to A21)

- Red: on the merged desk with its own header, 2 of the 6 tests of `coordinatorModels.test.tsx` failed
  (`model Default` where `model Default (Opus)` is due; a model of a session that no longer runs).
- Green: `CoordinatorModels` in `DeskHeader.tsx`; Jest patterns `coordination settings` 368 passed.
  Playwright Chromium 127 passed (`default-models`, `desk`, `settings-layout`, `pseudo`, `coordinator*`, `rtl`).
- Row L26 of the kind stack picks both defaults in Settings and sees them in the desk's header. It was not
  run here, for want of a cluster: CI runs it.

## Cycle 8: the first review round (U17, A10, U25, T021)

- U17, the coordinator's session that is there already or is resumed:
  `default_models_do_not_reach_a_coordinator_session_that_is_there_or_is_resumed` passed on its first run,
  so the product needed no change. To see it fail, the daemon's launch plan was made to forget the session's
  model: it failed with `left: (None, None), right: (Some("opus"), None)`. That edit was reverted.
- U25, a session that is stopped while its runtime still says `running`. Red: the new row of
  `coordinatorModels.test.tsx` failed (`model Opus` where `model Default (Haiku)` is due). Green: client Jest 2899 passed.
- T021, the browser spec's red, late: against a mock export of the client and protocol sources of
  `origin/main` (244d8815c, the merge base) all 8 tests of `default-models.spec.ts` failed, on the missing Settings section and
  the missing model lines. Green on this branch: 32 passed in Chromium with `settings-layout` and `pseudo`.

## Cycle 9: the findings of the audit at the close (U20, A4)

- U20: `queue::default_models_reach_a_replacement_through_the_look_at_the_sessions` covers the one line that
  hands the service's model to the look at the sessions. It passes on the code as merged; with that line
  answering "Default" it failed with `left: [None], right: [Some("haiku")]`. That edit was reverted.
- A4, the keyboard path: the browser test moves by Tab instead of setting the focus, and checks that the
  focus is back on the chip, as its name says. It passes on the code as merged; with the refocus of
  `useMenuOverlay` cut out it failed (`Expected: focused, Received: inactive`). That edit was reverted.
