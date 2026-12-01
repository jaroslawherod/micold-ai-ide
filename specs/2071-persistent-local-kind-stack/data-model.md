# Data model: host data directory

```text
$MICOLD_LOCAL_DATA_DIR/            0700, host user   (default ${XDG_DATA_HOME:-~/.local/share}/micold/local-stack)
├── .lock/pid                      present while a run/down/reset holds the lock (mkdir lock; see plan Design 2)
├── postgres/                      0777; Postgres (UID 70) owns 18/docker (PGDATA) inside
├── orchestrator/                  0777; orchestrator data dir /var/lib/micold (UID 65532)
└── daemon-<i>/                    0777; daemon i's /var/lib/micold-daemon: daemon.toml, daemon/projects.json, seed/demo, worktrees, sessions
```

- Node path: the whole tree at `/var/micold-local` in `micold-local-control-plane`.
- One writer per subdirectory (FR-004): Postgres StatefulSet, orchestrator container, daemon-i sidecar (and its seed init container, sequentially before it).
- Lifecycle: created by `local-stack` (missing subdirs added; existing kept); removed only by `local-stack-reset`.

## Cluster states

| State | `local-stack` does |
|---|---|
| absent | create with mount, deploy |
| present, running, mount matches | upgrade, restart deployments |
| present, node stopped | start node, wait Ready, continue |
| present, mount missing or other source | exit 1, advise `local-stack-down` |
