# Quickstart: verify #2247

1. M1: `scripts/build-lock.sh cargo test -p micold-daemon --test session_git_identity`; then, with the kind stack up, `scripts/local-stack-session-probe.sh` and read the per-route `author/committer` lines.
2. M2: `docker build -f Dockerfile.orchestrator --target daemon -t micold-daemon:e2e .` then `scripts/image-smoke.sh`; `scripts/tests/image-smoke.test.sh`, `scripts/tests/preflight-tool-list.test.sh`.
3. M3: `scripts/tests/preflight.test.sh`; in the daemon image `docker run --rm --entrypoint scripts/autopilot/preflight.sh ...` shows no tool or identity line.
4. Before a push: `mise run gate`.
