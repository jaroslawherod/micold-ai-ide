# Drift M1 (#2247)

Reasons for what `scripts/autopilot/plan-drift.sh` flags on the M1 diff.

- `docs/development/kube-e2e.md`: planned; T007 now names it (the dev-facing twin of the user-guide paragraph).
- `Dockerfile.orchestrator`, `scripts/image-binaries.list`: flagged UNPLANNED only because T004/T005 backtick them in prose the parser misreads; both are planned.
- MISSING `contracts/tool-list.md`, `scripts/image-smoke.sh`, `scripts/e2e-kind.sh`: read-only references, not edited. `scripts/autopilot/preflight.sh` (and its test) is M2, #2248.
- `curl` in the daemon stage's `apt-get install`: needed by the inline mise install block; the Dockerfile comment names it.
