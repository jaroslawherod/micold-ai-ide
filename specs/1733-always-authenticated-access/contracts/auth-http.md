# Contract: `/auth/*` (HTTP/1.1, JSON)

Same origin as the client API. Every response `Cache-Control: no-store`. Request body ≤ 16 KiB. A refusal is always `{"error":"refused"}` with status 401 (or 403 for Origin), whatever the cause, so it reveals nothing (FR-009); rate limiting is 429 + `Retry-After`. Never a secret in a body or log.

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

Cookie: `micold_refresh=<256-bit base64url>; HttpOnly; Secure; SameSite=Strict; Path=/auth; Max-Age=2592000`. Every other route on this listener answers 404; every `/api/*` route answers 401 without a valid first frame/bearer (SC-001 enumerated test).
