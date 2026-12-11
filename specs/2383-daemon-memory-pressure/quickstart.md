# Quickstart: verifying #2383 by milestone

Everything below runs from a worktree; use `mise run` tasks, one build at a time.

- **M1**: `scripts/tests/supervisor.test.sh`; by hand, `AUTOPILOT_SUP_CGROUP_DIR=<fake> scripts/autopilot/supervisor.sh gate --cap 3 --running 0` and `... cap`.
- **M2**: `scripts/tests/build-lock.test.sh`; on a real host read `CARGO_BUILD_JOBS` inside `scripts/build-lock.sh env`; measure peaks with `/usr/bin/time -v` and record them in `docs/development/shared-build.md`.
- **M3**: `mise run test-core` and `cargo test -p micold-daemon --test sampler` (via `scripts/build-lock.sh`); `scripts/api-types.sh --check`.
- **M4**: client Jest for the banner; quickstart visual pass at 86% on a fake snapshot.
- **M5**: `cargo test -p micold-daemon --test auto_resume`; manual: start three sessions, `kill -9` the daemon, restart, expect all three running within 60 s (SC-003).
- **M6**: `scripts/tests/build-lock.test.sh`; on the 6 GiB host run three `mise run gate` units one after another and record `memory.events` before and after (SC-002); run a build over a sub-cgroup `memory.max` and confirm the daemon survives.
