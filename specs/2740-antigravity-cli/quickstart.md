# Quickstart

**A. In-process (M1, M2)**: `scripts/build-lock.sh cargo test -p micold-daemon --test agy_structured` and `--test agy_controls` drive a daemon against `tests/fixtures/fake-agy` (replays `fixtures/agy/*.ndjson`, logs argv and signals).

**B. Manual with real agy**: install the pinned `agy`, `export GEMINI_API_KEY=...` with settings `modelProvider: "gemini"`, start the daemon, choose Antigravity in the provider picker, send two messages, press Stop during the second, change effort, confirm the conversation continues.

**D. Provisioned target (M1)**: `mise run test-sandbox` checks `agy --version` equals the pin; the provisioned target's `offered.json` lists Antigravity.

**C. kind (M3)**: `mise run` the kind e2e task for `agy_pod`; with the smoke secret set the real-agy test runs, else it reports skipped.
