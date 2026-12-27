# Contract: daemon start-up (FR-003, FR-004, FR-005, FR-018)

- `micold-daemon --config <dir>/daemon.toml` with `kind = "kubernetes"`: starts as today.
- Any other `kind`, or none: exit code 2 before binding a socket or port; stderr `unsupported runtime "<kind>": Kubernetes is the only runtime (see docs/user-guide/kubernetes-daemons.md)`; for a missing kind `kind` is shown as `<missing>`.
- A retired settings key (`sandbox`, `container_name`, image namespace): exit 2, `unsupported config: key "<k>" in <path> was removed; run micold-daemon config --migrate <path>`, where `<path>` is the refused `settings.json`.
- `micold-daemon config --migrate [--dry-run] [<settings.json>]` (added in M2): removes retired keys, see research R10.
- Subcommands `remote bridge`, `status`, `stop`, `prune`, `prepare-link`, `hold-link`: exit 2 with the usage text; they do not appear in `--help`.
- Test: enumerate `Kind` variants and runtime variants through a function that lists them; assert `[Kubernetes]` (+`Unsupported` for entries).
