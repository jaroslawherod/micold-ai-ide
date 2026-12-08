# Quickstart

Local (loopback, no provider): `micold-daemon orchestrator auth local-link --data-dir D` prints a one-time token; `curl -X POST :PORT/auth/local -d '{"token":"…"}'` returns an access token; send it as the first `/api/ws` frame.

Network: put the client secrets in files, set `[auth]` in the config, run `micold-daemon orchestrator config check`, start; on a fresh deployment read the bootstrap code from the log once (or mount a Secret), sign in with GitHub or Google and enter it.

Verification per milestone: `scripts/e2e-kind.sh` suite `auth` (M1, M2, M4); `mise run client-e2e-stack` runs `signin.spec.ts` (M3); `mise run test-core`; `pnpm --filter client test`.

## §B Visual pass (M3, once)

1. `mise run client-e2e-stack` leaves the stack up; open the sign-in screen with the fake IdP configured.
2. Check the provider buttons, then trigger each refusal (`uninvited`, `rateLimited`, `expired`, `removed`, `invalidInvite`) via the fake IdP controls and confirm the translated text, en and pl, fits the card without changing its geometry.

Status (M3): the visual pass above is left to the close unit; M3's Playwright run (`signin.spec.ts`) checks the messages' text, not their layout, and the sign-in card's geometry is unchanged.
