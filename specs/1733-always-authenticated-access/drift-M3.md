# Plan drift, M3

| Path | Reason |
|---|---|
| `packages/protocol/src/real/tokenSession.ts` (new), `real/localAuth.ts` | The token half (memory only, renewal at 80%, retries, logout, session-lost) is shared by the local link and the provider sign-in, so `httpAuth.ts` does not copy `localAuth.ts`: `createLocalAuth` and `signInLocal` now sit on it. Behaviour of the local sign-in is unchanged (M1's `socketAuth.test.ts` passes untouched). |
| `packages/protocol/src/api.ts` | `AuthService.signIn` takes `{ invite, returnTo }`; new optional `completeSignIn` and `restoreSession` (only the real service has them); `AuthFailure.failure` widened to the reasons the page words (`uninvited`, `invalidInvite`, `rateLimited`, `expired`, `removed`, `failed`) with `providerId`, `providerName`, `resume`; `isAuthFailure` takes any object so it also narrows `completeSignIn`'s result. |
| `apps/client/src/auth/sessionStore.ts`, `SessionProvider.tsx`, `AuthGate.tsx` | A reload gets its token back from the refresh cookie before the route guard redirects (`restoring`), and a lost session leaves a `notice` the sign-in page shows. |
| `apps/client/e2e/stack/stackProcess.ts`, `mise.toml`, `.github/workflows/ci.yml` | `startStack({ idp: true })`; the stack e2e builds the daemon with `auth-test-control` and `micold-fake-idp`, and passes `MICOLD_LOCAL_FAKE_IDP_BIN`. `playwright.stack.config.ts` needed no change: the spec runs in the existing three projects. |
| `scripts/tests/local-stack.test.sh`, `scripts/tests/e2e-kind.test.sh` | A case for the identity-provider port; M2's loose `signin` grep made exact. |
| `specs/1733-always-authenticated-access/quickstart.md` | The note that the §B visual pass is left to the close unit (T035). |

## Decisions made in the unit

- The provider returns to `<origin>/sign-in` (one fixed redirect URI on `auth.redirect_uris`); the asked-for route and the invite ride in this tab's session storage during the trip (they are not credentials: the PKCE verifier is useless without the single-use code) and are removed when the return is handled.
- The server's refusal is one undifferentiated `refused` (FR-009), so the client words it from what it knows: an invite was presented (`invalidInvite`) or not (`uninvited`). `removed` is produced only by the mock: a removed user's refresh is just refused, and the page then says the session expired.
- With no provider configured `/auth/providers` is empty and the page offers the local sign-in of M1, so the local stack and every existing stack spec are unchanged.
- WebKit keeps `Secure` on the refresh cookie when a provider is configured, even on `http://127.0.0.1` (contracts/auth-http.md); the reload case in `signin.spec.ts` therefore depends on Playwright's WebKit accepting it.
