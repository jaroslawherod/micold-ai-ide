# Contract: `/api/ws` authentication

1. Upgrade as today (origin allow-list). Token in the URL or a header is ignored, never accepted.
2. First frame within `socket_auth_timeout` (10 s): `{"type":"auth","token":"<access token>"}`. Anything else, bad signature, unknown `kid`, expired, removed user: close `4401` (`unauthenticated`), no other frame sent. Timeout: close `4408`.
3. Success: `{"type":"auth_ok","user":{"id","name","role"}}`, then the existing protocol; every request is authorized under the user's role read at that message (`authz.rs`). A request the role forbids gets the existing `error {code:"refused", reason:"not_permitted"}`.
4. Token expiry (`exp`), removal, or session revoke: close `4401`; the client refreshes and reconnects with `since=<seq>` (existing resume).
5. New requests (M4, owner only): `invite_create`, `user_set_role`, `user_remove`, `identity_unlink` (linking a further identity is `POST /auth/link/start`, not a socket request, see auth-http.md); replies carry no secret except `invite_create`'s one-time token.
