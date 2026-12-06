# Contract: kind e2e (#2206, FR-016)

Runs in `scripts/local-stack-session-probe.sh` (CI `local-stack-kind`), real daemon image.

| Step | Assertion |
|---|---|
| unchanged | real `claude --version` in `daemon-0`; HOME writable (#2190) |
| stand-in | `/tmp/fake-bin/claude` appends its arguments, one per line, to `/tmp/fake-claude-argv.$$` then behaves as today |
| create with no mode | argv file holds `--permission-mode` followed by `auto`; row `permission_mode` is `auto` |
| create `default` | argv file has no `--permission-mode`; row `default` |
| create `plan` | `--permission-mode` followed by `plan` |
| `set_permission_mode` `default` on the Auto session | `ok`; row `default` |
| terminal create | no `--permission-mode` in argv; a `permission_mode` on it is `refused` |

Fails on a build whose create default is Default, or whose launch omits the flag (SC-006, checked once
by reverting and recorded in the PR). `docs/development/kube-e2e.md` lists the new coverage.
