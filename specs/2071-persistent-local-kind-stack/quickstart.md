# Quickstart: validate persistence

Prereqs: docker or podman; `mise trust`. Live steps need a container runtime (not the cloud thread; CI's `local-stack-kind` job runs 1-3).

1. `mise run local-stack`; open `http://127.0.0.1:8731`, sign in with Local orchestrator, create a session with one message. Ctrl+C. Expect `kept cluster micold-local ...`; `kind get clusters` lists it. (US1, FR-001)
2. Rerun `mise run local-stack`; the session and message are listed; time to first 200 recorded vs step 1 (SC-003). (FR-007)
3. `kind delete cluster --name micold-local`; rerun; session listed (US2, FR-008). `ls $MICOLD_LOCAL_DATA_DIR` shows postgres, orchestrator, daemon-0.
4. Start a second `mise run local-stack` while one runs: refused, nothing changed (FR-014).
5. `mise run local-stack-down`: cluster gone, data kept; run it again: exit 0 (FR-006).
6. `mise run local-stack-reset`: data dir gone without sudo; rerun shows only the seeded demo (US3, FR-015).
7. `MICOLD_LOCAL_EPHEMERAL=1 mise run local-stack`, Ctrl+C: cluster deleted, data kept (FR-002).
8. `MICOLD_LOCAL_DATA_DIR=/proc/x mise run local-stack`: exits naming the dir before any `kind` call (FR-013).

Offline checks (cloud-runnable): `bash scripts/tests/local-stack-kind.test.sh`, `bash scripts/tests/chart-local.test.sh`, `bash scripts/tests/local-stack.test.sh`, `scripts/chart-check.sh`.
