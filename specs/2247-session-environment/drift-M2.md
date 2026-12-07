# Drift M2 (#2247)

Reasons for what `scripts/autopilot/plan-drift.sh` flags on the M2 diff (base 882640ee2).

- MISSING `contracts/preflight-output.md`, `mise.toml`, `scripts/check-user-guide-updated.sh`: read-only references (the output contract the preflight follows, the task runner, the CI check the guide paragraph satisfies), not edited.
- UNPLANNED lines on the default base are M1's files (`Dockerfile.orchestrator`, `scripts/image-binaries.list`, `scripts/tests/session-tool-list.test.sh` and the like), planned there; M2 only touches them for the comment and parser fixes of review round 1.
