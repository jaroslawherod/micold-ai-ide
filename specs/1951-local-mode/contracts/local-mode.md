# Contract: Local mode (#1951)

Extends `specs/1733-always-authenticated-access/contracts/auth-http.md` and `ws-auth.md`; only the
differences are listed.

## CLI

| Command | Effect | Exit |
|---|---|---|
| `micold-daemon orchestrator --serve-web [--api-addr A] [--web-dir D]` | local mode; default `A` = `127.0.0.1:8737` | non-zero on non-loopback `A`, non-SQLite database, missing `D/index.html`, taken port |
| `micold-daemon orchestrator local link` | prints `http://<addr>/?link=<token>` alone on stdout; earlier unused links stop working | 1 when no local-mode orchestrator answers on the socket |
| `micold-daemon orchestrator local reset` | revokes every owner session; open client sockets close | 1 as above |
| `micold-daemon orchestrator local install-unit` / `remove-unit` | writes/enables or disables/removes `~/.config/systemd/user/micold-orchestrator.service` | non-zero when `systemctl --user` fails |

Start-up output: on a TTY exactly one line containing the link; otherwise exactly one line
`local mode ready on http://<addr>; run "micold-daemon orchestrator local link" for a sign-in link`.

## Unix socket control frame

A new first-frame variant `FirstFrame::LocalControl(LocalControl::Link | LocalControl::Reset)` in
`micold_core` `announce.rs`, in the existing u32 length-delimited preamble (as `Announcement` and
`Query`). One reply frame, then close: `LocalControlReply::Link { url }`,
`LocalControlReply::Reset { revoked }`, or `LocalControlReply::Refused { reason: NotLocalMode |
PeerUid }`. The peer uid is read at accept (`peer_cred`); unknown uid means `PeerUid`.

## HTTP on the client API listener (local mode)

| Request | Behaviour |
|---|---|
| `GET`/`HEAD` path not under `/api/`, `/auth/` | file from the web dir, else `index.html`; no credentials needed |
| other methods on those paths | 405 |
| `POST /auth/local` | as #1733, plus `"binding":"<secret>"` in the 200 body |
| `POST /auth/refresh`, `/auth/logout` | as #1733; for a bound family also requires `X-Micold-Binding: <secret>`, else 401 `refused`; in local mode an unbound family is refused too |
| `/api/ws` first frame | as #1733; an access token issued before the owner's last `local reset` is refused (4401) |
| `OPTIONS /auth/*` | `Access-Control-Allow-Headers` adds `X-Micold-Binding` |
| `GET /api/ws` | as #1732/#1733; the own origin is allowed without `--allow-origin` |

Every static reply carries `X-Content-Type-Options: nosniff` and `Referrer-Policy: no-referrer`.
