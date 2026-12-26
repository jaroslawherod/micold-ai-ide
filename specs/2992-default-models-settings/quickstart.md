# Quickstart: validate the default models

## A. Automated

```sh
export PATH="$HOME/.cargo/bin:$PATH"
cargo test -p micold-core default_models
cargo test -p micold-orchestrator --test orchestrator default_models
pnpm --filter @micold/protocol test
pnpm --filter @micold/client test defaultModels
pnpm --filter @micold/client web:export:mock
pnpm --filter @micold/client exec playwright test default-models   # all three engines
```

## B. By hand, on the local stack

1. **Settings > Coordinators**: both chips read "Default". Pick Opus for coordinators, Haiku for workers.
2. Create a coordinator with no model picked: the dialog reads "Default (Opus)" and "Default (Haiku)".
   Once it runs, the header of the desk says model Opus.
3. Have it start a worker: its row says Haiku.
4. Change the workers' default to Sonnet in a second window. The first window's chip follows without a
   reload, the running worker stays on Haiku, and the next one starts on Sonnet.
5. Edit the coordinator to Haiku and start its session anew: it runs on Haiku, not on Opus.
6. Restart the orchestrator: Settings shows the same two values.
7. Set both to "Default": everything reads and starts as before this feature.
8. Sign in as a viewer: Settings shows the read-only notice; the coordinator's view names the defaults.
9. Stop the network and pick another model: the banner says it was not saved and the chip keeps its value.
10. Repeat step 1 at 390 px, in dark, in Polish, right to left, and with the keyboard alone.

## Results

- **A**: green on the head of PR #3035 (9b1a2ed44) in CI, with the browser spec on Chromium, Firefox and WebKit, and
  row L26 of the kind stack, which picks both defaults in Settings. After the close's test changes the
  orchestrator's four `default_models` tests of `--lib`, the four Jest files of the feature (client and protocol) and the browser spec in Chromium were run again.
- **B**: not run by hand. Steps 1 to 10 are covered by the tests that `tdd/test-list.md` names and by the keyboard and 390 px
  tests of `default-models.spec.ts`, but for dark
  colours, which were looked at in the screenshots of the UI review.
