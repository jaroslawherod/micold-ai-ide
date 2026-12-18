# Quickstart

**A. In-process (M1, M2)**: `scripts/build-lock.sh cargo test -p micold-daemon --test main agy_structured` and `--test main agy_controls` drive a daemon against `tests/fixtures/fake-agy`, a script that speaks ACP (replays `fixtures/agy/*.jsonl` recorded in T001, logs requests it received).

**B. Manual with real agy**: install the pinned `agy`, start the daemon, choose Antigravity in the picker, complete the sign-in (link, paste code), send two messages, press Stop during the second, answer a permission prompt in Default mode.

**D. Provisioned target (M1)**: `mise run test-sandbox` checks `agy --version` equals the pin; `offered.json` lists Antigravity.

**C. kind (M3)**: the kind e2e task for `agy_pod`: sign-in with the fake, delete the pod, recreated pod starts with no prompt; with the smoke secret set the real-agy test runs, else it reports skipped.
