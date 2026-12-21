# Quickstart: validating #1742

Prerequisites: `mise trust`, a built workspace, and for §B a `:dev` image (`mise run image`).

## A. Automated

| Check | Command | Proves |
|---|---|---|
| Core logic | `mise run test-core` | token bucket, byte bucket, `Limit` parsing, metrics rendering and label set |
| Orchestrator integration | `scripts/build-lock.sh cargo test -p micold-daemon --test orchestrator` | `/metrics` values, per-session refusal, upgrade 4429, link cap, SIGTERM order |
| Schema and types | `scripts/api-types.sh` then `git diff --exit-code packages/protocol` | generated TS matches the Rust types |
| Client | `pnpm --filter @micold/client test` | `rate_limited` copy, `going_away` / 1012 reconnect |
| Browser parity | Playwright on Chromium, Firefox, WebKit (`apps/client/e2e`) | US2.6 refusal shown the same on all three |
| End to end | `MICOLD_E2E_SUITES=ops,restart mise run e2e-kind` | real orchestrator image: metrics, shutdown under 25 s |
| Gate | `mise run gate` | all of the above that CI runs |

## B. Manual run

1. Start an orchestrator with `--ops-addr=127.0.0.1:9100` and `--api-addr`, link one daemon,
   open the web client in two tabs.
2. `curl -s 127.0.0.1:9100/metrics` → `linked_daemons 1`, `connected_clients 2`
   ([contracts/metrics.md](contracts/metrics.md)).
3. `curl -s <api-addr>/metrics` → not served (FR-001).
4. In one tab's console, send 500 `ping` requests at once → some answered `rate_limited`
   ([contracts/client-api.md](contracts/client-api.md)); the other tab keeps working;
   `refusals_total{reason="session_rate"}` grew. Look at the tab: the translated rate-limit copy
   is shown. Repeat in Chromium, Firefox and Safari; the copy is the same.
4a. Set `[limits] upgrades_per_minute = 1`, reload the tab twice → the second load shows the
   rate-limit copy (close 4429), on each of the three browsers.
5. Set `[limits] session_requests_per_second = 0` → the orchestrator refuses to start, naming the
   key.
6. `kill -TERM <pid>` with a session open → `/readyz` 503 at once; both tabs show no error banner
   for the 1012 close, only the normal reconnecting state once the replica is gone; process gone
   within 25 s. Send a second
   `kill -TERM` during the drain → exit time unchanged.

## Results (close, 2026-12-17)

- §A: automated suites ran per milestone and in CI on each PR (#2516, #2565, #2654, #2656); `e2e-kind` (`ops`, `restart`, `link`) runs in CI's `kube-e2e` job only.
- §B steps 1-6 (T051): **not run**. The close unit ran in a cloud thread with no Chromium, Firefox or Safari, no kind and no orchestrator image. Left for a human with a real browser; the same behaviour is covered in the mock Playwright build, the jest suites and the daemon integration tests.

