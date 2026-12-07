# Quickstart

Local (loopback, no provider): `micold-orchestrator auth local-link --data-dir D` prints a one-time token; `curl -X POST :PORT/auth/local -d '{"token":"…"}'` returns an access token; send it as the first `/api/ws` frame.

Network: put the client secrets in files, set `[auth]` in the config, run `micold-orchestrator config check`, start; on a fresh deployment read the bootstrap code from the log once (or mount a Secret), sign in with GitHub or Google and enter it.

Verification per milestone: `scripts/e2e-kind.sh` suite `auth` (M1, M2, M4); `mise run client-e2e-stack` runs `signin.spec.ts` (M3); `mise run test-core`; `pnpm --filter client test`.
