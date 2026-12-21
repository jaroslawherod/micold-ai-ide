# Quickstart: validate local mode (#1951)

Prerequisites: a built `micold-daemon` and a web export (`mise run` the client export task, into
`apps/client/dist`). Contract: [contracts/local-mode.md](contracts/local-mode.md).

1. **Start (US1)**: `micold-daemon orchestrator --serve-web --web-dir apps/client/dist --data-dir
   "$(mktemp -d)"` in a terminal. Expect one line with `http://127.0.0.1:8737/?link=…`.
2. **Sign in**: open the link in Chromium, Firefox and WebKit (one link each, from
   `micold-daemon orchestrator local link --data-dir <same>`). Expect the home view, no `link=` in
   the address bar; reload keeps the session; DevTools shows every request on `127.0.0.1:8737`.
3. **Refusals (US2)**: `curl -i http://127.0.0.1:8737/api/ws` → refused; reuse a spent link → the
   "not valid" page; start a second server on another port that replays the browser's cookies to
   `/auth/refresh` with `Origin: http://127.0.0.1:8737` → 401.
4. **Restart**: stop and start; the signed-in browser stays signed in; a link issued before the stop
   is not valid.
5. **Reset**: `micold-daemon orchestrator local reset` → the open tab disconnects within 5 s and
   shows the local-access page on reload.
6. **Unit (US3)**: `micold-daemon orchestrator local install-unit`; `systemctl --user status
   micold-orchestrator` is active; `journalctl --user -u micold-orchestrator` has the "local mode
   ready" line and no link; `remove-unit` removes the file.
7. **Bad start**: `--serve-web --api-addr 0.0.0.0:8737` and `--web-dir /nonexistent` both exit
   non-zero naming the problem.

Automated: `mise run gate` (unit and integration tests), `mise run client-e2e-stack` (three engines).
