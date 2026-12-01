# Contract: local stack commands (kind mode)

| Command | Effect | Exit |
|---|---|---|
| `mise run local-stack` | create/reuse cluster with data mount, build, load, install, forward; at exit keep cluster | 0 on Ctrl+C after start; 1 on a check failure; 130 on INT |
| `mise run local-stack-down` | delete cluster `micold-local`; keep data | 0, also when no cluster |
| `mise run local-stack-reset` | delete cluster and the data dir | 0, also when nothing exists; 1 when removal fails (names leftover path) |

Both new tasks run `scripts/local-stack.sh down|reset`, which calls `scripts/local-stack-kind.sh down|reset`.

## Environment

| Variable | Default | Meaning |
|---|---|---|
| `MICOLD_LOCAL_DATA_DIR` | `${XDG_DATA_HOME:-$HOME/.local/share}/micold/local-stack` | host data dir |
| `MICOLD_LOCAL_EPHEMERAL` | unset | `1`: delete the cluster at exit (data kept) |
| `MICOLD_LOCAL_KEEP` | - | ignored; keeping is the default |
| `MICOLD_LOCAL_API_PORT`, `MICOLD_LOCAL_WEB_PORT` | 8730, 8731 | unchanged |

## Messages (prefix `local-stack: `), asserted by tests

- unwritable: `data directory <dir> is not writable: <reason>` (before any `kind` call)
- lock held: `another local-stack is running; stop it first` (lock `${XDG_RUNTIME_DIR:-/tmp}/micold-local.lock`, taken first; no tool call, nothing written)
- no mount: `cluster micold-local has no data mount for <dir>; run mise run local-stack-down, then rerun`
- exit (kept): `kept cluster micold-local (mise run local-stack-down removes it; mise run local-stack-reset also removes <dir>)`
- reset: `removed <dir>` / `nothing to remove at <dir>`
