# Contract: `/auth/*` (HTTP/1.1, JSON)

Served on the API listener; the browser client may be on another origin of the same site (the stack serves the client on 8731 and the API on 8730), so CORS applies (below). Every response `Cache-Control: no-store`. Request body ≤ 16 KiB. A refusal is always `{"error":"refused"}` with status 401 (or 403 for Origin), whatever the cause, so it reveals nothing (FR-009); rate limiting is 429 + `Retry-After`. Never a secret in a body or log.

| Endpoint | Auth | Request | Success | Refusals |
|---|---|---|---|---|
| `GET /auth/providers` | none | | `200 [{id:"github"|"google", name}]` configured only | none |
| `POST /auth/start` | none | `{provider, redirect_uri, code_challenge, invite?}` | `200 {authorize_url}` | 400 `redirect_uri` not on allow-list (before any provider call); 429 |
| `GET /auth/callback?code&state` | none (state) | provider redirect | `302` to `redirect_uri?auth_code=…` or `?error=refused|cancelled|failed` | state unknown/used/expired -> page with `error=refused`, no redirect to an unchecked URI |
| `POST /auth/token` | none (code) | `{auth_code, code_verifier}` | `200 {access_token, expires_in}` + `Set-Cookie` | 401 refused (bad code, bad verifier, replay) |
| `POST /auth/refresh` | cookie + `Origin` | empty | `200 {access_token, expires_in}` + rotated cookie | 403 Origin missing/foreign; 401 invalid, revoked, removed user, replay (audited, family revoked) |
| `POST /auth/logout` | cookie + `Origin` | empty | `204`, cookie cleared, family revoked | 403 |
| `POST /auth/local` | one-time link token | `{token}` | as `/auth/token` | 404 unless loopback bind; 401 used/expired |
| `POST /auth/link/start` (M4) | `Authorization: Bearer` | as `/auth/start` | `200 {authorize_url}` | 401 |

Cookie: `micold_refresh=<256-bit base64url>; HttpOnly; Secure; SameSite=Strict; Path=/auth; Max-Age=2592000`. `Secure` is omitted only when the API listener is bound to loopback, the orchestrator has no sign-in provider configured (local mode; M2's provider release and any non-loopback listener always keep `Secure`) and the request is plain http (no `X-Forwarded-Proto: https`, and an `Origin`, if any, not `https`): Safari/WebKit stores no `Secure` cookie from `http://127.0.0.1` (Chromium and Firefox exempt loopback), so with it a Safari user of the loopback stack would lose sign-in on every reload and new tab. A non-loopback listener, a provider-configured orchestrator, a TLS-terminating proxy and an https page always get `Secure`. A TLS front end on a loopback-bound pod (the Helm chart binds `127.0.0.1`) must forward `Origin` or set `X-Forwarded-Proto: https`, else the cookie loses `Secure`; `HttpOnly`, `SameSite=Strict` and `Path=/auth` never change. Every other route on this listener answers 404; every `/api/*` route answers 401 without a valid first frame/bearer (SC-001 enumerated test).

## CORS

Origins come from the daemon's existing `--allow-origin` list. For a listed `Origin` every `/auth/*` response carries `Access-Control-Allow-Origin: <that origin>`, `Access-Control-Allow-Credentials: true` and `Vary: Origin`; `OPTIONS` preflight answers `204` with `Allow-Methods: GET, POST`, `Allow-Headers: Content-Type, Authorization` and `Max-Age: 600`. An unlisted or missing `Origin` gets no CORS header (and `/auth/refresh` and `/auth/logout` answer 403 as above). The client sends `credentials: include`. Never `*`.
