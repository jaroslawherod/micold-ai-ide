# Research: Always-authenticated access

Versions checked against the crates.io API on 2026-12-07.

## R1 Access-token format and crypto
**Decision**: hand-written compact JWS (`EdDSA`) on `ring` 0.17.14 (latest; already a workspace dependency used by `rcgen`, `rustls`, `sqlx`). ~150 lines: header, claims, `Ed25519KeyPair::sign`, `UnparsedPublicKey::verify`, `kid` lookup.
**Rejected**: `jsonwebtoken` 12.0.0 (needs a crypto backend feature, pulls a second one beside `ring`, large claim-validation surface we do not use); `jwt-simple` 0.15.1 (own crypto stack, `ed25519-compact`, `rsa`); `ed25519-dalek` 3.0.0 (duplicates what `ring` already gives, adds `curve25519-dalek`). PASETO (not what FR-006 names).

## R2 Provider protocol
**Decision**: hand-written code exchange and userinfo with `ureq` 3.4 (already used, `rustls` + `platform-verifier`) inside `spawn_blocking`; Google ID token verified with `ring::signature::RsaPublicKeyComponents` (RS256, JWKS `n`/`e`) plus `iss`, `aud`, `exp`, `nonce` checks. Provider endpoint URLs are configurable, which is how the fake IdP is selected (FR-024).
**Rejected**: `oauth2` 5.0.0 and `openidconnect` 4.1.0 (pull `reqwest`/`http`/`url` and a second TLS stack, async client types that do not match `ureq`; our flow has two fixed providers, so their generality buys nothing); skipping the ID-token signature check because it arrives over TLS (legal in OIDC Core 3.1.3.7, rejected: JWKS check is cheap with `ring` and the fake IdP tests it).

## R3 HTTP server for `/auth/*`
**Decision**: hand-written HTTP/1.1 on the existing listener, parser shared with `enroll_http.rs` through a new `http_min.rs`, routed by `TcpStream::peek` so `/api/ws` keeps tungstenite's own handshake untouched.
**Rejected**: `axum` 0.8.9 / `hyper` 1.13.1 (a new server stack and runtime features for 8 endpoints; two listeners' behaviour would diverge); a second listener port (CORS and cookie `Path` complications, another Helm port; the client already knows one orchestrator origin).

## R4 PKCE and who holds what
**Decision**: the client makes verifier and challenge (spec FR-004: client uses PKCE against the orchestrator) with `crypto.subtle` and keeps the verifier in `sessionStorage` for the redirect round trip (not a token). The orchestrator separately uses its own PKCE + `nonce` toward Google. The browser never sees a provider code: the callback exchanges it and hands the client a 60 s one-time `auth_code` redeemed with the verifier.
**Rejected**: handing the provider code to the client (it would need the client secret); implicit/fragment tokens (token in URL, FR-007).

## R5 Flow and auth-code state
**Decision**: in-memory map with 10 min expiry for `SignInFlow` and the 60 s `auth_code`, single orchestrator replica (the deployment is one). A restart drops unfinished sign-ins; the user retries.
**Rejected**: SQL table (extra migration and cleanup for data that lives minutes); signed stateless state (replay protection needs a store anyway).

## R6 Per-message authorization
**Decision**: role is not in the token; each message reads the user snapshot (cached ≤1 s, invalidated by `AuthEvents`), so a role change applies to the next message (SC-006) and removal closes sockets via the broadcast, with the ticker as the offline-CLI fallback (SC-005). SC-006 holds for changes made through a path that publishes `AuthEvents` (service operations, and the M1 test hook); a change written straight to the store by another process is seen within the 1 s cache.
**Rejected**: role claim in the token (stale up to 15 min); store read on every message (a SQL round trip per keystroke-sized frame).

## R7 Rate limiting
**Decision**: own sliding-window limiter, injectable clock, keyed by peer address and account key; `X-Forwarded-For` honoured only from a configured `trusted_proxies`.
**Rejected**: `tower_governor` 0.8.0 (needs `tower`/axum); trusting `X-Forwarded-For` by default (lets an attacker pick their key).

## R8 Refresh cookie
**Decision**: `micold_refresh`, `HttpOnly; Secure; SameSite=Strict; Path=/auth`. `__Host-` prefix rejected: it requires `Path=/` (FR-007 fixes `/auth`).

## R9 Fake IdP
**Decision**: one Rust binary in `micold-e2e` next to `micold-fake-github`, same pattern (Dockerfile target, `deploy/e2e` manifest, request log). Playwright's process-mode stack starts it as a process. Fixture RSA key is a test-only constant, and the secrets the e2e uses are random per run so SC-007 can search for them.
**Rejected**: Playwright route mocking (does not exercise the orchestrator's server-side calls to the provider, which is the gap to catch); a real provider (secrets, flakiness).

## R10 Bootstrap reset
**Decision**: new `reset_bootstrap` store method refusing only when an owner exists; `set_bootstrap` keeps its stricter refusals so the online path cannot re-arm.
**Rejected**: loosening `set_bootstrap` (spec says reset path only).
