# Contract: kind e2e (#2206, FR-016)

Runs in `scripts/local-stack-session-probe.sh` (CI `local-stack-kind`), real daemon image.

| Step | Assertion |
|---|---|
| unchanged | real `claude --version` in `daemon-0`; HOME writable (#2190) |
| stand-in | `/tmp/fake-bin/claude`: for a structured launch (argv has `--output-format stream-json`) appends its arguments, one per line, to `/tmp/fake-claude-argv.$$` then `exec /usr/local/bin/claude "$@"` (the **real** CLI); for a terminal create it appends and then behaves as today (`exec sleep 3600`) |
| create `auto` (M1) / with no mode (M2) | argv file holds `--permission-mode` followed by `auto`; the real CLI does not exit at argument parsing; its `system/init` `permissionMode` is `auto` (or `default`: a real fallback, then `auto_unavailable` is true); row `permission_mode` matches |
| create `default` | argv file has no `--permission-mode`; row `default` |
| create `plan` | `--permission-mode` followed by `plan` |
| `set_permission_mode` `default` on the Auto session | `ok`; row `default` |
| terminal create | no `--permission-mode` in argv; a `permission_mode` on it is `refused` |

Offline, Claude Code 2.1.337 reaches `system/init` with the requested mode before the not-logged-in failure (research R10), so no account is needed. From M2 it fails on a build whose create default is Default; in M1 (default still Default) SC-006 is checked by
reverting the launch flag. A build whose launch omits the flag fails in both (recorded once in the PR). `docs/development/kube-e2e.md` lists the new coverage.
