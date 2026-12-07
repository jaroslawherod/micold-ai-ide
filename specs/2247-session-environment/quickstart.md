# Quickstart: verify #2247

1. M1: `scripts/tests/session-tool-list.test.sh`, `scripts/tests/image-smoke.test.sh`; then `docker build -f Dockerfile.orchestrator --target daemon -t micold-daemon:e2e .` and `scripts/image-smoke.sh`.
2. M2: `scripts/tests/preflight.test.sh`; in the daemon image `docker run --rm --entrypoint scripts/autopilot/preflight.sh ...` shows no missing-tool line.
3. Before a push: `mise run gate`.
